//! The worker owns its popup, bitmap and DC. Only the foreground client's
//! position and image path are queried; nothing is installed into the game.
#![allow(unsafe_code)]
use super::{OverlayCorner, POLL, Snapshot, detected};
use model::studio::{OVERLAY_SCALE, Quality, SpeechEffect, SpeechStyle};
use std::{
	thread,
	time::{Duration, Instant},
};
use tokio::sync::watch;
use windows::{
	Win32::{
		Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
		Graphics::Gdi::*,
		UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
	},
	core::w,
};

#[path = "paint.rs"]
mod paint;
use paint::{STEP, Tile};
fn frame_time(quality: Quality) -> Duration {
	Duration::from_millis(match quality {
		Quality::Economy => 100,
		Quality::Balanced => 66,
		Quality::Ultra => 40,
	})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
	x: i32,
	y: i32,
	width: i32,
	height: i32,
	dpi: i32,
	rows: usize,
	extra: usize,
}
fn scaled(n: i32, dpi: i32) -> i32 {
	(n * dpi + 48) / 96
}

fn layout(
	rect: RECT,
	dpi: i32,
	scale: u16,
	corner: OverlayCorner,
	rows: usize,
	total: usize,
) -> Option<Layout> {
	let dpi = dpi.clamp(96, 240);
	// Keep the margin stable when zooming. Text, silhouettes and strokes all
	// share the same effective DPI so GDI rasterizes the font at native size.
	let inset = scaled(8, dpi);
	let (w, h) = (
		rect.right
			.saturating_sub(rect.left)
			.saturating_sub(2 * inset),
		rect.bottom
			.saturating_sub(rect.top)
			.saturating_sub(2 * inset),
	);
	// In a small client, cap the requested zoom at the largest size that
	// can still show one person. Hide only below the 75% readability limit.
	let scale = scale.clamp(*OVERLAY_SCALE.start(), *OVERLAY_SCALE.end());
	let requested = (dpi * i32::from(scale) + 50) / 100;
	let limit = w.saturating_mul(96) / 98;
	let fitted = requested.min(limit).min(h.saturating_mul(96) / STEP);
	if fitted < (dpi * i32::from(*OVERLAY_SCALE.start()) + 50) / 100 {
		return None;
	}
	let dpi = fitted;
	let px = |n| scaled(n, dpi);
	let step = px(STEP);
	let available = (h / step).max(0) as usize;
	if rows == 0 || w < px(98) || available == 0 {
		return None;
	}
	let width = w.min(px(170));
	let count = rows
		.min(available)
		.min(client_core::voice_overlay::MAX_ROWS);
	let extra = total.saturating_sub(count);
	let height = count as i32 * step;
	let x = match corner {
		OverlayCorner::TopLeft | OverlayCorner::BottomLeft => rect.left + inset,
		_ => rect.right - inset - width,
	};
	let y = match corner {
		OverlayCorner::TopLeft | OverlayCorner::TopRight => rect.top + inset,
		_ => rect.bottom - inset - height,
	};
	Some(Layout {
		x,
		y,
		width,
		height,
		dpi,
		rows: count,
		extra,
	})
}

fn visible_bounds(client: RECT, monitor: RECT) -> Option<RECT> {
	let clipped = RECT {
		left: client.left.max(monitor.left),
		top: client.top.max(monitor.top),
		right: client.right.min(monitor.right),
		bottom: client.bottom.min(monitor.bottom),
	};
	(clipped.left < clipped.right && clipped.top < clipped.bottom).then_some(clipped)
}

// Honour the selected corner even for a game spanning multiple displays.
// If the corner is offscreen, use the largest visible portion of the client.
fn on_monitor(rect: RECT, corner: OverlayCorner) -> Option<RECT> {
	let point = POINT {
		x: match corner {
			OverlayCorner::TopLeft | OverlayCorner::BottomLeft => rect.left,
			_ => rect.right.saturating_sub(1),
		},
		y: match corner {
			OverlayCorner::TopLeft | OverlayCorner::TopRight => rect.top,
			_ => rect.bottom.saturating_sub(1),
		},
	};
	// SAFETY: the monitor handles are borrowed, and cbSize matches the
	// allocated MONITORINFO. The display can disappear between these calls.
	unsafe {
		let mut monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONULL);
		if monitor.0.is_null() {
			monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONULL);
		}
		if monitor.0.is_null() {
			return None;
		}
		let mut info = MONITORINFO {
			cbSize: size_of::<MONITORINFO>() as u32,
			..Default::default()
		};
		if !GetMonitorInfoW(monitor, &mut info).as_bool() {
			return None;
		}
		visible_bounds(rect, info.rcMonitor)
	}
}

struct Foreground {
	hwnd: HWND,
	pid: u32,
	path: Option<String>,
	checked: Instant,
	game: bool,
}
impl Foreground {
	fn current(last: &mut Option<Self>, snapshot: &Snapshot, changed: bool) -> Option<Layout> {
		// SAFETY: these calls only copy window metadata into stack-owned values.
		unsafe {
			let hwnd = GetForegroundWindow();
			let mut pid = 0;
			if hwnd.0.is_null()
				|| GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0
				|| pid == 0
				|| pid == std::process::id()
				|| !IsWindowVisible(hwnd).as_bool()
				|| IsIconic(hwnd).as_bool()
			{
				*last = None;
				return None;
			}
			let refresh = last.as_ref().is_none_or(|prev| {
				prev.hwnd != hwnd || prev.pid != pid || prev.checked.elapsed().as_secs() >= 5
			});
			if refresh {
				*last = Some(Self {
					hwnd,
					pid,
					path: crate::processes::image_path(pid),
					checked: Instant::now(),
					game: false,
				});
			}
			let fg = last.as_mut()?;
			if refresh || changed {
				fg.game = fg
					.path
					.as_ref()
					.is_some_and(|path| detected(path, &snapshot.games, snapshot.running.as_ref()));
			}
			if !fg.game {
				return None;
			}
			let mut client = RECT::default();
			let mut origin = POINT::default();
			GetClientRect(hwnd, &mut client).ok()?;
			if !ClientToScreen(hwnd, &mut origin).as_bool() {
				return None;
			}
			let rect = RECT {
				left: origin.x,
				top: origin.y,
				right: origin.x.saturating_add(client.right),
				bottom: origin.y.saturating_add(client.bottom),
			};
			let place = |visible| {
				layout(
					visible,
					GetDpiForWindow(hwnd) as i32,
					snapshot.scale,
					snapshot.corner,
					snapshot.roster.rows.len(),
					snapshot.roster.total,
				)
			};
			let visible = on_monitor(rect, snapshot.corner)?;
			if let Some(p) = place(visible) {
				return Some(p);
			}
			// A few pixels may have slipped over a monitor boundary.
			// Retry on the main display area instead of hiding the overlay.
			let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONULL);
			let mut info = MONITORINFO {
				cbSize: size_of::<MONITORINFO>() as u32,
				..Default::default()
			};
			if monitor.0.is_null() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
				return None;
			}
			place(visible_bounds(rect, info.rcMonitor)?)
		}
	}
}

fn moving(row: &client_core::voice_overlay::Row) -> bool {
	row.speaking && !row.muted && !row.deafened && row.effect != SpeechEffect::Off
}

pub(super) fn run(mut receive: watch::Receiver<Snapshot>) {
	let mut target = None;
	let mut popup = None;
	let mut last = None;
	let mut snapshot = Snapshot::default();
	let start = Instant::now();
	let mut deadline = start;
	let mut phase = 0.0;
	loop {
		let Ok(changed) = receive.has_changed() else {
			break;
		};
		if changed {
			snapshot = receive.borrow_and_update().clone();
		}
		if snapshot.roster.rows.is_empty() {
			popup = None;
			target = None;
			last = None;
			thread::park();
			continue;
		}
		// SAFETY: this worker creates only the system STATIC window below.
		// Dispatch a bounded batch on its owning thread before the next poll.
		unsafe {
			let mut msg = MSG::default();
			for _ in 0..32 {
				if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
					break;
				}
				if msg.message == WM_QUIT {
					return;
				}
				DispatchMessageW(&msg);
			}
		}
		let old_hwnd = target.as_ref().map(|fg: &Foreground| fg.hwnd);
		let next = Foreground::current(&mut target, &snapshot, changed);
		let foreground_changed = old_hwnd != target.as_ref().map(|fg| fg.hwnd);
		let mut animate = false;
		if let Some(place) = next {
			if popup.is_none() {
				popup = Popup::create();
			}
			animate = snapshot.roster.rows.iter().take(place.rows).any(moving);
			let now = Instant::now();
			let tick = animate && now >= deadline;
			if tick {
				phase = start.elapsed().as_secs_f32();
				let interval = frame_time(snapshot.quality);
				let pixels_only = snapshot
					.roster
					.rows
					.iter()
					.take(place.rows)
					.filter(|row| moving(row))
					.all(|row| row.style == SpeechStyle::Pixel);
				deadline = now
					+ if pixels_only {
						interval.max(Duration::from_millis(80))
					} else {
						interval
					};
			}
			let dirty = changed
				|| foreground_changed
				|| last.is_none_or(|prev: Layout| {
					(prev.width, prev.height, prev.dpi, prev.extra)
						!= (place.width, place.height, place.dpi, place.extra)
				});
			if let Some(window) = popup.as_mut()
				&& (dirty || next != last || tick)
				&& !window.display(place, &snapshot, dirty, tick, phase)
			{
				popup = None;
			}
		} else {
			popup = None;
		}
		last = if popup.is_some() { next } else { None };
		// No render timer when hidden, static or when all animated rows are clipped.
		let delay = if animate && last.is_some() {
			deadline.saturating_duration_since(Instant::now())
		} else {
			POLL
		};
		thread::park_timeout(delay);
	}
}

struct Popup {
	hwnd: HWND,
	canvas: Option<Canvas>,
}
impl Popup {
	fn create() -> Option<Self> {
		// SAFETY: system class, static UTF-16 literals, no callback or user data.
		// A transparent layered window passes mouse input to the game below it.
		unsafe {
			CreateWindowExW(
				WS_EX_LAYERED
					| WS_EX_TRANSPARENT
					| WS_EX_TOPMOST
					| WS_EX_NOACTIVATE
					| WS_EX_TOOLWINDOW,
				w!("STATIC"),
				w!("Nepocord Voice"),
				WS_POPUP,
				0,
				0,
				0,
				0,
				None,
				None,
				None,
				None,
			)
			.ok()
			.map(|hwnd| Self { hwnd, canvas: None })
		}
	}
	fn display(
		&mut self,
		place: Layout,
		snapshot: &Snapshot,
		dirty: bool,
		tick: bool,
		phase: f32,
	) -> bool {
		if self
			.canvas
			.as_ref()
			.is_none_or(|canvas| !canvas.fits(place))
		{
			self.canvas = Canvas::new(place);
		}
		let Some(image) = self.canvas.as_mut() else {
			return false;
		};
		if dirty && !image.draw(place, snapshot) {
			return false;
		}
		if dirty || tick {
			image.animate(place, snapshot, phase);
		}
		let blend = BLENDFUNCTION {
			BlendOp: AC_SRC_OVER as u8,
			BlendFlags: 0,
			SourceConstantAlpha: ((snapshot.opacity.clamp(40, 100) as u16 * 255 + 50) / 100) as u8,
			AlphaFormat: AC_SRC_ALPHA as u8,
		};
		let dest = POINT {
			x: match snapshot.corner {
				OverlayCorner::TopRight | OverlayCorner::BottomRight => {
					place.x + place.width - image.used
				}
				_ => place.x,
			},
			y: place.y,
		};
		let size = SIZE {
			cx: image.used,
			cy: place.height,
		};
		// SAFETY: handles belong to this thread. UpdateLayeredWindow copies the
		// entire bitmap before returning. The game never receives an activation.
		unsafe {
			UpdateLayeredWindow(
				self.hwnd,
				None,
				Some(&dest),
				Some(&size),
				Some(image.dc),
				Some(&POINT::default()),
				COLORREF(0),
				Some(&blend),
				ULW_ALPHA,
			)
			.is_ok()
				&& (!dirty
					|| SetWindowPos(
						self.hwnd,
						Some(HWND_TOPMOST),
						0,
						0,
						0,
						0,
						SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
					)
					.is_ok())
		}
	}
}
impl Drop for Popup {
	fn drop(&mut self) {
		// SAFETY: only this worker owns the popup.
		unsafe {
			let _ = DestroyWindow(self.hwnd);
		}
	}
}

struct Canvas {
	dc: HDC,
	bitmap: HBITMAP,
	font: HFONT,
	bits: *mut u32,
	len: usize,
	size: (i32, i32, i32),
	used: i32,
	// A single scratch row of grayscale glyph coverage, plus original
	// avatar pixels. No image decoding, font allocation or GDI text per tick.
	mask: Vec<u8>,
	originals: Vec<u32>,
}
impl Canvas {
	fn fits(&self, place: Layout) -> bool {
		self.size == (place.width, place.height, place.dpi)
	}
	fn new(place: Layout) -> Option<Self> {
		let mut info = BITMAPINFO::default();
		info.bmiHeader = BITMAPINFOHEADER {
			biSize: size_of::<BITMAPINFOHEADER>() as u32,
			biWidth: place.width,
			biHeight: -place.height,
			biPlanes: 1,
			biBitCount: 32,
			biCompression: BI_RGB.0,
			..Default::default()
		};
		// SAFETY: layout caps the dimensions at 850 by 1200 (200% at 240 DPI). A top-down 32bpp
		// DIB has exactly width*height aligned pixels. No external file mapping.
		unsafe {
			let mut bits = std::ptr::null_mut();
			let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
			let dc = CreateCompatibleDC(None);
			let font = CreateFontW(
				-scaled(12, place.dpi),
				0,
				0,
				0,
				FW_SEMIBOLD.0 as i32,
				0,
				0,
				0,
				DEFAULT_CHARSET,
				OUT_DEFAULT_PRECIS,
				CLIP_DEFAULT_PRECIS,
				ANTIALIASED_QUALITY,
				0,
				w!("Segoe UI"),
			);
			let canvas = Self {
				dc,
				bitmap,
				font,
				bits: bits.cast(),
				len: (place.width * place.height) as usize,
				size: (place.width, place.height, place.dpi),
				used: place.width,
				mask: vec![0; (place.width * scaled(STEP, place.dpi)) as usize],
				originals: vec![],
			};
			if dc.0.is_null() || bits.is_null() || SelectObject(dc, bitmap.into()).0.is_null() {
				return None;
			}
			if !font.0.is_null() {
				SelectObject(dc, font.into());
			}
			SetBkMode(dc, TRANSPARENT);
			SetTextColor(dc, COLORREF(0xffffff));
			Some(canvas)
		}
	}

	fn label(&self, mut rect: RECT, label: &str, centered: bool) -> i32 {
		let mut text = label.encode_utf16().collect::<Vec<_>>();
		let mut measure = RECT::default();
		let flags = DT_SINGLELINE | DT_NOPREFIX;
		let align = if centered { DT_CENTER } else { DT_LEFT };
		// SAFETY: the UTF-16 slice is live for the two synchronous calls.
		unsafe {
			DrawTextW(self.dc, &mut text, &mut measure, flags | DT_CALCRECT);
			DrawTextW(
				self.dc,
				&mut text,
				&mut rect,
				flags | DT_VCENTER | align | DT_END_ELLIPSIS,
			);
		}
		measure.right.clamp(0, (rect.right - rect.left).max(0))
	}

	fn draw(&mut self, place: Layout, snapshot: &Snapshot) -> bool {
		let px = |n| scaled(n, place.dpi);
		let step = px(STEP);
		let left = step + px(2);
		let mut used = step;
		// SAFETY: previous DIB reads have completed synchronously on this
		// thread. The entire owned, top-down pixel buffer is initialized.
		unsafe {
			std::ptr::write_bytes(self.bits, 0, self.len);
		}
		for (i, row) in snapshot.roster.rows.iter().take(place.rows).enumerate() {
			let y = i as i32 * step;
			let text_box = |left, right| RECT {
				left,
				top: y,
				right,
				bottom: y + step,
			};
			if paint::photo(row.avatar.as_deref()).is_none() {
				let initial = row
					.name
					.chars()
					.next()
					.unwrap_or('?')
					.to_uppercase()
					.take(1)
					.collect::<String>();
				self.label(text_box(0, step), &initial, true);
			}
			let extra = if i + 1 == place.rows { place.extra } else { 0 };
			let end = place.width - px(if extra > 0 { 46 } else { 3 });
			let mut right = left + self.label(text_box(left, end), &row.name, false);
			if extra > 0 {
				right += px(5);
				right += self.label(
					text_box(right, place.width - px(2)),
					&format!("+{extra}"),
					false,
				);
			}
			used = used.max(right + px(2));
		}
		self.used = used.min(place.width);
		// SAFETY: GDI finishes all glyph writes before CPU pixel access.
		if !unsafe { GdiFlush() }.as_bool() {
			return false;
		}
		let stride = place.width as usize;
		let side = step as usize;
		// Cache a pristine tile only for the rows that will need redraws.
		let animated = snapshot
			.roster
			.rows
			.iter()
			.take(place.rows)
			.filter(|row| moving(row))
			.count();
		self.originals.resize(animated * side * side, 0);
		let mut clean = self.originals.chunks_exact_mut(side * side);
		// SAFETY: a DIB row has width 32-bit pixels; there are exactly
		// place.rows * side rows. No GDI calls occur while borrowed.
		let bits = unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) };
		for (i, row) in snapshot.roster.rows.iter().take(place.rows).enumerate() {
			let start = i * side * stride;
			let pixels = &mut bits[start..start + side * stride];
			for (alpha, pixel) in self.mask.iter_mut().zip(pixels.iter()) {
				*alpha = (*pixel & 255) as u8;
			}
			paint::letters(
				pixels,
				stride,
				side,
				&self.mask,
				row.speaking,
				row.muted || row.deafened,
			);
			Tile::new(pixels, stride, side).portrait(row, &self.mask);
			if moving(row)
				&& let Some(original) = clean.next()
			{
				for (dst, line) in original
					.chunks_exact_mut(side)
					.zip(pixels.chunks_exact(stride))
				{
					dst.copy_from_slice(&line[..side]);
				}
			}
		}
		true
	}

	fn animate(&mut self, place: Layout, snapshot: &Snapshot, time: f32) {
		let stride = place.width as usize;
		let side = scaled(STEP, place.dpi) as usize;
		// SAFETY: same buffer and exclusive owner as draw(). Only the
		// leading square of a speaking row is restored and repainted.
		let bits = unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) };
		let active = snapshot
			.roster
			.rows
			.iter()
			.take(place.rows)
			.enumerate()
			.filter(|(_, row)| moving(row));
		for ((i, row), original) in active.zip(self.originals.chunks_exact(side * side)) {
			let start = i * side * stride;
			let pixels = &mut bits[start..start + side * stride];
			for (line, src) in pixels
				.chunks_exact_mut(stride)
				.zip(original.chunks_exact(side))
			{
				line[..side].copy_from_slice(src);
			}
			Tile::new(pixels, stride, side).animate(
				row.effect,
				row.style,
				time + i as f32 * 0.33,
				snapshot.quality,
			);
		}
	}
}
impl Drop for Canvas {
	fn drop(&mut self) {
		// SAFETY: deleting the private DC deselects all objects; only release
		// the owned bitmap and font, never the shared stock pen or brush.
		unsafe {
			if !self.dc.0.is_null() {
				let _ = DeleteDC(self.dc);
			}
			let _ = DeleteObject(self.bitmap.into());
			if !self.font.0.is_null() {
				let _ = DeleteObject(self.font.into());
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn layout_follows_the_game_even_on_negative_coordinates() {
		let r = RECT {
			left: -1920,
			top: -240,
			right: 0,
			bottom: 840,
		};
		for (corner, x, y) in [
			(OverlayCorner::TopLeft, -1912, -232),
			(OverlayCorner::TopRight, -178, -232),
			(OverlayCorner::BottomLeft, -1912, 772),
			(OverlayCorner::BottomRight, -178, 772),
		] {
			let p = layout(r, 96, 100, corner, 2, 2).unwrap();
			assert_eq!((p.x, p.y), (x, y));
		}
		assert!(layout(r, 96, 100, OverlayCorner::TopLeft, 0, 0).is_none());
		let mut tiny = r;
		tiny.bottom = -100;
		let p = layout(tiny, 144, 100, OverlayCorner::TopRight, 8, 13).unwrap();
		assert_eq!((p.rows, p.extra), (2, 11));
		tiny.right = tiny.left + 100;
		assert!(layout(tiny, 144, 100, OverlayCorner::TopRight, 8, 13).is_none());
	}

	#[test]
	fn clipped_game_never_places_an_avatar_off_its_monitor() {
		let left = RECT {
			left: -1600,
			top: -900,
			right: 0,
			bottom: 0,
		};
		let game = RECT {
			left: -1832,
			top: -630,
			right: 680,
			bottom: 210,
		};
		let visible = visible_bounds(game, left).unwrap();
		for corner in [
			OverlayCorner::TopLeft,
			OverlayCorner::TopRight,
			OverlayCorner::BottomLeft,
			OverlayCorner::BottomRight,
		] {
			let p = layout(visible, 240, 100, corner, 20, 20).unwrap();
			assert_eq!((p.rows, p.extra), (7, 13));
			assert!(p.x >= -1600 && p.x + p.width <= 0);
			assert!(p.y >= -630 && p.y + p.height <= 0);
		}
		assert!(
			visible_bounds(
				game,
				RECT {
					left: 680,
					top: 0,
					right: 1280,
					bottom: 720
				}
			)
			.is_none()
		);
	}

	fn speaker() -> client_core::voice_overlay::Row {
		client_core::voice_overlay::Row {
			user: model::Id(7),
			name: "Test".to_owned(),
			avatar: Some(std::sync::Arc::from([60, 110, 210, 255].repeat(40 * 40))),
			effect: SpeechEffect::Fire,
			style: SpeechStyle::Hd,
			speaking: true,
			muted: false,
			deafened: false,
		}
	}

	#[test]
	fn disabled_silent_and_muted_rows_do_not_animate() {
		let mut row = speaker();
		assert!(moving(&row));
		row.speaking = false;
		assert!(!moving(&row));
		row.speaking = true;
		row.muted = true;
		assert!(!moving(&row));
		row.muted = false;
		row.deafened = true;
		assert!(!moving(&row));
		row.deafened = false;
		row.effect = SpeechEffect::Off;
		assert!(!moving(&row));
	}

	#[test]
	fn portraits_are_round_and_glyphs_have_no_background() {
		let mut row = speaker();
		for side in [23usize, 30, 38, 45, 75, 150] {
			let width = side * 4;
			let mut pixels = vec![0; side * width];
			let mut coverage = vec![0; pixels.len()];
			let middle = side / 2 * width;
			coverage[middle + side * 2] = 255;
			paint::letters(&mut pixels, width, side, &coverage, true, false);
			Tile::new(&mut pixels, width, side).portrait(&row, &coverage);
			assert_eq!(pixels[middle + side / 2], 0xff3c6ed2);
			assert_eq!(pixels[0], 0);
			assert_eq!(pixels[middle + side * 2], 0xffffffff);
			assert_ne!(pixels[middle + side * 2 - 1], 0);
			assert_eq!(pixels[middle + side * 3], 0);
			assert_eq!(pixels[width - 1], 0);
		}
		row.avatar = Some(std::sync::Arc::from([0u8; 4]));
		assert!(paint::photo(row.avatar.as_deref()).is_none());
	}

	#[test]
	fn animations_stay_in_avatar_tile_and_use_premultiplied_alpha() {
		for style in [
			SpeechStyle::Pixel,
			SpeechStyle::Hd,
			SpeechStyle::Minimal,
			SpeechStyle::Neon,
		] {
			for effect in [
				SpeechEffect::Fire,
				SpeechEffect::Electric,
				SpeechEffect::Orbit,
				SpeechEffect::Hearts,
				SpeechEffect::Sakura,
				SpeechEffect::Crystal,
				SpeechEffect::Equalizer,
			] {
				for side in [23usize, 30, 38, 45, 75, 150] {
					let width = side + 18;
					let render = |time| {
						let mut pixels = vec![0; side * width];
						Tile::new(&mut pixels, width, side).animate(
							effect,
							style,
							time,
							Quality::Ultra,
						);
						for row in pixels.chunks_exact(width) {
							assert!(row[side..].iter().all(|&p| p == 0));
						}
						for &p in &pixels {
							for shift in [0u32, 8, 16] {
								assert!(((p >> shift) & 255) <= (p >> 24));
							}
						}
						assert_eq!(pixels[side / 2 * width + side / 2], 0);
						pixels
					};
					assert_ne!(render(0.0), render(0.3));
				}
			}
		}
	}

	#[test]
	fn zoom_scales_logical_size_and_respects_game_bounds() {
		let client = RECT {
			left: -1920,
			top: 100,
			right: 0,
			bottom: 1980,
		};
		let corner = OverlayCorner::BottomRight;
		for (dpi, scale, step) in [
			(96, 0, 23),
			(96, 75, 23),
			(96, 100, 30),
			(96, 125, 38),
			(96, 200, 60),
			(144, 125, 56),
			(240, 200, 150),
			(u16::MAX as i32, u16::MAX, 150),
		] {
			let p = layout(client, dpi, scale, corner, 8, 12).unwrap();
			assert_eq!((p.rows, p.extra, p.height), (8, 4, step * 8));
			assert_eq!(p.x + p.width, client.right - scaled(8, dpi.clamp(96, 240)));
			assert_eq!(
				p.y + p.height,
				client.bottom - scaled(8, dpi.clamp(96, 240))
			);
		}
		let tiny = RECT {
			left: 0,
			top: 0,
			right: 131,
			bottom: 55,
		};
		let p = layout(tiny, 96, 200, corner, 8, 8).unwrap();
		assert_eq!((p.rows, p.extra), (1, 7));
		assert!(p.x >= 8 && p.y >= 8);
		assert!(p.height < 60 && p.height >= 23);
	}
	#[test]
	fn style_changes_only_the_decoration() {
		let mut row = speaker();
		let side = 60;
		let mut render = |style| {
			row.style = style;
			let mut pixels = vec![0; side * side];
			let mut tile = Tile::new(&mut pixels, side, side);
			tile.portrait(&row, &[]);
			tile.animate(row.effect, style, 0.42, Quality::Economy);
			assert_eq!(pixels[side / 2 * side + side / 2], 0xff3c6ed2);
			pixels
		};
		let hd = render(SpeechStyle::Hd);
		let pixel = render(SpeechStyle::Pixel);
		let minimal = render(SpeechStyle::Minimal);
		assert_ne!(hd, pixel);
		assert_ne!(minimal, pixel);
		assert_ne!(hd, minimal);
		assert!(frame_time(Quality::Economy) > frame_time(Quality::Balanced));
		assert!(frame_time(Quality::Balanced) > frame_time(Quality::Ultra));
	}
}
