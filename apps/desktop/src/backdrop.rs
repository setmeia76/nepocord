//! Local-only animation. Decode at most one frame ahead and reuse one texture.
//! The bundled clips are silent Annex B, 10 fps, with access-unit delimiters and no B frames.
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use model::studio::{Motion, Preferences};
use openh264::{decoder::Decoder, formats::YUVSource};
use std::time::{Duration, Instant};
use tokio::{runtime::Runtime, sync::oneshot};

fn stream(mode: Motion) -> Option<&'static [u8]> {
	match mode {
		Motion::Giorno => Some(include_bytes!("../../../assets/ambience/giorno.h264")),
		Motion::Meimei => Some(include_bytes!("../../../assets/ambience/meimei.h264")),
		Motion::Signalis => Some(include_bytes!("../../../assets/ambience/signalis.h264")),
		_ => None,
	}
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
		let mode = if active && p.intensity > 0 && !p.high_contrast && !p.reduce_motion {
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
		if mode.is_clip() {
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
		let level = if mode == Motion::Pulse && p.local_apps && visible {
			let feed = self
				.music
				.get_or_insert_with(|| music::start(runtime, ctx.clone()));
			let (art, level) = feed.take();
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
			level
		} else {
			self.music = None;
			self.colors = None;
			if mode == Motion::Pulse {
				self.texture = None;
			}
			0.
		};
		#[cfg(target_os = "windows")]
		if mode == Motion::Pulse {
			ui::design::set_music_backdrop(self.texture.as_ref(), level, self.colors);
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

	#[derive(Default)]
	pub(super) struct Feed {
		// No update, clear previous art, or replace with the new track.
		cover: Mutex<Option<Option<Artwork>>>,
		level: Mutex<f32>,
	}
	impl Feed {
		pub(super) fn take(&self) -> (Option<Option<Artwork>>, f32) {
			(
				self.cover.lock().unwrap().take(),
				*self.level.lock().unwrap(),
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

	pub(super) fn start(runtime: &Runtime, ctx: egui::Context) -> Arc<Feed> {
		let feed = Arc::<Feed>::default();
		// Dropping the only owner cancels the monitor and isolates late results.
		let weak = Arc::downgrade(&feed);
		runtime.spawn_blocking(move || {
			platform::spotify_session::monitor_music(
				|| weak.strong_count() != 0,
				|bytes| {
					let stopped = bytes.is_none();
					// Extract colors once on the decoder worker, never in the render loop.
					let cover = bytes.and_then(thumbnail).map(|image| {
						let colors = ui::design::album_palette(&image);
						(image, colors)
					});
					if let Some(target) = weak.upgrade() {
						*target.cover.lock().unwrap() = Some(cover);
						if stopped {
							*target.level.lock().unwrap() = 0.;
						}
						ctx.request_repaint();
					}
				},
				|peak| {
					if let Some(target) = weak.upgrade() {
						let mut level = target.level.lock().unwrap();
						// Immediate attack, short decay to bridge audio samples between paints.
						*level = peak.max(*level * 0.70);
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
		let seed = |monitor: &mut Backdrop| {
			let img = ColorImage::filled([4, 4], egui::Color32::RED);
			monitor.colors = Some(ui::design::album_palette(&img));
			monitor.upload(&ctx, img);
			monitor.music = Some(Default::default());
		};
		seed(&mut backdrop);
		backdrop.poll(&runtime, &ctx, prefs, true, true);
		assert!(backdrop.texture.is_some() && backdrop.colors.is_some());
		backdrop.poll(&runtime, &ctx, prefs, true, false);
		assert!(
			backdrop.music.is_none() && backdrop.texture.is_none() && backdrop.colors.is_none()
		);
		seed(&mut backdrop);
		prefs.local_apps = false;
		backdrop.poll(&runtime, &ctx, prefs, true, true);
		assert!(
			backdrop.music.is_none() && backdrop.texture.is_none() && backdrop.colors.is_none()
		);
		seed(&mut backdrop);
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
