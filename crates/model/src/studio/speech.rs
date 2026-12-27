//! Shared artwork for the in-call avatar, settings preview and native game overlay.
//! Geometry uses the overlay's 30-unit tile. No frames, textures or inputs are retained.
use super::{Quality, SpeechEffect, SpeechStyle};
use std::f32::consts::{PI, TAU};

type Point = (f32, f32);

fn polar(angle: f32, radius: f32) -> Point {
	let (sin, cos) = angle.sin_cos();
	(radius * cos, radius * sin)
}

impl SpeechEffect {
	pub fn accent(self) -> u32 {
		match self {
			Self::Off => 0x6bf5b4,
			Self::Fire => 0xff8137,
			Self::Electric => 0x70bcff,
			Self::Orbit => 0xab80ff,
			Self::Hearts => 0xff6fa8,
			Self::Sakura => 0xffacd9,
			Self::Crystal => 0x88efff,
			Self::Equalizer => 0x36f4b5,
		}
	}

	/// Six rows, five pixels per row, plus repeat count and highlight colour.
	pub fn sprite(self) -> Option<([u8; 6], i32, u32)> {
		Some(match self {
			Self::Off => return None,
			Self::Fire => ([4, 6, 22, 31, 31, 14], 5, 0xffec76),
			Self::Electric => ([7, 14, 31, 6, 12, 8], 3, 0xdefdff),
			Self::Hearts => ([10, 31, 31, 14, 4, 0], 3, 0xffddf1),
			Self::Orbit => ([4, 4, 31, 4, 4, 0], 3, 0xffffff),
			Self::Sakura => ([4, 21, 31, 14, 10, 0], 4, 0xfff7b2),
			Self::Crystal => ([4, 14, 27, 14, 4, 0], 4, 0xffffff),
			Self::Equalizer => ([4, 5, 21, 21, 21, 0], 3, 0xd9ff76),
		})
	}

	/// Return true when this decoration replaces the renderer-specific HD artwork.
	/// A segment with coincident ends is a dot. All coordinates are relative to centre.
	pub fn draw_rim(
		self,
		style: SpeechStyle,
		t: f32,
		quality: Quality,
		mut stroke: impl FnMut(Point, Point, f32, u32, f32),
	) -> bool {
		let tint = self.accent();
		let glow = quality != Quality::Economy;
		if self == Self::Off {
			return true;
		}
		if style == SpeechStyle::Neon {
			// Two curved ribbons with opposing bright tips and tapering afterglows.
			let steps = if glow { 11 } else { 7 };
			for side in [0., PI] {
				let start = t * 2.1 + side;
				let mut prev = polar(start, 12.5);
				for k in 1..=steps {
					let u = k as f32 / steps as f32;
					let b = polar(start - 2.52 * u, 12.5 + 0.95 * (TAU * u - 3. * t).sin());
					if glow {
						stroke(prev, b, 3.9, tint, 0.24 * (1. - u));
					}
					stroke(prev, b, 2.3 - 1.4 * u, tint, 1. - 0.68 * u);
					if k <= steps / 2 {
						stroke(prev, b, 0.9, 0xffffff, 1. - 1.8 * u);
					}
					prev = b;
				}
			}
			return true;
		}
		if style != SpeechStyle::Hd {
			return false;
		}
		match self {
			Self::Sakura => {
				// Five petals on a slowly turning blossom, with a warm gold centre.
				for k in 0..3 {
					let a = k as f32 * TAU / 3. - t * 0.68;
					let (x, y) = polar(a, 12.45);
					let radius = 1.38 + 0.3 * (4. * t + a).sin();
					if glow {
						stroke((x, y), (x, y), 5.7, 0xe94494, 0.48);
					}
					for j in 0..5 {
						let (dx, dy) = polar(j as f32 * TAU / 5. + a, radius);
						let color = if j % 2 == 0 { 0xffdfeb } else { tint };
						stroke((x, y), (x + dx, y + dy), 1.32, color, 1.);
					}
					stroke((x, y), (x, y), 1.4, 0xffb239, 1.);
					let petal = polar(a + 0.68, 12.65 + (a + t * 3.).sin());
					stroke(petal, (petal.0 + 0.6, petal.1 - 0.5), 1.15, tint, 0.95);
				}
			}
			Self::Crystal => {
				for k in 0..8 {
					let a = k as f32 * TAU / 8. + t * 0.37;
					let h = 0.5 + 0.5 * (a * 4. + t * 3.).cos();
					let foot = polar(a, 10.6);
					let tip = polar(a, 12.6 + 1.8 * h);
					if glow {
						stroke(foot, tip, 3.8, 0x5082ff, 0.42);
					}
					for (sign, color) in [(1., 0x588cff), (-1., tint)] {
						let flank = polar(a + sign * 0.105, 11.6 + h * 0.6);
						stroke(foot, flank, 1.15, color, 1.);
						stroke(flank, tip, 1.15, color, 1.);
					}
					stroke(foot, tip, 0.8, 0xffffff, 0.54 + 0.42 * h);
				}
			}
			Self::Equalizer => {
				// Decorative only. No microphone level or audio enters this renderer.
				let count = if glow { 24 } else { 16 };
				for k in 0..count {
					let a = TAU * k as f32 / count as f32;
					let h = 0.5 + 0.28 * (a * 5. - t * 7.).sin() + 0.22 * (a * 3. + t * 4.).cos();
					let foot = polar(a, 11.45);
					let tip = polar(a, 11.85 + 2.3 * h);
					if glow {
						stroke(foot, tip, 3.2, 0x08eca1, 0.22);
					}
					stroke(foot, tip, 1.42, tint, 1.);
					if h > 0.5 {
						stroke(tip, tip, 1.45, 0xe4ff68, 1.);
					}
				}
			}
			_ => return false,
		}
		true
	}
}
