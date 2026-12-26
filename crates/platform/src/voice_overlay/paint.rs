//! Tiny, premultiplied BGRA sprites for the layered window. All geometry is
//! expressed in logical pixels relative to the centre of a single avatar.
use model::studio::SpeechEffect;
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
		let ring = match row.effect {
			SpeechEffect::Off => 0x6bf5b4,
			SpeechEffect::Fire => 0xffab46,
			SpeechEffect::Electric => 0x7eeaff,
			SpeechEffect::Orbit => 0xc5acff,
			SpeechEffect::Hearts => 0xff8ebc,
		};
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
					pixel = over(pixel, ring, fill(11.35));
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

	pub(super) fn animate(&mut self, effect: SpeechEffect, time: f32) {
		match effect {
			SpeechEffect::Off => {}
			SpeechEffect::Fire => {
				// The tongue sways sideways at its tip; the hot, brighter core stays low.
				for k in 0..11 {
					let angle = PI + (k as f32 + 0.5) * PI / 11.0;
					let t = time * 7.0 + k as f32 * 2.32;
					let h = 1.9 + 1.4 * t.sin();
					let base = polar(angle, 10.9);
					let mid = polar(angle + 0.05 * t.cos(), 11.4 + h * 0.45);
					let tip = polar(angle - 0.07 * (t * 1.2).sin(), 11.5 + h);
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
						self.stroke(last, point, 2.6, 0x387aff, 0.52);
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
