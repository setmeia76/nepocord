//! The cover palette is computed once per change, on the desktop's decoding worker.
//! Music input consists only of a scalar, per-player peak from Windows.
use crate::design::mix;
use egui::{
	Color32, ColorImage, Context, Mesh, Painter, Rect, Shape, Stroke, StrokeKind, TextureId, Vec2,
	pos2, vec2,
};
use std::f32::consts::{PI, TAU};

const DEFAULT: [Color32; 2] = [
	Color32::from_rgb(254, 96, 190),
	Color32::from_rgb(102, 100, 255),
];

/// A bounded histogram retains accent hues that a single average would turn grey.
/// Downweight deep shadows and white margins; preserve genuinely monochrome art.
pub fn album_palette(image: &ColorImage) -> [Color32; 2] {
	let [width, height] = image.resolution();
	if width == 0 || height == 0 {
		return DEFAULT;
	}
	let mut bins = [[0_u32; 4]; 512];
	let pixels = image.pixels();
	for y in (0..height).step_by(height.div_ceil(32)) {
		for x in (0..width).step_by(width.div_ceil(32)) {
			let pixel = pixels[y * width + x];
			if pixel.a() < 128 {
				continue;
			}
			let [r, g, b] = [pixel.r(), pixel.g(), pixel.b()].map(u32::from);
			let max = r.max(g).max(b);
			let chroma = max - r.min(g).min(b);
			let weight = if max < 28 || (max > 238 && chroma < 24) {
				1
			} else {
				4 + chroma / 12
			};
			let idx = ((r >> 5) << 6) | ((g >> 5) << 3) | (b >> 5);
			let bin = &mut bins[idx as usize];
			for (sum, value) in bin.iter_mut().zip([1, r, g, b]) {
				*sum += value * weight;
			}
		}
	}
	let colors = bins.iter().filter(|bin| bin[0] != 0).map(|&[n, r, g, b]| {
		(
			n,
			Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8),
		)
	});
	let Some((_, primary)) = colors.clone().max_by_key(|v| v.0) else {
		return DEFAULT;
	};
	let distance = |c: Color32| {
		u32::from(primary.r().abs_diff(c.r()))
			+ u32::from(primary.g().abs_diff(c.g()))
			+ u32::from(primary.b().abs_diff(c.b()))
	};
	let accent = colors
		.filter(|(_, c)| distance(*c) > 90)
		.max_by_key(|(weight, c)| weight * distance(*c))
		.map_or_else(|| mix(primary, Color32::WHITE, 0.32), |(_, c)| c);
	[primary, accent]
}

#[derive(Clone, Copy)]
pub(super) struct Response {
	start: [Color32; 2],
	target: [Color32; 2],
	progress: f32,
	level: f32,
	baseline: f32,
	attack: f32,
}
impl Default for Response {
	fn default() -> Self {
		Self {
			start: DEFAULT,
			target: DEFAULT,
			progress: 1.,
			level: 0.,
			baseline: 0.,
			attack: 0.,
		}
	}
}
impl Response {
	fn palette(self) -> [Color32; 2] {
		let u = self.progress * self.progress * (3. - 2. * self.progress);
		std::array::from_fn(|i| mix(self.start[i], self.target[i], u))
	}
	pub(super) fn tick(&mut self, next: Option<[Color32; 2]>, peak: f32, dt: f32) {
		let next = next.unwrap_or(DEFAULT);
		if self.target != next {
			self.start = self.palette();
			self.target = next;
			self.progress = 0.;
		}
		if dt <= 0. {
			return;
		}
		self.progress = (self.progress + dt / 0.85).min(1.);
		// Distinguish short accents from sustained loud sounds. Absolute time
		// constants keep the response similar at 10 fps and on high refresh panels.
		let peak = if peak.is_finite() {
			peak.clamp(0., 1.).sqrt()
		} else {
			0.
		};
		let rate = if peak > self.level { 33. } else { 7. };
		self.level += (peak - self.level) * (1. - (-rate * dt).exp());
		self.baseline += (peak - self.baseline) * (1. - (-3. * dt).exp());
		self.attack = (self.attack * (-7. * dt).exp())
			.max(((self.level - self.baseline) * 2.5).clamp(0., 1.));
	}
}

fn sleeve(rect: Rect) -> Rect {
	let inset = (rect.width() - 720.).clamp(0., 300.);
	let side = (rect.height() * 0.33).min((rect.width() - inset) * 0.44);
	let center = rect.center() + vec2(inset * 0.5, -rect.height() * 0.04);
	Rect::from_center_size(center, Vec2::splat(side))
}

fn sky(rect: Rect, art: Rect, phase: f32, colors: [Color32; 2], level: f32) -> Mesh {
	let mut mesh = Mesh::default();
	mesh.reserve_vertices(17 * 11);
	mesh.reserve_triangles(16 * 10 * 2);
	let base = Color32::from_rgb(8, 8, 18);
	let [a, b] = colors;
	let night = mix(base, a, 0.16);
	let dusk = mix(base, b, 0.19);
	let orbit = Vec2::angled(phase) * 0.63;
	for y in 0..=10 {
		for x in 0..=16 {
			let u = x as f32 / 16.;
			let v = y as f32 / 10.;
			let pos = rect.min + vec2(rect.width() * u, rect.height() * v);
			let d = (pos - art.center()) / art.width();
			let halo = (0.32 + level * 0.10) / (1. + 1.8 * (d - orbit).length_sq());
			let halo2 = (0.34 + level * 0.09) / (1. + 1.6 * (d + orbit).length_sq());
			let sky = mix(night, dusk, (0.62 * v + 0.38 * u).clamp(0., 1.));
			mesh.colored_vertex(pos, mix(mix(sky, a, halo), b, halo2));
			if x > 0 && y > 0 {
				let i = y * 17 + x;
				mesh.add_triangle(i - 18, i - 17, i);
				mesh.add_triangle(i - 18, i, i - 1);
			}
		}
	}
	mesh
}

fn waves(rect: Rect, phase: f32, level: f32, economy: bool, colors: [Color32; 3]) -> Mesh {
	let mut mesh = Mesh::default();
	let steps = if economy { 64 } else { 112 };
	let tracks = if economy { 2 } else { 4 };
	mesh.reserve_vertices((steps + 1) * tracks * 5);
	mesh.reserve_triangles(steps * tracks * 8);
	let amplitude = (0.017 + level * 0.081) * rect.height();
	let glow = 7. + level * 12.;
	for j in 0..tracks {
		let k = j as f32;
		let t = if j % 2 == 1 { -phase } else { phase };
		for i in 0..=steps {
			let u = i as f32 / steps as f32;
			let a = TAU * u;
			let ripple = 0.68 * (a * (2. + k * 0.5) - t * 3. + k).sin()
				+ 0.22 * (a * (6. + k) + t * 2. + k).sin()
				+ 0.10 * level * (a * 13. - t * 4.).sin();
			let y = rect.height() * (0.817 + 0.019 * k) + ripple * amplitude;
			let pos = rect.min + vec2(rect.width() * u, y);
			let color = mix(colors[j % 3], colors[(j + 1) % 3], u);
			let idx = mesh.vertices.len() as u32;
			for (offset, alpha) in [
				(-glow, 0.),
				(-1.9, 0.23),
				(0., 0.99),
				(1.9, 0.23),
				(glow, 0.),
			] {
				mesh.colored_vertex(pos + vec2(0., offset), color.gamma_multiply(alpha));
			}
			if i > 0 {
				for n in idx..idx + 4 {
					mesh.add_triangle(n - 5, n, n + 1);
					mesh.add_triangle(n - 5, n + 1, n - 4);
				}
			}
		}
	}
	mesh
}

// These radial bars stylize a single measured level. They do not claim to be
// frequency bins, nor does the client capture a music stream to compute them.
fn orbit(
	art: Rect,
	phase: f32,
	level: f32,
	attack: f32,
	colors: [Color32; 3],
	economy: bool,
) -> Mesh {
	let count = if economy { 48 } else { 88 };
	let mut mesh = Mesh::default();
	mesh.reserve_vertices(count * 4);
	mesh.reserve_triangles(count * 2);
	let radius = art.width() * 0.746;
	for i in 0..count {
		let angle = TAU * i as f32 / count as f32;
		let dir = Vec2::angled(angle);
		let side = dir.rot90() * (radius * 1.62 / count as f32);
		let pulse =
			0.55 + 0.25 * (angle * 4. - phase * 3.).sin() + 0.20 * (angle * 11. + phase * 5.).cos();
		let inner = art.center() + dir * radius;
		let outer = inner + dir * (radius * (0.015 + level * 0.12 * pulse + attack * 0.047));
		let color = mix(colors[0], colors[1], 0.5 + 0.5 * (angle + phase).cos());
		let idx = mesh.vertices.len() as u32;
		for p in [inner - side, inner + side] {
			mesh.colored_vertex(p, color.gamma_multiply(0.42 + level * 0.42));
		}
		for p in [outer - side, outer + side] {
			mesh.colored_vertex(p, mix(color, colors[2], attack).gamma_multiply(0.75));
		}
		mesh.add_triangle(idx, idx + 1, idx + 2);
		mesh.add_triangle(idx + 2, idx + 1, idx + 3);
	}
	mesh
}

fn record(painter: &Painter, art: Rect, phase: f32, colors: [Color32; 3]) {
	let r = art.width() * 0.48;
	let center = art.center();
	painter.circle_filled(center, r, Color32::from_rgb(13, 13, 24));
	for band in [0.49, 0.56, 0.65, 0.73, 0.76, 0.81, 0.86, 0.95, 1.] {
		painter.circle_stroke(
			center,
			r * band,
			Stroke::new(1., Color32::from_white_alpha(45)),
		);
	}
	painter.circle_filled(center, r * 0.37, mix(colors[0], colors[1], 0.38));
	painter.circle_filled(center, r * 0.065, Color32::from_rgb(25, 12, 54));
	painter.circle_filled(
		center + Vec2::angled(phase * 2.) * r * 0.22,
		r * 0.037,
		colors[2],
	);
}

pub(super) fn paint(ctx: &Context, rect: Rect, frame: super::Frame, cover: Option<TextureId>) {
	let background = super::background_painter(ctx, rect);
	let mut painter = background.clone();
	let phase = frame.phase;
	let level = frame.pulse.level;
	let attack = frame.pulse.attack;
	let art = sleeve(rect);
	let tones = frame.pulse.palette();
	let colors = [
		mix(tones[0], Color32::WHITE, 0.36),
		mix(tones[1], Color32::WHITE, 0.32),
		mix(mix(tones[0], tones[1], 0.45), Color32::WHITE, 0.76),
	];
	painter.add(Shape::mesh(sky(rect, art, phase, tones, level)));
	painter.multiply_opacity(0.55 + 0.45 * frame.strength);
	painter.add(Shape::mesh(waves(
		rect,
		phase,
		level,
		frame.economy,
		colors,
	)));
	for i in 0..if frame.economy { 26 } else { 68 } {
		let k = i as f32;
		let age = (k * 0.618034 + phase / TAU).fract();
		let pos = rect.left_bottom()
			+ vec2(
				rect.width() * (0.013 + 0.974 * (k * 0.754878).fract())
					+ (14. + 12. * level) * (phase + k).sin(),
				-rect.height() * (0.085 + 0.85 * age),
			);
		let opacity = (PI * age).sin() * (0.64 + 0.35 * level);
		let color = colors[i % 3].gamma_multiply(opacity);
		let radius = 0.8 + (k % 4.) * 0.37 + attack * 1.3;
		painter.circle_filled(pos, radius, color);
		if !frame.economy && i % 5 == 0 {
			painter.circle_filled(pos, radius * 2.4, color.gamma_multiply(0.14));
		}
	}
	painter.add(Shape::mesh(orbit(
		art,
		phase,
		level,
		attack,
		colors,
		frame.economy,
	)));
	if let Some(id) = cover {
		let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
		for i in [3., 2., 1.] {
			painter.rect_filled(
				art.expand(i * (4. + attack * 3.)),
				15,
				colors[1].gamma_multiply(0.052),
			);
		}
		painter.add(egui::epaint::RectShape::filled(art, 10, Color32::WHITE).with_texture(id, uv));
		painter.rect_stroke(
			art,
			10,
			Stroke::new(1.5, colors[2].gamma_multiply(0.6)),
			StrokeKind::Inside,
		);
	} else {
		record(&painter, art, phase, colors);
	}
	super::shade_for_ink(ctx, &background, rect, frame.strength);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn sampled_album_colors_ignore_letterboxing_and_retain_an_accent() {
		let mut cover = ColorImage::filled([32, 32], Color32::BLACK);
		let red = Color32::from_rgb(221, 22, 19);
		let green = Color32::from_rgb(12, 178, 24);
		cover.pixels_mut()[200..720].fill(red);
		cover.pixels_mut()[720..897].fill(green);
		assert_eq!(album_palette(&cover), [red, green]);
		assert_eq!(
			album_palette(&ColorImage::filled([4, 4], Color32::TRANSPARENT)),
			DEFAULT
		);
		assert_eq!(
			album_palette(&ColorImage::filled([4, 4], Color32::WHITE))[0],
			Color32::WHITE
		);
	}

	#[test]
	fn palette_crossfades_without_jumping_on_a_second_skip_or_unfocus() {
		let mut response = Response::default();
		let red = [Color32::RED; 2];
		let blue = [Color32::BLUE; 2];
		response.tick(Some(red), 1., 0.35);
		let before = response.palette();
		assert_ne!(before, DEFAULT);
		assert_ne!(before, red);
		response.tick(Some(blue), 0., 0.);
		assert_eq!(response.palette(), before);
		response.tick(Some(blue), 0., 1.);
		assert_eq!(response.palette(), blue);
		assert!(response.level < 0.01);
		response.tick(None, 0., 1.);
		assert_eq!(response.palette(), DEFAULT);
	}

	#[test]
	fn waves_follow_meter_and_economy_reduces_geometry() {
		let rect = Rect::from_min_size(pos2(11., 20.), vec2(1600., 900.));
		let colors = [DEFAULT[0], DEFAULT[1], Color32::WHITE];
		let quiet = waves(rect, 0., 0., false, colors);
		let loud = waves(rect, 0., 1., false, colors);
		let eco = waves(rect, 0., 1., true, colors);
		assert!(quiet.is_valid() && loud.is_valid() && eco.is_valid());
		assert!(loud.calc_bounds().height() > quiet.calc_bounds().height());
		assert!(eco.vertices.len() < loud.vertices.len() / 2);
		let art = sleeve(rect);
		assert!(sky(rect, art, 0., DEFAULT, 1.).is_valid());
		assert!(orbit(art, 0., 1., 1., colors, true).is_valid());
		assert!(
			orbit(art, 0., 1., 1., colors, false).calc_bounds().height()
				> orbit(art, 0., 0., 0., colors, false).calc_bounds().height()
		);
	}

	#[test]
	fn cover_stays_square_and_above_the_waves() {
		for size in [vec2(420., 820.), vec2(1280., 720.), vec2(3440., 1440.)] {
			let rect = Rect::from_min_size(pos2(0., 0.), size);
			let art = sleeve(rect);
			assert!((art.width() - art.height()).abs() < 0.001);
			assert!(rect.contains_rect(art) && art.bottom() < rect.height() * 0.7);
		}
	}
}
