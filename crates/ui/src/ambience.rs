//! Native backdrops. Animation advances only in focus. The dial follows local wall time.
mod illustrated;
mod pulse;
mod scenes;
use egui::{Color32, Context, Mesh, Rect, Stroke, pos2, vec2};
use model::studio::{Motion, Preferences, Spectrum};
pub use pulse::album_palette;
use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, TAU};
#[derive(Clone, Copy, Default)]
struct Frame {
	mode: Motion,
	strength: f32,
	phase: f32,
	previous: Option<f64>,
	playing: f64,
	draw_at: f64,
	stop_until: Option<f64>,
	manual: bool,
	wall_key: Option<i64>,
	dial: f32,
	economy: bool,
	pulse: pulse::Response,
	layers: pulse::Layers,
}
thread_local! {static CURRENT:Cell<Frame> = Cell::new(Frame::default());}
pub(super) fn enabled() -> bool {
	CURRENT.get().mode != Motion::Off
}
pub fn frozen() -> bool {
	CURRENT.get().stop_until.is_some()
}
fn preview_key() -> egui::Id {
	egui::Id::unique("dio-preview")
}
fn scene_key() -> egui::Id {
	egui::Id::unique("dio-dusk")
}
pub(super) fn toggle_preview(ctx: &Context) {
	ctx.data_mut(|d| d.insert_temp(preview_key(), true));
	ctx.request_repaint();
}
fn lucky() -> bool {
	// Reject the incomplete last bucket. A trial is independent of refresh rate.
	const N: u32 = 100_000;
	loop {
		let Ok(x) = getrandom::u32() else {
			return false;
		};
		if x < (u32::MAX / N) * N {
			return x % N == 0;
		}
	}
}
impl Frame {
	// Convert to the system time zone once per second. Never accumulate a
	// clock offset while the window is hidden, the PC sleeps or time stops.
	fn sync_dial(&mut self, now: time::OffsetDateTime) {
		if self.stop_until.is_some() || self.wall_key == Some(now.unix_timestamp()) {
			return;
		}
		self.wall_key = Some(now.unix_timestamp());
		let (hour, minute, second) = crate::local_time::local(now).to_hms();
		self.dial = f32::from(hour % 12) * 3600. + f32::from(minute) * 60. + f32::from(second);
	}

	fn tick(
		&mut self,
		p: Preferences,
		time: f64,
		visible: bool,
		preview: bool,
		draw: impl FnOnce() -> bool,
	) {
		if self.mode != p.motion {
			*self = Self {
				mode: p.motion,
				draw_at: 1.,
				..Self::default()
			};
		}
		self.strength = f32::from(p.intensity.min(100)) / 100.;
		let dt = if visible {
			self.previous.map_or(0., |t| (time - t).clamp(0., 1.))
		} else {
			0.
		};
		self.previous = visible.then_some(time);
		if self.mode == Motion::Dio {
			if let Some(end) = self.stop_until {
				if time >= end || preview || (!self.manual && !p.time_stop) {
					self.stop_until = None;
					self.manual = false;
				}
				return;
			}
			if !p.time_stop {
				self.draw_at = self.playing + 1.;
			}
			let trial = visible && p.time_stop && self.playing + dt >= self.draw_at;
			if trial {
				self.draw_at += 1.;
			}
			if preview || (trial && draw()) {
				self.stop_until = Some(time + f64::from(p.stop_seconds.clamp(1, 15)));
				self.manual = preview;
				return;
			}
		}
		if self.mode.is_pulse() {
			self.layers = pulse::Layers::from(p);
			let media = MEDIA.get();
			if media.motion == self.mode && visible {
				self.pulse
					.tick(media.colors, media.level, media.spectrum, dt as f32);
			} else {
				self.pulse.reset_audio();
			}
		}
		self.playing += dt;
		self.phase = (self.phase + dt as f32 * TAU / f32::from(p.period.clamp(4, 60))) % TAU;
	}
}
pub fn animate(ctx: &Context, p: Preferences) {
	let mut f = CURRENT.get();
	if f.mode == Motion::Dio && (p.motion != Motion::Dio || p.intensity == 0) {
		ctx.data_mut(|d| {
			d.remove::<egui::TextureHandle>(scene_key());
			d.remove::<bool>(preview_key());
		});
	}
	if p.motion == Motion::Off || p.intensity == 0 || (p.motion.is_pulse() && !p.pulse_enabled()) {
		CURRENT.set(Frame::default());
		return;
	}
	let (time, visible) = ctx.input(|i| {
		(
			i.time,
			i.focused
				&& i.viewport().minimized != Some(true)
				&& i.viewport().visible() != Some(false),
		)
	});
	let preview = p.motion == Motion::Dio
		&& ctx.data_mut(|d| d.remove_temp::<bool>(preview_key()).unwrap_or(false));
	f.tick(p, time, visible, preview, lucky);
	f.economy = p.economy;
	if p.motion == Motion::Dio && f.stop_until.is_none() && (visible || f.wall_key.is_none()) {
		f.sync_dial(time::OffsetDateTime::now_utc());
	}
	CURRENT.set(f);
	if let Some(end) = f.stop_until {
		ctx.request_repaint_after(std::time::Duration::from_secs_f64((end - time).max(0.001)));
	} else if visible && !p.motion.is_clip() {
		ctx.request_repaint_after(std::time::Duration::from_millis(if p.motion.is_pulse() {
			f.layers.interval(&f.pulse)
		} else if p.economy && p.motion == Motion::Dio {
			200
		} else if p.economy {
			100
		} else {
			40
		}));
	}
}

pub(super) fn paint_dio(ctx: &Context, rect: Rect) -> bool {
	let f = CURRENT.get();
	if f.mode != Motion::Dio || rect.width() < 1. || rect.height() < 1. {
		return false;
	}
	let id = scene_key();
	let handle = ctx
		.data(|d| d.get_temp::<egui::TextureHandle>(id))
		.unwrap_or_else(|| {
			let data = image::load_from_memory_with_format(
				include_bytes!("../../../assets/ambience/dio.png"),
				image::ImageFormat::Png,
			)
			.expect("bundled sunset")
			.into_rgb8();
			let img =
				egui::ColorImage::from_rgb([data.width() as usize, data.height() as usize], &data);
			let tex = ctx.load_texture("DIO • dusk", img, egui::TextureOptions::LINEAR);
			ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
			tex
		});
	let paint = ctx.layer_painter(egui::LayerId::background());
	let w = rect.width();
	let h = rect.height();
	let t = f.phase;
	// The video frame keeps its original aspect ratio. Place the mark clear of the title bar.
	let art_h = h * 0.94;
	let art_w = art_h * 16. / 9.;
	let center = rect.left() + w * 0.789;
	let top = rect.bottom() - art_h;
	let mark = pos2(center, top + art_h * 0.367);
	let gold =
		|alpha: u8| Color32::from_rgba_unmultiplied(255, 213, 127, (f32::from(alpha) * 0.77) as u8);
	let (enabled, transparency, _) = crate::design::window_effects();
	let opacity = if enabled {
		1. - f32::from(transparency.min(100)) / 100.
	} else {
		1.
	};
	paint.rect_filled(
		rect,
		0,
		Color32::from_rgb(23, 12, 36).gamma_multiply(opacity),
	);
	let mut mesh = Mesh::with_texture(handle.id());
	for y in 0..=10 {
		for x in 0..=24 {
			let u = x as f32 / 24.;
			let v = y as f32 / 10.;
			let pos = rect.min + vec2(w * u, h * v);
			let uv = pos2(0.5 + (pos.x - center) / art_w, (pos.y - top) / art_h);
			let wash = (0.04 + 0.96 * ((u - 0.255) / 0.485).clamp(0., 1.)) * (v * 7.).min(1.);
			let col = Color32::from_white_alpha((255. * wash * opacity) as u8);
			mesh.vertices.push(egui::epaint::Vertex {
				pos,
				uv,
				color: col,
			});
			let i = y * 25 + x;
			if x > 0 && y > 0 {
				mesh.add_triangle(i - 26, i - 25, i);
				mesh.add_triangle(i - 26, i, i - 1);
			}
		}
	}
	paint.add(egui::Shape::mesh(mesh));
	let radius = (h * 0.213).min(w * 0.145);
	let pivot = pos2(center - w * 0.221, top + art_h * 0.405);
	let ray = |a: f32| egui::Vec2::angled(a - FRAC_PI_2);
	let at = |a: f32, d: f32| pivot + ray(a) * d * radius;
	paint.circle_filled(
		pivot,
		radius * 1.03,
		Color32::from_rgba_unmultiplied(30, 12, 37, 92),
	);
	for (r, weight) in [
		(1.03, 1.),
		(1., 2.),
		(0.944, 0.75),
		(0.738, 1.),
		(0.70, 1.),
		(0.21, 1.),
	] {
		paint.circle_stroke(pivot, radius * r, Stroke::new(weight, gold(225)));
	}
	let roman = [
		"XII", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI",
	];
	for i in 0..60 {
		let a = TAU * i as f32 / 60.;
		let big = i % 5 == 0;
		paint.line_segment(
			[at(a, 1.), at(a, if big { 0.915 } else { 0.955 })],
			Stroke::new(if big { 2. } else { 0.85 }, gold(240)),
		);
		if big {
			paint.text(
				at(a, 0.829),
				egui::Align2::CENTER_CENTER,
				roman[i / 5],
				egui::FontId::proportional((radius * 0.117).clamp(10., 31.)),
				gold(255),
			);
		}
		if i % 2 == 0 {
			paint.circle_filled(at(a - t, 0.65), if big { 2. } else { 1. }, gold(176));
		}
	}
	let seconds = f.dial;
	for (angle, len, thick) in [
		(seconds * TAU / 43200., 0.48, 0.024),
		(seconds * TAU / 3600., 0.675, 0.016),
		(seconds * TAU / 60., 0.92, 0.007),
	] {
		let side = ray(angle).rot90() * thick * radius;
		paint.add(egui::Shape::convex_polygon(
			vec![
				at(angle, -0.14),
				at(angle, 0.16) + side,
				at(angle, len),
				at(angle, 0.16) - side,
			],
			gold(255),
			Stroke::NONE,
		));
	}
	paint.circle_filled(pivot, 0.045 * radius, gold(255));
	paint.circle_filled(pivot, 0.023 * radius, Color32::from_rgb(71, 31, 45));
	// Gold flecks rise on separate paths and fade at both ends.
	for n in 0..if f.economy { 18 } else { 42 } {
		let k = n as f32;
		let age = (k * 0.618034 + t / TAU).fract();
		let pos = rect.left_bottom()
			+ vec2(
				w * (0.23 + 0.76 * (k * 0.32341).fract()) + 8. * (t + k).sin(),
				-h * age,
			);
		paint.circle_filled(
			pos,
			1. + k % 3. * 0.48,
			gold((224. * (age * std::f32::consts::PI).sin()) as u8),
		);
	}
	let pulse = 0.5 + 0.5 * (t * 3.).sin();
	let r = art_h * (0.032 + 0.004 * pulse);
	for i in 1..=8 {
		paint.circle_filled(
			mark,
			r * (1. + i as f32 * 0.18),
			gold((6. + pulse * 5.) as u8),
		);
	}
	let tip = |i: i32| mark + ray(i as f32 * TAU / 5. + 0.48) * r;
	for i in 0..5 {
		let half = |j: i32| mark + ray((j as f32 + 0.5) * TAU / 5. + 0.48) * r * 0.43;
		paint.add(egui::Shape::convex_polygon(
			vec![mark, half(i - 1), tip(i), half(i)],
			Color32::from_rgb(255, 250, 202),
			Stroke::NONE,
		));
	}
	true
}
pub(super) fn palette_mode() -> Motion {
	let mode = CURRENT.get().mode;
	if mode.is_illustrated() || mode == Motion::Pulse333 {
		mode
	} else {
		Motion::Off
	}
}
pub(super) fn pulse_333_active() -> bool {
	CURRENT.get().mode == Motion::Pulse333
}
pub(super) fn pulse_333_palette() -> crate::design::Palette {
	pulse::dark_palette()
}

pub(super) fn reveal(p: &mut crate::design::Palette) {
	let frame = CURRENT.get();
	if frame.mode == Motion::Off {
		return;
	}

	let factor = if frame.mode == Motion::Dio {
		1. - 0.72 * frame.strength.sqrt()
	} else {
		1. - 0.82 * frame.strength.sqrt()
	};
	for layer in [
		&mut p.base,
		&mut p.sidebar,
		&mut p.chat,
		&mut p.canvas,
		&mut p.surface,
	] {
		*layer = layer.gamma_multiply(factor);
	}
}

// The desktop owns the single GPU texture. No cover pixels or audio samples are retained here.
#[derive(Clone, Copy, Default)]
struct Media {
	motion: Motion,
	texture: Option<(egui::TextureId, egui::Vec2)>,
	level: f32,
	colors: Option<[Color32; 2]>,
	spectrum: Option<Spectrum>,
}
thread_local! {static MEDIA: Cell<Media> = Cell::new(Media::default());}

pub fn set_backdrop_media(motion: Motion, texture: Option<&egui::TextureHandle>, level: f32) {
	MEDIA.set(Media {
		motion,
		texture: texture.map(|t| (t.id(), t.resolution_vec2())),
		level: level.clamp(0., 1.),
		colors: None,
		spectrum: None,
	});
}

pub fn set_music_backdrop(
	motion: Motion,
	texture: Option<&egui::TextureHandle>,
	level: f32,
	colors: Option<[Color32; 2]>,
	spectrum: Option<Spectrum>,
) {
	MEDIA.set(Media {
		motion,
		texture: texture.map(|t| (t.id(), t.resolution_vec2())),
		level: level.clamp(0., 1.),
		colors: colors.filter(|_| texture.is_some()),
		spectrum,
	});
}

/// True for live frequency measurements, including a legitimately silent output.
pub fn music_spectrum_active() -> bool {
	let media = MEDIA.get();
	media.motion.is_pulse() && media.spectrum.is_some()
}

fn background_painter(ctx: &Context, rect: Rect) -> egui::Painter {
	let mut painter = ctx
		.layer_painter(egui::LayerId::background())
		.with_clip_rect(rect);
	let (enabled, transparency, _) = crate::design::window_effects();
	if enabled {
		painter.set_opacity(1. - f32::from(transparency.min(100)) / 100.);
	}
	painter
}

// Light themes can use dark ink, including third-party themes in system mode.
fn shade_for_ink(ctx: &Context, painter: &egui::Painter, rect: Rect, strength: f32) {
	let ink =
		crate::design::colors(ctx.theme() == egui::Theme::Dark, crate::design::variant()).text;
	let veil = if crate::design::luminance(ink) < 0.35 {
		Color32::from_white_alpha(175)
	} else {
		// At high intensity the chat panels are nearly transparent. Keep white
		// album covers and celestial highlights from washing out light messages.
		Color32::from_black_alpha((82. * strength) as u8)
	};
	painter.rect_filled(rect, 0, veil);
}

pub(super) fn paint_media(ctx: &Context, rect: Rect) -> bool {
	let frame = CURRENT.get();
	let mut media = MEDIA.get();
	if media.motion != frame.mode {
		media = Media::default();
	}
	if !rect.is_finite() || rect.width() < 1. || rect.height() < 1. {
		return false;
	}
	if frame.mode.is_pulse() {
		pulse::paint(ctx, rect, frame, media.texture.map(|v| v.0));
		return true;
	}
	if frame.mode.is_illustrated() {
		if let Some(texture) = media.texture {
			illustrated::paint(ctx, rect, frame, texture);
			return true;
		}
		return false;
	}
	if matches!(
		frame.mode,
		Motion::MoonTide | Motion::PolarSky | Motion::NeonHorizon
	) {
		scenes::paint(ctx, rect, frame);
		return true;
	}
	if !frame.mode.is_clip() {
		return false;
	}
	let Some((id, size)) = media.texture else {
		return false;
	};
	let painter = ctx.layer_painter(egui::LayerId::background());
	let (enabled, transparency, _) = crate::design::window_effects();
	let opacity = if enabled {
		1. - f32::from(transparency.min(100)) / 100.
	} else {
		1.
	};
	let uv = crate::avatars::cover_uv(size, rect.size());
	// Keep bright snow and yellow highlights behind the foreground text.
	let tint = if frame.mode == Motion::Signalis {
		255
	} else {
		186
	};
	painter.image(
		id,
		rect,
		uv,
		Color32::from_gray(tint).gamma_multiply(opacity),
	);
	// Shade the start of chat lines, leaving the artwork clear on the right.
	let ink =
		crate::design::colors(ctx.theme() == egui::Theme::Dark, crate::design::variant()).text;
	let shade = if crate::design::luminance(ink) > 0.35 {
		Color32::from_black_alpha(140)
	} else {
		Color32::from_white_alpha(185)
	}
	.gamma_multiply(opacity);
	let mut veil = Mesh::default();
	for (u, tint) in [(0., shade), (0.35, shade), (0.72, Color32::TRANSPARENT)] {
		let x = rect.left() + rect.width() * u;
		veil.colored_vertex(pos2(x, rect.top()), tint);
		veil.colored_vertex(pos2(x, rect.bottom()), tint);
	}
	for i in [0, 2] {
		veil.add_triangle(i, i + 1, i + 2);
		veil.add_triangle(i + 2, i + 1, i + 3);
	}
	painter.add(egui::Shape::mesh(veil));
	true
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn dial_tracks_local_clock_across_a_stop_and_midnight() {
		let mut frame = Frame::default();
		let at = |s| time::OffsetDateTime::from_unix_timestamp(s).unwrap();
		frame.sync_dial(at(13 * 3600 + 10 * 60 + 52));
		assert_eq!(frame.dial, 4252.);
		frame.stop_until = Some(10.);
		frame.sync_dial(at(86399));
		assert_eq!(frame.dial, 4252.);
		frame.stop_until = None;
		frame.sync_dial(at(86400));
		assert_eq!(frame.dial, 0.);
		frame.sync_dial(at(86403));
		assert_eq!(frame.dial, 3.);
	}
	#[test]
	fn stop_uses_active_seconds_and_recovers() {
		let mut f = Frame::default();
		let mut p = Preferences {
			motion: Motion::Dio,
			..Default::default()
		};
		for i in 0..=9 {
			f.tick(p, i as f64 / 10., true, false, || panic!());
		}
		f.tick(p, 1., true, false, || true);
		assert_eq!(f.stop_until, Some(6.));
		let before = f.phase;
		f.tick(p, 5.9, true, false, || panic!());
		assert_eq!(f.phase, before);
		f.tick(p, 6., true, false, || panic!());
		assert!(f.stop_until.is_none());
		p.time_stop = false;
		f.tick(p, 7., true, false, || panic!());
		assert_ne!(f.phase, before);
		f.tick(p, 8., true, true, || panic!());
		assert!(f.stop_until.is_some());
		f.tick(p, 9., true, true, || panic!());
		assert!(f.stop_until.is_none());
		p.time_stop = true;
		f.tick(p, 20., false, false, || panic!());
		f.tick(p, 100., true, false, || panic!());
	}
	#[test]
	fn hidden_layers_disable_pulse_and_the_live_meter_follows_its_source() {
		let ctx = Context::default();
		let mut prefs = Preferences {
			motion: Motion::Pulse,
			pulse_background: false,
			pulse_ripples: false,
			pulse_cover: false,
			pulse_equalizer: false,
			pulse_particles: false,
			pulse_waves: false,
			..Default::default()
		};
		let out = ctx.run_ui(Default::default(), |_| {
			set_music_backdrop(Motion::Pulse, None, 0., None, Some(Spectrum::default()));
			assert!(music_spectrum_active());
			animate(&ctx, prefs);
			assert!(!enabled());
			prefs.pulse_waves = true;
			animate(&ctx, prefs);
			assert!(enabled());
			set_music_backdrop(Motion::Pulse, None, 0.7, None, None);
			assert!(!music_spectrum_active());
			set_backdrop_media(Motion::Off, None, 0.);
			animate(&ctx, Preferences::default());
		});
		out.drop_without_applying_deltas();
	}

	#[test]
	fn pulse_start_switch_and_stop_render_only_matching_art() {
		let ctx = Context::default();
		let original = crate::design::control_colors(false, crate::design::variant());
		let tex = ctx.load_texture(
			"album",
			egui::ColorImage::filled([4, 4], Color32::from_gray(140)),
			Default::default(),
		);
		for (mode, source, size) in [
			(Motion::Pulse, Motion::Pulse, vec2(1280., 720.)),
			(Motion::Pulse333, Motion::Pulse, vec2(320., 440.)),
			(Motion::Pulse333, Motion::Pulse333, vec2(1440., 900.)),
			(Motion::Pulse, Motion::Pulse333, vec2(1280., 720.)),
		] {
			let rect = Rect::from_min_size(egui::Pos2::ZERO, size);
			let pulse = Spectrum {
				sub: 1.,
				bass: 1.,
				mid: 0.6,
				high: 0.8,
			};
			set_music_backdrop(source, Some(&tex), 1., Some([Color32::RED; 2]), Some(pulse));
			let mut out = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(rect),
					focused: true,
					..Default::default()
				},
				|_| {
					animate(
						&ctx,
						Preferences {
							motion: mode,
							intensity: 100,
							..Default::default()
						},
					);
					let p = crate::design::control_colors(false, crate::design::variant());
					if mode == Motion::Pulse333 {
						assert_eq!(p.chat, Color32::from_gray(18));
						assert!(p.accent.r() > p.accent.b() * 2);
					} else {
						assert_eq!(p.chat, original.chat);
					}
					assert!(paint_media(&ctx, rect));
					assert!(!paint_media(&ctx, Rect::EVERYTHING));
				},
			);
			let shapes = std::mem::take(&mut out.shapes);
			let scale = out.pixels_per_point;
			out.drop_without_applying_deltas();
			let prim = ctx.tessellate(shapes, scale);
			assert!(!prim.is_empty());
			let mut has_art = false;
			for item in prim {
				if let egui::epaint::Primitive::Mesh(m) = item.primitive {
					assert!(m.is_valid() && m.vertices.iter().all(|v| v.pos.is_finite()));
					has_art |= m.texture_id == tex.id();
				}
			}
			assert_eq!(has_art, mode == source);
		}
		set_backdrop_media(Motion::Off, None, 0.);
		animate(&ctx, Preferences::default());
		assert!(!pulse_333_active());
	}

	#[test]
	fn illustrated_palette_restores_colors_and_respects_accessibility() {
		let ctx = Context::default();
		let palette = || crate::design::control_colors(true, crate::design::variant());
		let original = palette();
		let tex = ctx.load_texture(
			"fixture",
			egui::ColorImage::filled([16, 9], Color32::WHITE),
			Default::default(),
		);
		let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(320., 720.));
		let out = ctx.run_ui(Default::default(), |_| {
			let mut last = original.accent;
			for motion in [Motion::Sakura, Motion::NightTrain, Motion::SolarEclipse] {
				let prefs = Preferences {
					motion,
					intensity: 100,
					..Default::default()
				};
				crate::design::animate(&ctx, prefs);
				let p = palette();
				assert_ne!(p.accent, last);
				assert!(crate::design::luminance(p.accent) > 0.42);
				last = p.accent;
				set_backdrop_media(Motion::Signalis, Some(&tex), 0.);
				assert!(!paint_media(&ctx, rect));
				set_backdrop_media(motion, Some(&tex), 0.);
				assert!(paint_media(&ctx, rect));
				for muted in [
					Preferences {
						reduce_motion: true,
						..prefs
					},
					Preferences {
						high_contrast: true,
						..prefs
					},
					Preferences {
						intensity: 0,
						..prefs
					},
				] {
					crate::design::animate(&ctx, muted);
					assert!(!enabled() && !paint_media(&ctx, rect));
				}
				assert_eq!(palette().accent, original.accent);
				assert_eq!(palette().chat, original.chat);
			}
			set_backdrop_media(Motion::Off, None, 0.);
		});
		out.drop_without_applying_deltas();
	}

	#[test]
	fn media_is_scoped_to_the_current_theme() {
		let ctx = Context::default();
		let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.));
		let out = ctx.run_ui(Default::default(), |_| {
			let tex = ctx.load_texture(
				"test",
				egui::ColorImage::filled([2, 2], Color32::WHITE),
				Default::default(),
			);
			let mut p = Preferences {
				motion: Motion::Giorno,
				..Default::default()
			};
			animate(&ctx, p);
			set_backdrop_media(Motion::Meimei, Some(&tex), 0.);
			assert!(!paint_media(&ctx, rect));
			set_backdrop_media(Motion::Giorno, Some(&tex), 0.);
			assert!(paint_media(&ctx, rect));
			p.motion = Motion::Pulse;
			animate(&ctx, p);
			assert!(paint_media(&ctx, rect));
			p.intensity = 0;
			animate(&ctx, p);
			assert!(!paint_media(&ctx, rect));
			set_backdrop_media(Motion::Off, None, 0.);
		});
		out.drop_without_applying_deltas();
	}
}
