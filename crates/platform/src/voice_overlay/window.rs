//! The worker owns its popup, bitmap and DC. Only the foreground client's
//! position and image path are queried; nothing is installed into the game.
#![allow(unsafe_code)]
use super::{OverlayCorner, POLL, Snapshot, detected};
use std::{thread, time::Instant};
use tokio::sync::watch;
use windows::{
	Win32::{
		Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
		Graphics::Gdi::*,
		UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
	},
	core::w,
};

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
	corner: OverlayCorner,
	rows: usize,
	total: usize,
) -> Option<Layout> {
	let dpi = dpi.clamp(96, 240);
	let px = |n| scaled(n, dpi);
	let inset = px(14);
	let (w, h) = (
		rect.right - rect.left - 2 * inset,
		rect.bottom - rect.top - 2 * inset,
	);
	let step = px(38);
	let available = (h / step).max(0) as usize;
	if rows == 0 || w < px(142) || available == 0 {
		return None;
	}
	let width = w.min(px(224));
	let count = rows.min(available);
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
				right: origin.x + client.right,
				bottom: origin.y + client.bottom,
			};
			layout(
				rect,
				GetDpiForWindow(hwnd) as i32,
				snapshot.corner,
				snapshot.roster.rows.len(),
				snapshot.roster.total,
			)
		}
	}
}

pub(super) fn run(mut receive: watch::Receiver<Snapshot>) {
	let mut target = None;
	let mut popup = None;
	let mut last = None;
	let mut snapshot = Snapshot::default();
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
		let next = Foreground::current(&mut target, &snapshot, changed);
		if let Some(place) = next {
			if popup.is_none() {
				popup = Popup::create();
			}
			if let Some(window) = &popup
				&& (changed || next != last)
				&& !window.display(place, &snapshot)
			{
				popup = None;
			}
		} else {
			popup = None;
		}
		last = if popup.is_some() { next } else { None };
		thread::park_timeout(POLL);
	}
}

struct Popup(HWND);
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
			.map(Self)
		}
	}
	fn display(&self, place: Layout, snapshot: &Snapshot) -> bool {
		let Some(mut image) = Canvas::new(place) else {
			return false;
		};
		image.draw(place, snapshot);
		let blend = BLENDFUNCTION {
			BlendOp: AC_SRC_OVER as u8,
			BlendFlags: 0,
			SourceConstantAlpha: ((snapshot.opacity.clamp(40, 100) as u16 * 255 + 50) / 100) as u8,
			AlphaFormat: AC_SRC_ALPHA as u8,
		};
		let dest = POINT {
			x: place.x,
			y: place.y,
		};
		let size = SIZE {
			cx: place.width,
			cy: place.height,
		};
		// SAFETY: handles belong to this thread. UpdateLayeredWindow copies the
		// entire bitmap before returning. The game never receives an activation.
		unsafe {
			UpdateLayeredWindow(
				self.0,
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
				&& SetWindowPos(
					self.0,
					Some(HWND_TOPMOST),
					0,
					0,
					0,
					0,
					SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
				)
				.is_ok()
		}
	}
}
impl Drop for Popup {
	fn drop(&mut self) {
		// SAFETY: only this worker owns the popup.
		unsafe {
			let _ = DestroyWindow(self.0);
		}
	}
}

fn rgb(color: u32) -> COLORREF {
	COLORREF(color.swap_bytes() >> 8)
}

struct Canvas {
	dc: HDC,
	bitmap: HBITMAP,
	font: HFONT,
	bits: *mut u32,
	len: usize,
}
impl Canvas {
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
		// SAFETY: layout caps the dimensions at 560 by 760. A top-down 32bpp
		// DIB has exactly width*height aligned pixels. No external file mapping.
		unsafe {
			let mut bits = std::ptr::null_mut();
			let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
			let dc = CreateCompatibleDC(None);
			let font = CreateFontW(
				-scaled(15, place.dpi),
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
			};
			if dc.0.is_null() || bits.is_null() || SelectObject(dc, bitmap.into()).0.is_null() {
				return None;
			}
			std::ptr::write_bytes(canvas.bits, 0, canvas.len);
			SelectObject(dc, GetStockObject(NULL_PEN));
			SelectObject(dc, GetStockObject(DC_BRUSH));
			if !font.0.is_null() {
				SelectObject(dc, font.into());
			}
			SetBkMode(dc, TRANSPARENT);
			Some(canvas)
		}
	}

	fn label(&self, mut rect: RECT, label: &str, color: u32, centered: bool) {
		let mut text = label.encode_utf16().collect::<Vec<_>>();
		let align = if centered { DT_CENTER } else { DT_LEFT };
		// SAFETY: DrawTextW receives a valid mutable slice, no DT_MODIFYSTRING.
		unsafe {
			SetTextColor(self.dc, rgb(color));
			DrawTextW(
				self.dc,
				&mut text,
				&mut rect,
				DT_VCENTER | align | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
			);
		}
	}

	fn draw(&mut self, place: Layout, snapshot: &Snapshot) {
		let px = |n| scaled(n, place.dpi);
		let w = place.width;
		let shape = |x, y, right, bottom, r, c| {
			// SAFETY: stock DC brush is selected for the lifetime of this DC.
			unsafe {
				SetDCBrushColor(self.dc, rgb(c));
				let _ = RoundRect(self.dc, x, y, right, bottom, r, r);
			}
		};
		let green = 0x55efad;
		for (i, row) in snapshot.roster.rows.iter().take(place.rows).enumerate() {
			let y = i as i32 * px(38);
			let mid = y + px(17);
			let text_box = |left, right| RECT {
				left,
				top: y,
				right,
				bottom: y + px(34),
			};
			let active = row.speaking;
			let accents = [0xfd68c6, 0x93a6ff, 0x80d5ff, 0xffc07d, 0xc7a0ff];
			let accent = if active {
				green
			} else {
				accents[(row.user.0 as usize) % accents.len()]
			};
			shape(
				0,
				y,
				w,
				y + px(34),
				px(17),
				if active { green } else { 0x383950 },
			);
			let pad = px(if active { 2 } else { 1 });
			shape(
				pad,
				y + pad,
				w - pad,
				y + px(34) - pad,
				px(15),
				if active { 0x113733 } else { 0x111329 },
			);
			shape(px(6), y + px(5), px(30), y + px(29), px(24), accent);
			let initial = row
				.name
				.chars()
				.next()
				.unwrap_or('?')
				.to_uppercase()
				.take(1)
				.collect::<String>();
			self.label(text_box(px(6), px(30)), &initial, 0x111329, true);
			let extra = if i + 1 == place.rows { place.extra } else { 0 };
			let text_end = w - px(if extra > 0 { 82 } else { 32 });
			self.label(
				text_box(px(37), text_end),
				&row.name,
				if active { 0xffffff } else { 0xeceefb },
				false,
			);
			if extra > 0 {
				self.label(
					text_box(text_end, w - px(28)),
					&format!("+{extra}"),
					0xc7cbea,
					true,
				);
			}
			let x = w - px(17);
			if active {
				for (dx, h) in [(-1, 4), (0, 8), (1, 5)] {
					shape(
						x + dx * px(5) - px(1),
						mid - px(h),
						x + dx * px(5) + px(2),
						mid + px(h),
						px(3),
						green,
					);
				}
			} else if row.muted || row.deafened {
				let red = 0xff829f;
				if row.deafened {
					shape(x - px(8), mid - px(8), x + px(9), mid + px(6), px(13), red);
					shape(
						x - px(6),
						mid - px(6),
						x + px(7),
						mid + px(7),
						px(11),
						0x111329,
					);
					for at in [x - px(8), x + px(5)] {
						shape(at, mid, at + px(4), mid + px(7), px(3), red);
					}
				} else {
					shape(x - px(3), mid - px(8), x + px(4), mid + px(3), px(6), red);
					shape(x - px(6), mid, x + px(7), mid + px(6), px(6), red);
					shape(x - px(4), mid, x + px(5), mid + px(4), px(4), 0x111329);
					shape(x - px(1), mid + px(5), x + px(2), mid + px(9), px(2), red);
				}
				// SAFETY: the temporary pen is deselected before deletion.
				unsafe {
					let pen = CreatePen(PS_SOLID, px(2), rgb(red));
					if !pen.0.is_null() {
						let old = SelectObject(self.dc, pen.into());
						let _ = Polyline(
							self.dc,
							&[
								POINT {
									x: x - px(8),
									y: mid + px(8),
								},
								POINT {
									x: x + px(8),
									y: mid - px(8),
								},
							],
						);
						SelectObject(self.dc, old);
						let _ = DeleteObject(pen.into());
					}
				}
			} else {
				shape(
					x - px(3),
					mid - px(3),
					x + px(4),
					mid + px(4),
					px(7),
					0x9399b5,
				);
			}
		}
		// SAFETY: GDI finishes writing before direct access. Black is reserved
		// for the untouched gaps. All other pixels become opaque premultiplied BGRA.
		unsafe {
			if GdiFlush().as_bool() {
				for pixel in std::slice::from_raw_parts_mut(self.bits, self.len) {
					if *pixel & 0xffffff != 0 {
						*pixel |= 0xff000000;
					}
				}
			}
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
			(OverlayCorner::TopLeft, -1906, -226),
			(OverlayCorner::TopRight, -238, -226),
			(OverlayCorner::BottomLeft, -1906, 750),
			(OverlayCorner::BottomRight, -238, 750),
		] {
			let p = layout(r, 96, corner, 2, 2).unwrap();
			assert_eq!((p.x, p.y), (x, y));
		}
		assert!(layout(r, 96, OverlayCorner::TopLeft, 0, 0).is_none());
		let mut tiny = r;
		tiny.bottom = -100;
		let p = layout(tiny, 144, OverlayCorner::TopRight, 8, 13).unwrap();
		assert_eq!((p.rows, p.extra), (1, 12));
		tiny.right = tiny.left + 100;
		assert!(layout(tiny, 144, OverlayCorner::TopRight, 8, 13).is_none());
	}
}
