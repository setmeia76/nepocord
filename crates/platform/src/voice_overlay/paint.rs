//! Tiny, premultiplied BGRA sprites for the layered window. All geometry is
//! expressed in logical pixels relative to the centre of a single avatar.
use model::studio::{Quality, SpeechEffect, SpeechStyle};
use std::f32::consts::{PI, TAU};

pub(super) const STEP: i32 = 30;
const SIDE: usize = 40;
const PHOTO: f32 = 9.8;
const EDGE: u32 = 0x101224;

fn over(back: u32, color: u32, coverage: f32) -> u32 {
	let a = (coverage.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
	if a == 0 {
		return back;
	}
	if a == 255 {
		return 0xff000000 | color;
	}
	let blend = |shift: u32| {
		let fg = (color >> shift) & 255;
		let bg = (back >> shift) & 255;
		((fg * a + bg * (255 - a) + 127) / 255) << shift
	};
	let out_alpha = a + ((back >> 24) * (255 - a) + 127) / 255;
	(out_alpha << 24) | blend(16) | blend(8) | blend(0)
}

// GDI draws white glyphs onto a black mask. Retain their antialiasing and
// place a soft, narrow outline directly under the glyphs, never a nameplate.
pub(super) fn letters(
	pixels: &mut [u32],
	width: usize,
	side: usize,
	mask: &[u8],
	speaking: bool,
	muted: bool,
) {
	let ink = if speaking {
		0xffffff
	} else if muted {
		0xd6d9ea
	} else {
		0xf3f5ff
	};
	// Expand only covered glyph pixels. Most of each row stays empty;
	// a full neighbourhood scan here would be costly at high DPI.
	let radius = ((side + 15) / STEP as usize).max(1);
	pixels.fill(0);
	for (y, line) in mask.chunks_exact(width).enumerate() {
		for (x, &alpha) in line.iter().enumerate().skip(side) {
			if alpha == 0 {
				continue;
			}
			let left = x.saturating_sub(radius).max(side);
			let right = (x + radius).min(width - 1);
			for dy in y.saturating_sub(radius)..=(y + radius).min(side - 1) {
				for edge in &mut pixels[dy * width + left..=dy * width + right] {
					*edge = (*edge).max(u32::from(alpha));
				}
			}
		}
	}
	for (pixel, &alpha) in pixels.iter_mut().zip(mask) {
		if *pixel != 0 {
			let outline = over(0, 0x070919, 0.78 * *pixel as f32 / 255.0);
			*pixel = over(outline, ink, alpha as f32 / 255.0);
		}
	}
}

// Bilinear sampling in premultiplied space prevents transparent borders
// from leaking the hidden RGB channels of a PNG into a miniature portrait.
fn sample(photo: &[u8], x: f32, y: f32, backing: u32) -> u32 {
	let axis = |v: f32| {
		let u = ((v + PHOTO) * SIDE as f32 / (2.0 * PHOTO) - 0.5).clamp(0.0, (SIDE - 1) as f32);
		let i = u as usize;
		(i, (i + 1).min(SIDE - 1), u - i as f32)
	};
	let (x0, x1, fx) = axis(x);
	let (y0, y1, fy) = axis(y);
	let mut out = [0.0; 3];
	let mut alpha = 0.0;
	for (sx, sy, area) in [
		(x0, y0, (1.0 - fx) * (1.0 - fy)),
		(x1, y0, fx * (1.0 - fy)),
		(x0, y1, (1.0 - fx) * fy),
		(x1, y1, fx * fy),
	] {
		let offset = (sy * SIDE + sx) * 4;
		let weight = area * photo[offset + 3] as f32 / 255.0;
		alpha += weight;
		for (k, sum) in out.iter_mut().enumerate() {
			*sum += photo[offset + k] as f32 * weight;
		}
	}
	let channel = |i: usize, shift: u32| {
		let base = ((backing >> shift) & 255) as f32;
		((out[i] + base * (1.0 - alpha)).round().clamp(0.0, 255.0) as u32) << shift
	};
	channel(0, 16) | channel(1, 8) | channel(2, 0)
}

pub(super) fn photo(bytes: Option<&[u8]>) -> Option<&[u8]> {
	bytes.filter(|bytes| bytes.len() == SIDE * SIDE * 4)
}

fn ring_color(effect: SpeechEffect) -> u32 {
	match effect {
		SpeechEffect::Off => 0x6bf5b4,
		SpeechEffect::Fire => 0xff8137,
		SpeechEffect::Electric => 0x70bcff,
		SpeechEffect::Orbit => 0xab80ff,
		SpeechEffect::Hearts => 0xff6fa8,
	}
}

type Point = (f32, f32);
fn polar(angle: f32, radius: f32) -> Point {
	let (sin, cos) = angle.sin_cos();
	(radius * cos, radius * sin)
}

pub(super) struct Tile<'a> {
	pixels: &'a mut [u32],
	width: usize,
	side: usize,
	scale: f32,
}
impl<'a> Tile<'a> {
	pub(super) fn new(pixels: &'a mut [u32], width: usize, side: usize) -> Self {
		debug_assert!(width >= side && pixels.len() == width * side);
		Self {
			pixels,
			width,
			side,
			scale: side as f32 / STEP as f32,
		}
	}

	pub(super) fn portrait(&mut self, row: &client_core::voice_overlay::Row, mask: &[u8]) {
		let photo = photo(row.avatar.as_deref());
		let swatches = [0xa2a9fe, 0x8fdbef, 0xf6b4d0, 0x7cdbbd, 0xffbf86];
		let accent = swatches[(row.user.0 as usize) % swatches.len()];
		let ring = ring_color(row.effect);
		let pixel_ring = row.style == SpeechStyle::Pixel && row.effect != SpeechEffect::Off;
		let center = self.side as f32 * 0.5;
		for y in 0..self.side {
			for x in 0..self.side {
				let dx = x as f32 + 0.5 - center;
				let dy = y as f32 + 0.5 - center;
				let d = (dx * dx + dy * dy).sqrt();
				let at = y * self.width + x;
				let fill = |r: f32| (r * self.scale + 0.5 - d).clamp(0.0, 1.0);
				let mut pixel = over(0, EDGE, 0.82 * fill(if row.speaking { 12.0 } else { 10.8 }));
				if row.speaking {
					let rim = if pixel_ring {
						// Align the ring to the same grid as the effect. The
						// photograph itself always retains a smooth edge.
						let cell = |n: usize| ((2 * n + 1) * 21 / (2 * self.side)) as i32 - 10;
						let (u, v) = (cell(x), cell(y));
						if u * u + v * v <= 72 { 1.0 } else { 0.0 }
					} else {
						fill(11.35)
					};
					pixel = over(pixel, ring, rim);
				}
				let cover = fill(PHOTO);
				if cover > 0.0 {
					let color = match photo {
						Some(photo) => sample(photo, dx / self.scale, dy / self.scale, accent),
						None => over(0xff000000 | accent, EDGE, mask[at] as f32 / 255.0) & 0xffffff,
					};
					pixel = over(pixel, color, cover);
				}
				self.pixels[at] = pixel;
			}
		}
		if row.muted || row.deafened {
			self.audio_badge(row.deafened);
		}
	}

	// A round-ended segment, or a disc for coincident endpoints. Only
	// touch the clipped bounding box, including a half-pixel AA fringe.
	fn stroke(&mut self, (x, y): Point, (u, v): Point, size: f32, color: u32, alpha: f32) {
		let centre = self.side as f32 * 0.5 - 0.5;
		let xx = |d: f32| d * self.scale + centre;
		let (x, y, u, v) = (xx(x), xx(y), xx(u), xx(v));
		let r = 0.5 * size * self.scale + 0.5;
		let (dx, dy) = (u - x, v - y);
		let inv = 1.0 / (dx * dx + dy * dy).max(0.0001);
		let left = (x.min(u) - r) as usize;
		let right = ((x.max(u) + r) as usize + 1).min(self.side);
		let top = (y.min(v) - r) as usize;
		let bottom = ((y.max(v) + r) as usize + 1).min(self.side);
		for i in top..bottom {
			for j in left..right {
				let (px, py) = (j as f32 - x, i as f32 - y);
				let offset = ((px * dx + py * dy) * inv).clamp(0.0, 1.0);
				let ax = px - offset * dx;
				let ay = py - offset * dy;
				let coverage = (r - (ax * ax + ay * ay).sqrt()).clamp(0.0, 1.0);
				let at = i * self.width + j;
				self.pixels[at] = over(self.pixels[at], color, alpha * coverage);
			}
		}
	}

	fn dot(&mut self, p: Point, size: f32, color: u32, alpha: f32) {
		self.stroke(p, p, size, color, alpha);
	}

	fn audio_badge(&mut self, deafened: bool) {
		self.dot((8.0, 8.0), 12.0, EDGE, 0.97);
		self.dot((8.0, 8.0), 10.6, 0xc33858, 1.0);
		let white = 0xffffff;
		if deafened {
			let mut p = (5.0, 8.0);
			for i in 1..=6 {
				let q = polar(PI + i as f32 * PI / 6.0, 3.0);
				let q = (8.0 + q.0, 8.0 + q.1);
				self.stroke(p, q, 1.0, white, 1.0);
				p = q;
			}
			for x in [5.5, 10.5] {
				self.stroke((x, 8.0), (x, 9.7), 1.9, white, 1.0);
			}
		} else {
			self.stroke((8.0, 5.6), (8.0, 7.6), 2.8, white, 1.0);
			self.stroke((8.0, 9.8), (8.0, 11.4), 1.2, white, 1.0);
			for x in [5.2, 10.8] {
				self.stroke((x, 7.8), (x, 9.0), 1.0, white, 1.0);
				self.stroke((x, 9.0), (8.0, 10.0), 1.0, white, 1.0);
			}
		}
		self.stroke((5.0, 11.0), (11.0, 5.0), 2.2, 0xc33858, 1.0);
		self.stroke((5.0, 11.0), (11.0, 5.0), 1.0, white, 1.0);
	}

	// Overlay effects never resample the photograph or text. Rasterize pixel
	// sprites on a fixed 21×21 grid, rounding the cell edges at native DPI.
	// Even at the smallest zoom every cell is at least one physical pixel.
	fn cell(&mut self, x: i32, y: i32, color: u32) {
		if !(-10..=10).contains(&x) || !(-10..=10).contains(&y) {
			return;
		}
		let side = self.side;
		let edge = |n: i32| ((n + 10) as usize * side + 10) / 21;
		for sy in edge(y)..edge(y + 1) {
			let start = sy * self.width;
			self.pixels[start + edge(x)..start + edge(x + 1)].fill(0xff000000 | color);
		}
	}

	fn pixel_fx(&mut self, effect: SpeechEffect, time: f32) {
		// Match the call preview's six-row sprites. A 21-cell canvas fits
		// even a 75% zoom tile, leaving the eyes and mouth unobstructed.
		let (sprite, count, highlight) = match effect {
			SpeechEffect::Off => return,
			SpeechEffect::Fire => (
				[0b00100, 0b00110, 0b10110, 0b11111, 0b11111, 0b01110],
				5,
				0xffec76,
			),
			SpeechEffect::Electric => (
				[0b00111, 0b01110, 0b11111, 0b00110, 0b01100, 0b01000],
				3,
				0xdefdff,
			),
			SpeechEffect::Hearts => (
				[0b01010, 0b11111, 0b11111, 0b01110, 0b00100, 0],
				3,
				0xffddf1,
			),
			SpeechEffect::Orbit => (
				[0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
				3,
				0xffffff,
			),
		};
		let tint = ring_color(effect);
		let frame = (time * 9.) as i32;
		for n in 0..count {
			let angle = if effect == SpeechEffect::Fire {
				TAU * (0.57 + n as f32 * 0.09)
			} else {
				n as f32 * TAU / count as f32
					+ frame as f32
						* if effect == SpeechEffect::Electric {
							0.11
						} else {
							0.16
						}
			};
			let distance = if effect == SpeechEffect::Fire {
				7.0 + ((frame + n * 2) % 3) as f32
			} else {
				8.3
			};
			let (x, y) = polar(angle, distance);
			let x0 = x.round() as i32 - 2;
			let y0 = y.round() as i32 - 2;
			for (dy, mask) in sprite.into_iter().enumerate() {
				for dx in 0..5 {
					if mask & (16 >> dx) == 0 {
						continue;
					}
					let lit = match effect {
						SpeechEffect::Fire => dy >= 4 && (1..=3).contains(&dx),
						SpeechEffect::Electric => dx == 2 || dy == 2,
						SpeechEffect::Hearts => dx == 1 && dy == 1,
						_ => dx == 2 && dy == 2,
					};
					self.cell(x0 + dx, y0 + dy as i32, if lit { highlight } else { tint });
				}
			}
		}
	}

	fn minimal_fx(&mut self, effect: SpeechEffect, time: f32) {
		let color = ring_color(effect);
		for start in [time * 1.45, time * 1.45 + PI] {
			let mut prev = polar(start, 13.1);
			for n in 1..=9 {
				let p = polar(start + n as f32 * 0.105, 13.1);
				self.stroke(prev, p, 1.1, color, 0.9);
				prev = p;
			}
		}
	}

	pub(super) fn animate(
		&mut self,
		effect: SpeechEffect,
		style: SpeechStyle,
		time: f32,
		quality: Quality,
	) {
		if effect == SpeechEffect::Off {
			return;
		}
		match style {
			SpeechStyle::Pixel => self.pixel_fx(effect, time),
			SpeechStyle::Minimal => self.minimal_fx(effect, time),
			SpeechStyle::Hd => self.hd_fx(effect, time, quality),
		}
	}

	fn hd_fx(&mut self, effect: SpeechEffect, time: f32, quality: Quality) {
		let glow = quality != Quality::Economy;
		let sparks = quality == Quality::Ultra;

		match effect {
			SpeechEffect::Off => {}
			SpeechEffect::Fire => {
				// The tongue sways sideways at its tip; the hot, brighter core stays low.
				for k in 0..11 {
					let angle = PI + (k as f32 + 0.5) * PI / 11.0;
					let t = time * 7.0 + k as f32 * 2.32;
					let h = 1.8 + 1.2 * t.sin();
					let base = polar(angle, 10.9);
					let mid = polar(angle + 0.05 * t.cos(), 11.4 + h * 0.45);
					let tip = polar(angle - 0.07 * (t * 1.2).sin(), 11.5 + h);
					if glow {
						self.stroke(base, mid, 4.7, 0xff5119, 0.18);
						self.stroke(mid, tip, 2.9, 0xff8531, 0.22);
					}
					if sparks {
						let u = (time * 1.7 + k as f32 * 0.67).fract();
						self.dot(
							polar(angle + 0.14 * u, 12.1 + 2.6 * u),
							1. - u * 0.5,
							0xffe289,
							1. - u,
						);
					}
					self.stroke(base, mid, 3.0, 0xff4b20, 0.74);
					self.stroke(mid, tip, 1.4, 0xff7724, 0.92);
					self.stroke(base, mid, 1.25, 0xffeb87, 1.0);
				}
			}
			SpeechEffect::Electric => {
				for i in 0..3 {
					let start = time * 1.35 + TAU * i as f32 / 3.0;
					let mut last = polar(start, 11.2);
					for k in 1..=6 {
						let jitter = (time * 12.0 + (i * 5 + k) as f32 * 2.8).sin();
						let r = if k % 2 == 0 {
							11.35
						} else {
							13.7 + 0.7 * jitter
						};
						let point = polar(start + 0.25 * k as f32 + jitter * 0.075, r);
						if glow {
							self.stroke(last, point, 4., 0x4a69ff, 0.22);
						}
						self.stroke(last, point, 2.6, 0x387aff, 0.52);
						if sparks && k % 2 != 0 {
							self.dot(point, 1.85, 0xdafcff, (0.6 + 0.4 * jitter).clamp(0., 1.));
						}
						self.stroke(last, point, 1.0, 0xb2fcff, 1.0);
						last = point;
					}
				}
			}
			SpeechEffect::Orbit => {
				for (offset, tint) in [(0.0, 0x9cecff), (PI, 0xdb9eff)] {
					let angle = time * 2.8 + offset;
					for k in (1..=9).rev() {
						let alpha = 1.0 - k as f32 * 0.1;
						let pos = polar(angle - k as f32 * 0.11, 12.9);
						self.dot(pos, 1.0 + alpha, tint, alpha);
					}
					let point = polar(angle, 12.9);
					if glow {
						self.dot(point, 5.8, tint, 0.25);
					}
					if sparks {
						let point = polar(angle - 0.55, 12.9 + 1.3 * (time * 5.).cos());
						self.dot(point, 1.25, 0xffefdd, 0.91);
					}
					self.dot(point, 4.0, tint, 0.7);
					self.dot(point, 2.15, 0xffffff, 1.0);
				}
			}
			SpeechEffect::Hearts => {
				for i in 0..4 {
					let phase = (time * 0.62 + i as f32 * 0.25).fract();
					let angle = if i % 2 == 0 { -1.0 } else { 1.0 } * (phase - 0.5) * 1.35;
					let (x, y) = polar(angle, 12.45);
					let x = if i % 2 == 0 { x } else { -x };
					let alpha = (phase * PI).sin();
					if glow {
						self.dot((x, y), 5.5, 0xff498b, alpha * 0.24);
					}
					if sparks {
						self.dot((x, y + 2.7), 0.94, 0xffadc5, alpha);
					}
					for sign in [-1.0, 1.0] {
						self.stroke(
							(x + sign * 1.17, y - 0.9),
							(x, y + 0.8),
							2.2,
							0xff75ad,
							alpha,
						);
					}
					self.dot((x - 1.2, y - 1.2), 0.85, 0xffdeea, alpha);
				}
			}
		}
	}
}
