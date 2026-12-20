//! Music wallpaper. Only the supplied meter controls the amplitude. The phase
//! moves the particles and carries ripples horizontally, including in silence.
use crate::design::mix;
use egui::{
	Color32, Context, LayerId, Mesh, Rect, Shape, Stroke, StrokeKind, TextureId, pos2, vec2,
};
use std::f32::consts::{PI, TAU};

const ORCHID: Color32 = Color32::from_rgb(251, 125, 216);
const IRIS: Color32 = Color32::from_rgb(147, 131, 255);
const ICE: Color32 = Color32::from_rgb(96, 232, 255);

fn sleeve(rect: Rect) -> Rect {
	// Allow room for the server and channel lists on wide windows.
	let inset = (rect.width() - 720.).clamp(0., 300.);
	let side = (rect.height() * 0.36).min((rect.width() - inset) * 0.47);
	let center = rect.center() + vec2(inset * 0.5, -rect.height() * 0.04);
	Rect::from_center_size(center, vec2(side, side))
}

fn sky(rect: Rect, art: Rect, level: f32) -> Mesh {
	let mut mesh = Mesh::default();
	mesh.reserve_vertices(13 * 9);
	mesh.reserve_triangles(12 * 8 * 2);
	let night = Color32::from_rgb(14, 11, 36);
	let dusk = Color32::from_rgb(42, 19, 72);
	for y in 0..=8 {
		for x in 0..=12 {
			let u = x as f32 / 12.;
			let v = y as f32 / 8.;
			let pos = rect.min + vec2(rect.width() * u, rect.height() * v);
			let d = (pos - art.center()) / art.width();
			let halo = (0.42 + level * 0.28) / (1. + 2.5 * d.length_sq());
			let tint = mix(ORCHID, IRIS, (0.5 + d.x * 0.7).clamp(0., 1.));
			mesh.colored_vertex(pos, mix(mix(night, dusk, v), tint, halo));
			if x > 0 && y > 0 {
				let i = y * 13 + x;
				mesh.add_triangle(i - 14, i - 13, i);
				mesh.add_triangle(i - 14, i, i - 1);
			}
		}
	}
	mesh
}

// A single mesh for the ribbons, including their soft outer edges. No blur
// passes, temporary render targets or separately allocated paths per wave.
fn waves(rect: Rect, phase: f32, level: f32, economy: bool) -> Mesh {
	let mut mesh = Mesh::default();
	let steps = if economy { 64 } else { 112 };
	let tracks = if economy { 2 } else { 3 };
	mesh.reserve_vertices((steps + 1) * tracks * 5);
	mesh.reserve_triangles(steps * tracks * 8);
	let amplitude = (0.009 + level * 0.092) * rect.height();
	let glow = 6. + level * 10.;
	for j in 0..tracks {
		let k = j as f32;
		let t = if j == 1 { -phase } else { phase };
		for i in 0..=steps {
			let u = i as f32 / steps as f32;
			let a = TAU * u;
			let ripple =
				0.72 * (a * (2.5 + k) - t * 2. + k).sin() + 0.28 * (a * (6. + k) + t + k).sin();
			let y = rect.height() * (0.83 + 0.019 * k) + ripple * amplitude;
			let pos = rect.min + vec2(rect.width() * u, y);
			let color = mix([IRIS, ORCHID, ICE][j], [ICE, IRIS, ORCHID][j], u);
			let idx = mesh.vertices.len() as u32;
			for (offset, alpha) in [
				(-glow, 0.),
				(-1.9, 0.16),
				(0., 0.98),
				(1.9, 0.16),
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

pub(super) fn paint(
	ctx: &Context,
	rect: Rect,
	phase: f32,
	strength: f32,
	level: f32,
	cover: Option<TextureId>,
	economy: bool,
) {
	if rect.width() < 1. || rect.height() < 1. {
		return;
	}
	let mut painter = ctx
		.layer_painter(LayerId::background())
		.with_clip_rect(rect);
	let (effects, transparency, _) = crate::design::window_effects();
	if effects {
		painter.set_opacity(1. - f32::from(transparency.min(100)) / 100.);
	}
	let level = level.clamp(0., 1.);
	let art = sleeve(rect);
	painter.add(Shape::mesh(sky(rect, art, level)));
	painter.multiply_opacity(0.55 + 0.45 * strength);
	painter.add(Shape::mesh(waves(rect, phase, level, economy)));
	for i in 0..if economy { 32 } else { 72 } {
		let k = i as f32;
		let age = (k * 0.618034 + phase / TAU).fract();
		let pos = rect.left_bottom()
			+ vec2(
				rect.width() * (0.013 + 0.974 * (k * 0.754878).fract()) + 12. * (phase + k).sin(),
				-rect.height() * (0.1 + 0.81 * age),
			);
		let opacity = (PI * age).sin() * (0.65 + 0.35 * level);
		let color = [ORCHID, ICE, Color32::WHITE][i % 3].gamma_multiply(opacity);
		painter.circle_filled(pos, 0.8 + (k % 4.) * 0.35 + level, color);
	}
	if let Some(id) = cover {
		let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
		painter.add(egui::epaint::RectShape::filled(art, 9, Color32::WHITE).with_texture(id, uv));
		painter.rect_stroke(
			art,
			9,
			Stroke::new(1.5, Color32::from_white_alpha(105)),
			StrokeKind::Inside,
		);
	} else {
		// A quiet record when the player does not supply a thumbnail.
		let r = art.width() * 0.42;
		let center = art.center();
		painter.circle_filled(center, r, Color32::from_black_alpha(106));
		for band in [0.51, 0.56, 0.76, 0.81, 0.86, 1.] {
			painter.circle_stroke(
				center,
				r * band,
				Stroke::new(1., Color32::from_white_alpha(42)),
			);
		}
		painter.circle_filled(center, r * 0.35, mix(IRIS, ORCHID, 0.38));
		painter.circle_filled(center, r * 0.07, Color32::from_rgb(25, 12, 54));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn waves_follow_meter_and_economy_reduces_geometry() {
		let rect = Rect::from_min_size(pos2(11., 20.), vec2(1600., 900.));
		let quiet = waves(rect, 0., 0., false);
		let loud = waves(rect, 0., 1., false);
		let eco = waves(rect, 0., 1., true);
		assert!(quiet.is_valid() && loud.is_valid() && eco.is_valid());
		assert!(loud.calc_bounds().height() > quiet.calc_bounds().height());
		assert!(eco.vertices.len() < loud.vertices.len() / 2);
		assert!(sky(rect, sleeve(rect), 1.).is_valid());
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
