//! Local-only animation. Decode at most one frame ahead and reuse one texture.
//! The bundled clips are silent Annex B, 10 fps, with access-unit delimiters and no B frames.
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use model::studio::{Motion, Preferences};
use openh264::{decoder::Decoder, formats::YUVSource};
use std::time::{Duration, Instant};
use tokio::{runtime::Runtime, sync::oneshot};

/// Run before creating the first audio worker. A write failure must not prevent
/// recovery for this launch. No preferences are written on normal launches.
pub(super) fn recover(store: &local_store::LocalStore, saved: &mut local_store::AppPreferences) {
	if saved.studio.motion.is_pulse() {
		saved.studio.motion = Motion::Off;
		if store.save_app_preferences(saved).is_err() {
			eprintln!("Could not persist the music theme reset.");
		}
	}
}

fn stream(mode: Motion) -> Option<&'static [u8]> {
	match mode {
		Motion::Giorno => Some(include_bytes!("../../../assets/ambience/giorno.h264")),
		Motion::Meimei => Some(include_bytes!("../../../assets/ambience/meimei.h264")),
		Motion::Signalis => Some(include_bytes!("../../../assets/ambience/signalis.h264")),
		_ => None,
	}
}

fn illustration(mode: Motion) -> Option<ColorImage> {
	let bytes: &[u8] = match mode {
		Motion::Sakura => include_bytes!("../../../assets/ambience/sakura.jpg"),
		Motion::NightTrain => include_bytes!("../../../assets/ambience/rain.jpg"),
		Motion::SolarEclipse => include_bytes!("../../../assets/ambience/eclipse.jpg"),
		_ => return None,
	};
	let rgb = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
		.ok()?
		.into_rgb8();
	Some(ColorImage::from_rgb(
		[rgb.width() as usize, rgb.height() as usize],
		&rgb,
	))
}

struct Film {
	decoder: Decoder,
	data: &'static [u8],
	frames: Vec<usize>,
	index: usize,
	rgba: Vec<u8>,
}

impl Film {
	fn new(mode: Motion) -> Option<Self> {
		let data = stream(mode)?;
		let mut frames: Vec<_> = data
			.windows(5)
			.enumerate()
			.filter_map(|(offset, nal)| (nal == [0, 0, 0, 1, 9]).then_some(offset))
			.collect();
		if frames.first() != Some(&0) {
			return None;
		}
		frames.push(data.len());
		Some(Self {
			decoder: Decoder::new().ok()?,
			data,
			frames,
			index: 0,
			rgba: Vec::new(),
		})
	}

	fn advance(&mut self, skip: bool) -> Option<ColorImage> {
		for i in 0..=usize::from(skip) {
			let bytes = &self.data[self.frames[self.index]..self.frames[self.index + 1]];
			self.index = (self.index + 1) % (self.frames.len() - 1);
			let frame = self.decoder.decode(bytes).ok()??;
			if skip && i == 0 {
				continue;
			}
			let (w, h) = frame.dimensions();
			self.rgba.resize(w * h * 4, 0);
			frame.write_rgba8(&mut self.rgba);
			return Some(ColorImage::from_rgba_premultiplied([w, h], &self.rgba));
		}
		None
	}
}

#[derive(Default)]
pub(super) struct Backdrop {
	mode: Motion,
	texture: Option<TextureHandle>,
	film: Option<Film>,
	pending: Option<oneshot::Receiver<Option<(Film, ColorImage)>>>,
	still: Option<oneshot::Receiver<Option<ColorImage>>>,
	next: Option<Instant>,
	failed: bool,
	#[cfg(target_os = "windows")]
	music: Option<std::sync::Arc<music::Feed>>,
	#[cfg(target_os = "windows")]
	colors: Option<[egui::Color32; 2]>,
}

impl Backdrop {
	fn upload(&mut self, ctx: &egui::Context, image: ColorImage) {
		match &mut self.texture {
			Some(tex) => tex.set(image, TextureOptions::LINEAR),
			None => {
				self.texture =
					Some(ctx.load_texture("nepocord-backdrop", image, TextureOptions::LINEAR))
			}
		}
	}

	// A theme change drops the receiver. Late results can never replace another
	// theme's texture, even when the user switches back to the original theme.
	fn load_still(&mut self, runtime: &Runtime, ctx: &egui::Context) {
		if self.texture.is_some() || self.failed {
			return;
		}
		if let Some(rx) = &mut self.still {
			match rx.try_recv() {
				Ok(Some(image)) => self.upload(ctx, image),
				Err(oneshot::error::TryRecvError::Empty) => return,
				_ => self.failed = true,
			}
			self.still = None;
			return;
		}
		let mode = self.mode;
		let wake = ctx.clone();
		let (tx, rx) = oneshot::channel();
		self.still = Some(rx);
		runtime.spawn_blocking(move || {
			if !tx.is_closed() && tx.send(illustration(mode)).is_ok() {
				wake.request_repaint();
			}
		});
	}

	fn video(&mut self, runtime: &Runtime, ctx: &egui::Context, economy: bool) {
		let now = Instant::now();
		if self.failed {
			return;
		}
		if let Some(deadline) = self.next
			&& deadline > now
		{
			ctx.request_repaint_after(deadline - now);
			return;
		}
		if let Some(rx) = &mut self.pending {
			match rx.try_recv() {
				Ok(Some((film, image))) => {
					self.pending = None;
					self.film = Some(film);
					self.upload(ctx, image);
				}
				Err(oneshot::error::TryRecvError::Empty) => return,
				_ => {
					self.pending = None;
					self.failed = true;
					return;
				}
			}
		}
		let mode = self.mode;
		let film = self.film.take();
		let first = film.is_none();
		let delay = if first {
			0
		} else if economy {
			200
		} else {
			100
		};
		let deadline = now + Duration::from_millis(delay);
		self.next = Some(deadline);
		let wake = ctx.clone();
		let (tx, rx) = oneshot::channel();
		self.pending = Some(rx);
		runtime.spawn_blocking(move || {
			if tx.is_closed() {
				return;
			}
			let frame = film.or_else(|| Film::new(mode)).and_then(|mut f| {
				let image = f.advance(!first && economy)?;
				Some((f, image))
			});
			if tx.send(frame).is_ok() {
				wake.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
			}
		});
	}

	pub(super) fn poll(
		&mut self,
		runtime: &Runtime,
		ctx: &egui::Context,
		p: Preferences,
		active: bool,
		visible: bool,
	) {
		let mode = if active
			&& p.intensity > 0
			&& !p.high_contrast
			&& !p.reduce_motion
			&& (!p.motion.is_pulse() || p.pulse_enabled())
		{
			p.motion
		} else {
			Motion::Off
		};
		if mode != self.mode {
			*self = Self {
				mode,
				..Default::default()
			};
		}
		if mode.is_illustrated() {
			self.load_still(runtime, ctx);
		} else if mode.is_clip() {
			if visible {
				self.video(runtime, ctx, p.economy);
			} else {
				// Keep the last image while visible behind another app. The
				// queued decoder and CPU pixels need not survive a gaming session.
				self.pending = None;
				self.film = None;
				self.next = None;
			}
		}
		#[cfg(target_os = "windows")]
		let (level, spectrum) =
			if mode.is_pulse() && (p.local_apps || p.pulse_system_audio) && visible {
				if self.music.as_ref().is_some_and(|feed| !feed.matches(p)) {
					// Release the prior source and its artwork before enabling a new one.
					self.music = None;
					self.colors = None;
					self.texture = None;
				}
				let feed = self
					.music
					.get_or_insert_with(|| music::start(runtime, ctx.clone(), p));
				let (art, signal) = feed.take();
				match art {
					Some(Some((image, colors))) => {
						self.colors = Some(colors);
						self.upload(ctx, image);
					}
					Some(None) => {
						self.colors = None;
						self.texture = None;
					}
					None => {}
				}
				signal
			} else {
				self.music = None;
				self.colors = None;
				if mode.is_pulse() {
					self.texture = None;
				}
				(0., None)
			};
		#[cfg(target_os = "windows")]
		if mode.is_pulse() {
			ui::design::set_music_backdrop(
				mode,
				self.texture.as_ref(),
				level,
				self.colors,
				spectrum,
			);
			return;
		}
		ui::design::set_backdrop_media(mode, self.texture.as_ref(), 0.);
	}
}

#[cfg(target_os = "windows")]
mod music {
	use super::*;
	use std::io::Cursor;
	use std::sync::{Arc, Mutex};

	type Artwork = (ColorImage, [egui::Color32; 2]);

	use model::studio::{Quality, Spectrum};

	#[derive(Default)]
	struct Signal {
		level: f32,
		spectrum: Option<Spectrum>,
		sampled: Option<Instant>,
	}
	impl Signal {
		fn current(&self) -> (f32, Option<Spectrum>) {
			if self
				.sampled
				.is_some_and(|at| at.elapsed() <= Duration::from_millis(180))
			{
				(self.level, self.spectrum)
			} else {
				(0., None)
			}
		}
		fn update(&mut self, level: f32, bands: Option<Spectrum>, retain: f32) {
			// Keep brief transients between two visual frames. Reset if an SMTC
			// lookup stalls instead of showing the previous peak indefinitely.
			let (prior, previous) = self.current();
			self.level = level.max(prior * retain);
			self.spectrum = match (bands, previous) {
				(Some(b), Some(old)) => Some(Spectrum {
					sub: b.sub.max(old.sub * retain),
					bass: b.bass.max(old.bass * retain),
					mid: b.mid.max(old.mid * retain),
					high: b.high.max(old.high * retain),
				}),
				_ => bands,
			};
			self.sampled = Some(Instant::now());
		}
	}

	pub(super) struct Feed {
		source: (bool, bool, Quality, Motion),
		// No update, clear previous art, or replace with the new track.
		cover: Mutex<Option<Option<Artwork>>>,
		signal: Mutex<Signal>,
	}
	impl Feed {
		pub(super) fn new(p: Preferences) -> Self {
			Self {
				source: Self::source(p),
				cover: Mutex::default(),
				signal: Mutex::default(),
			}
		}
		fn source(p: Preferences) -> (bool, bool, Quality, Motion) {
			(p.local_apps, p.pulse_system_audio, p.quality(), p.motion)
		}
		pub(super) fn matches(&self, p: Preferences) -> bool {
			self.source == Self::source(p)
		}
		pub(super) fn take(&self) -> (Option<Option<Artwork>>, (f32, Option<Spectrum>)) {
			(
				self.cover.lock().unwrap().take(),
				self.signal.lock().unwrap().current(),
			)
		}
	}

	pub(super) fn thumbnail(bytes: Vec<u8>) -> Option<ColorImage> {
		let mut reader = image::ImageReader::new(Cursor::new(bytes))
			.with_guessed_format()
			.ok()?;
		let mut limits = image::Limits::default();
		limits.max_image_width = Some(2048);
		limits.max_image_height = Some(2048);
		limits.max_alloc = Some(24 * 1024 * 1024);
		reader.limits(limits);
		let art = reader.decode().ok()?;
		let side = art.width().min(art.height());
		if side == 0 {
			return None;
		}
		let square = if art.width() == art.height() {
			art
		} else {
			art.crop_imm(
				(art.width() - side) / 2,
				(art.height() - side) / 2,
				side,
				side,
			)
		};
		let edge = side.min(384);
		let rgb = square.thumbnail(edge, edge).into_rgb8();
		Some(ColorImage::from_rgb([edge as usize; 2], &rgb))
	}

	// Apply the print treatment once per track, before uploading a single texture.
	pub(super) fn prepare(mut image: ColorImage, mode: Motion) -> Artwork {
		if mode == Motion::Pulse333 {
			for pixel in image.pixels_mut() {
				let y = (54 * u32::from(pixel.r())
					+ 183 * u32::from(pixel.g())
					+ 19 * u32::from(pixel.b())
					+ 128)
					>> 8;
				// Soft black floor and subdued highlights preserve chat contrast.
				let v = (((y as i32 - 16) * 215 / 222) + 9).clamp(9, 224) as u8;
				*pixel = egui::Color32::from_gray(v);
			}
		}
		let colors = ui::design::album_palette(&image);
		(image, colors)
	}

	pub(super) fn start(runtime: &Runtime, ctx: egui::Context, p: Preferences) -> Arc<Feed> {
		let feed = Arc::new(Feed::new(p));
		let retain = match p.quality() {
			Quality::Economy => 0.65,
			Quality::Balanced => 0.75,
			Quality::Ultra => 0.81,
		};
		// Dropping the only owner cancels the monitor and isolates late results.
		let weak = Arc::downgrade(&feed);
		runtime.spawn_blocking(move || {
			platform::spotify_session::monitor_music(
				p,
				|| weak.strong_count() != 0,
				|bytes| {
					let stopped = bytes.is_none();
					// Extract colors once on the decoder worker, never in the render loop.
					let cover = bytes
						.and_then(thumbnail)
						.map(|image| prepare(image, p.motion));
					if let Some(target) = weak.upgrade() {
						*target.cover.lock().unwrap() = Some(cover);
						if stopped && !p.pulse_system_audio {
							*target.signal.lock().unwrap() = Signal::default();
						}
						ctx.request_repaint();
					}
				},
				|peak, spectrum| {
					if let Some(target) = weak.upgrade() {
						target.signal.lock().unwrap().update(peak, spectrum, retain);
					}
				},
			);
		});
		feed
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn illustrated_scenes_decode_and_release_the_previous_texture() {
		let runtime = Runtime::new().unwrap();
		let ctx = egui::Context::default();
		let mut backdrop = Backdrop::default();
		let mut prefs = Preferences::default();
		for motion in [Motion::NightTrain, Motion::Sakura, Motion::SolarEclipse] {
			prefs.motion = motion;
			backdrop.poll(&runtime, &ctx, prefs, true, true);
			assert!(backdrop.texture.is_none() && backdrop.still.is_some());
			let image = runtime
				.block_on(backdrop.still.take().unwrap())
				.unwrap()
				.unwrap();
			let [w, h] = image.resolution();
			assert!(w > h && w * h <= 1920 * 1080);
			backdrop.upload(&ctx, image);
			let id = backdrop.texture.as_ref().unwrap().id();
			backdrop.poll(&runtime, &ctx, prefs, true, false);
			assert_eq!(backdrop.texture.as_ref().unwrap().id(), id);
			assert!(backdrop.still.is_none() && backdrop.pending.is_none());
		}
		backdrop.poll(&runtime, &ctx, prefs, false, false);
		assert!(backdrop.texture.is_none() && backdrop.still.is_none());
	}

	#[test]
	fn background_work_stops_when_paused_or_disabled() {
		let runtime = Runtime::new().unwrap();
		let ctx = egui::Context::default();
		let mut monitor = Backdrop::default();
		let mut p = Preferences {
			motion: Motion::Meimei,
			..Default::default()
		};
		monitor.poll(&runtime, &ctx, p, true, false);
		assert!(monitor.pending.is_none());
		monitor.poll(&runtime, &ctx, p, true, true);
		assert!(monitor.pending.is_some());
		monitor.poll(&runtime, &ctx, p, true, false);
		assert!(monitor.pending.is_none() && monitor.film.is_none() && monitor.next.is_none());
		p.reduce_motion = true;
		monitor.poll(&runtime, &ctx, p, true, true);
		assert!(monitor.pending.is_none() && monitor.texture.is_none());
		assert_eq!(monitor.mode, Motion::Off);
	}

	#[test]
	fn recovery_persists_only_a_music_theme_reset() {
		let store = local_store::LocalStore::open(std::path::Path::new(":memory:")).unwrap();
		for motion in [Motion::Pulse, Motion::Pulse333, Motion::Giorno] {
			let mut saved = local_store::AppPreferences::default();
			saved.studio.motion = motion;
			saved.studio.intensity = 43;
			saved.studio.pulse_particles = false;
			store.save_app_preferences(&saved).unwrap();
			let mut read = store.app_preferences().unwrap();
			assert_eq!(read, saved);
			recover(&store, &mut read);
			if motion != Motion::Giorno {
				saved.studio.motion = Motion::Off;
			}
			assert_eq!(read, saved);
			assert_eq!(store.app_preferences().unwrap(), saved);
		}
	}

	#[test]
	fn bundled_loops_decode_through_wraparound() {
		for mode in [Motion::Giorno, Motion::Meimei, Motion::Signalis] {
			let mut film = Film::new(mode).unwrap();
			let n = film.frames.len() - 1;
			assert!(n >= 60);
			let first = film.advance(false).unwrap();
			for _ in 1..n {
				assert_eq!(
					film.advance(false).unwrap().resolution(),
					first.resolution()
				);
			}
			assert_eq!(film.advance(false).unwrap().pixels(), first.pixels());
			assert!(film.advance(true).is_some());
			assert_eq!(film.index, 3);
		}
	}
	#[cfg(target_os = "windows")]
	#[test]
	fn pulse_333_is_monochrome_and_cannot_reuse_a_color_feed() {
		let mut original = ColorImage::filled([2, 2], egui::Color32::RED);
		original.pixels_mut()[1] = egui::Color32::WHITE;
		original.pixels_mut()[2] = egui::Color32::BLACK;
		assert_eq!(music::prepare(original.clone(), Motion::Pulse).0, original);
		let dark = music::prepare(original, Motion::Pulse333).0;
		assert!(
			dark.pixels()
				.iter()
				.all(|p| p.r() == p.g() && p.g() == p.b())
		);
		assert!(
			dark.pixels()[1].r() > dark.pixels()[0].r()
				&& dark.pixels()[0].r() > dark.pixels()[2].r()
		);
		let mut p = Preferences {
			motion: Motion::Pulse,
			..Default::default()
		};
		let feed = music::Feed::new(p);
		p.motion = Motion::Pulse333;
		assert!(!feed.matches(p));
	}

	#[cfg(target_os = "windows")]
	#[test]
	fn music_cover_and_colors_are_released_together() {
		let runtime = Runtime::new().unwrap();
		let ctx = egui::Context::default();
		let mut prefs = Preferences {
			motion: Motion::Pulse,
			..Default::default()
		};
		let mut backdrop = Backdrop {
			mode: Motion::Pulse,
			..Default::default()
		};
		// Inject a dormant feed so the test never opens the user's media session.
		let seed = |monitor: &mut Backdrop, prefs: Preferences| {
			let img = ColorImage::filled([4, 4], egui::Color32::RED);
			monitor.colors = Some(ui::design::album_palette(&img));
			monitor.upload(&ctx, img);
			monitor.music = Some(std::sync::Arc::new(music::Feed::new(prefs)));
		};
		seed(&mut backdrop, prefs);
		backdrop.poll(&runtime, &ctx, prefs, true, true);
		assert!(backdrop.texture.is_some() && backdrop.colors.is_some());
		backdrop.poll(&runtime, &ctx, prefs, true, false);
		assert!(
			backdrop.music.is_none() && backdrop.texture.is_none() && backdrop.colors.is_none()
		);
		seed(&mut backdrop, prefs);
		prefs.local_apps = false;
		backdrop.poll(&runtime, &ctx, prefs, true, true);
		assert!(
			backdrop.music.is_none() && backdrop.texture.is_none() && backdrop.colors.is_none()
		);
		prefs.pulse_system_audio = true;
		seed(&mut backdrop, prefs);
		backdrop.poll(&runtime, &ctx, prefs, true, true);
		assert!(backdrop.music.is_some());
		prefs.pulse_system_audio = false;
		assert!(!backdrop.music.as_ref().unwrap().matches(prefs));
		prefs.local_apps = true;
		seed(&mut backdrop, prefs);
		let disabled = Preferences {
			pulse_background: false,
			pulse_cover: false,
			pulse_waves: false,
			pulse_ripples: false,
			pulse_particles: false,
			pulse_equalizer: false,
			..prefs
		};
		backdrop.poll(&runtime, &ctx, disabled, true, true);
		assert!(backdrop.music.is_none() && backdrop.mode == Motion::Off);
		seed(&mut backdrop, prefs);
		prefs.motion = Motion::PolarSky;
		backdrop.poll(&runtime, &ctx, prefs, true, true);
		assert!(
			backdrop.music.is_none() && backdrop.texture.is_none() && backdrop.colors.is_none()
		);
		assert!(backdrop.pending.is_none() && backdrop.film.is_none());
		prefs.high_contrast = true;
		backdrop.poll(&runtime, &ctx, prefs, true, true);
		assert_eq!(backdrop.mode, Motion::Off);
	}

	#[cfg(target_os = "windows")]
	#[test]
	fn cover_is_square_bounded_and_tolerates_missing_data() {
		assert!(music::thumbnail(vec![]).is_none());
		let mut file = std::io::Cursor::new(Vec::new());
		image::RgbImage::new(800, 512)
			.write_to(&mut file, image::ImageFormat::Png)
			.unwrap();
		assert_eq!(
			music::thumbnail(file.into_inner()).unwrap().resolution(),
			[384, 384]
		);
	}
}
