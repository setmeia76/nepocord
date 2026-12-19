//! Native backdrops. Animation advances only in focus. The dial follows local wall time.
use egui::{Color32, Context, Mesh, Rect, Stroke, pos2, vec2};
use model::studio::{Motion, Preferences};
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
	if p.motion == Motion::Off || p.intensity == 0 {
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
	} else if visible {
		ctx.request_repaint_after(std::time::Duration::from_millis(
			if p.economy && p.motion == Motion::Dio {
				200
			} else if p.economy {
				100
			} else {
				40
			},
		));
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
pub(super) fn reveal(p: &mut crate::design::Palette) {
	let frame = CURRENT.get();
	if frame.mode == Motion::Off {
		return;
	}
	let factor = if frame.mode == Motion::Dio {
		1. - 0.72 * frame.strength.sqrt()
	} else {
		1. - 0.46 * frame.strength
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

fn gradient(frame: Frame, rect: Rect, base: Color32) -> Mesh {
	let light = base.r() as u16 + base.g() as u16 + base.b() as u16 > 390;
	let colors = match frame.mode {
		Motion::Aurora => [0x057d88, 0x3840b4, 0x10ac95],
		Motion::Sunset => [0xd84260, 0x8a2879, 0xe68034],
		_ => [0x7633bf, 0x0055ca, 0xf04ec1],
	}
	.map(|rgb: u32| Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
	let mut mesh = Mesh::default();
	let t = frame.phase;
	let blend = if light { 0.44 } else { 0.64 };
	for y in 0..=8u32 {
		for x in 0..=12u32 {
			let u = x as f32 / 12.;
			let v = y as f32 / 8.;
			let a = 0.5 + 0.5 * (t + u * 4. + (v * 4. - t).sin()).sin();
			let b = (0.5 + 0.5 * (t + v * 5. - u * 3.).cos()).powi(2);
			let color =
				crate::design::mix(crate::design::mix(colors[0], colors[1], a), colors[2], b);
			let tint = crate::design::mix(base.to_opaque(), color, blend)
				.gamma_multiply(f32::from(base.a()) / 255.);
			mesh.colored_vertex(
				rect.min + egui::vec2(u * rect.width(), v * rect.height()),
				tint,
			);
			if x > 0 && y > 0 {
				let i = y * 13 + x;
				mesh.add_triangle(i - 14, i - 13, i);
				mesh.add_triangle(i - 14, i, i - 1);
			}
		}
	}
	mesh
}

pub(super) fn animated_mesh(rect: Rect, base: Color32) -> Option<Mesh> {
	let frame = CURRENT.get();
	(frame.mode != Motion::Off).then(|| gradient(frame, rect, base))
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
	fn motion_changes_the_mesh_and_reverts_to_zero_work() {
		let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.));
		let base = Color32::from_rgb(6, 8, 24);
		for mode in [Motion::Aurora, Motion::Sunset, Motion::Prism] {
			let mut f = Frame {
				mode,
				..Default::default()
			};
			let a = gradient(f, rect, base);
			f.phase = 1.;
			let b = gradient(f, rect, base);
			assert!(a.is_valid() && b.is_valid());
			assert_eq!(a.vertices.len(), 117);
			assert_ne!(a.vertices[7].color, b.vertices[7].color);
		}
		animate(&Context::default(), Preferences::default());
		assert!(animated_mesh(rect, base).is_none());
	}
}
