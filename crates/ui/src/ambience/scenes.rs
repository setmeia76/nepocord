//! Procedural backgrounds. All movement derives from the same focus-aware
//! phase. No image decoding, extra textures or persistent simulation state.
use crate::design::mix;
use egui::{Color32 as Color, Context, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use model::studio::Motion;
use std::f32::consts::{PI, TAU};

struct Scene {
	p: Painter,
	rect: Rect,
	phase: f32,
	economy: bool,
}

pub(super) fn paint(ctx: &Context, rect: Rect, frame: super::Frame) {
	let scene = Scene {
		p: super::background_painter(ctx, rect),
		rect,
		phase: frame.phase,
		economy: frame.economy,
	};
	match frame.mode {
		Motion::MoonTide => scene.moon_tide(),
		Motion::PolarSky => scene.polar_sky(),
		Motion::NeonHorizon => scene.neon_horizon(),
		_ => return,
	}
	super::shade_for_ink(ctx, &scene.p, rect, frame.strength);
}

// Connect consecutive spans of a vertical or horizontal strip.
fn stitch(mesh: &mut Mesh, start: u32, stride: u32) {
	for i in start..start + stride - 1 {
		mesh.add_triangle(i - stride, i, i + 1);
		mesh.add_triangle(i - stride, i + 1, i + 1 - stride);
	}
}

impl Scene {
	fn at(&self, x: f32, y: f32) -> Pos2 {
		self.rect.min + vec2(self.rect.width() * x, self.rect.height() * y)
	}

	fn gradient(&self, bands: &[(f32, Color)]) {
		let mut mesh = Mesh::default();
		for (i, &(y, col)) in bands.iter().enumerate() {
			mesh.colored_vertex(self.at(0., y), col);
			mesh.colored_vertex(self.at(1., y), col);
			if i != 0 {
				stitch(&mut mesh, 2 * i as u32, 2);
			}
		}
		self.p.add(Shape::mesh(mesh));
	}

	fn glow(&self, center: Pos2, radius: f32, color: Color) {
		let mut mesh = Mesh::default();
		let divisions = if self.economy { 24 } else { 48 };
		mesh.colored_vertex(center, color);
		for i in 0..=divisions {
			let p = center + Vec2::angled(TAU * i as f32 / divisions as f32) * radius;
			mesh.colored_vertex(p, Color::TRANSPARENT);
			if i > 0 {
				mesh.add_triangle(0, i, i + 1);
			}
		}
		self.p.add(Shape::mesh(mesh));
	}

	fn stars(&self, height: f32, color: Color) {
		for i in 0..if self.economy { 36 } else { 84 } {
			let k = i as f32 + 1.;
			let x = (k * 0.754878).fract();
			let y = (k * 0.56984).fract();
			let peak = 0.5 + 0.5 * (self.phase * 2. + k * 4.21).sin();
			let bright = (0.28 + 0.68 * peak) * (1. - y * y);
			let star = self.at(x, height * y);
			let ink = color.gamma_multiply(bright);
			if i % 11 == 0 {
				for axis in [vec2(1., 0.), vec2(0., 1.)] {
					let d = axis * (1.5 + peak * 2.);
					self.p
						.line_segment([star - d, star + d], Stroke::new(0.8, ink));
				}
			}
			self.p
				.circle_filled(star, 0.64 + 0.38 * (i % 3) as f32, ink);
		}
	}

	// Layered ridges use several fixed-scale triangles and a slow horizontal
	// parallax. The silhouettes return to their initial position every cycle.
	fn mountain(&self, horizon: f32, amplitude: f32, layer: f32, col: Color) {
		let steps = if self.economy { 54 } else { 106 };
		let mut mesh = Mesh::default();
		mesh.reserve_vertices(2 * (steps + 1));
		for i in 0..=steps {
			let x = i as f32 / steps as f32;
			let u = x + layer * 0.139 + 0.006 * layer * self.phase.sin();
			let ridge = |f: f32| ((u * f).rem_euclid(1.) - 0.5).abs() * 2.;
			let height = amplitude * (0.68 * ridge(4.17) + 0.21 * ridge(11.5) + 0.11 * ridge(27.));
			mesh.colored_vertex(self.at(x, horizon - height), col);
			mesh.colored_vertex(self.at(x, horizon), mix(col, Color::BLACK, 0.36));
			if i > 0 {
				stitch(&mut mesh, i as u32 * 2, 2);
			}
		}
		self.p.add(Shape::mesh(mesh));
	}

	fn moon_tide(&self) {
		const WATER: Color = Color::from_rgb(35, 75, 123);
		const MOON: Color = Color::from_rgb(224, 247, 255);
		let horizon = 0.605;
		self.gradient(&[
			(0., Color::from_rgb(6, 10, 35)),
			(0.34, Color::from_rgb(39, 57, 125)),
			(horizon, Color::from_rgb(110, 142, 189)),
			(1., Color::from_rgb(5, 17, 41)),
		]);
		self.stars(0.56, MOON);
		let x = 0.735 + 0.012 * self.phase.sin();
		let center = self.at(x, 0.337 - 0.012 * self.phase.cos());
		let radius = self.rect.height().min(self.rect.width()) * 0.107;
		self.glow(
			center,
			radius * 3.4,
			Color::from_rgba_unmultiplied(136, 207, 255, 153),
		);
		self.glow(center, radius * 1.45, MOON.gamma_multiply(0.54));
		self.p.circle_filled(center, radius, MOON);
		for (dx, dy, size) in [
			(-0.32, -0.37, 0.24),
			(0.08, -0.29, 0.13),
			(0.47, 0.28, 0.18),
			(0.03, 0.52, 0.087),
		] {
			self.p.circle_filled(
				center + vec2(dx, dy) * radius,
				size * radius,
				Color::from_black_alpha(12),
			);
		}
		// Fine drifting clouds in silhouette cross the moon.
		for i in 0..5 {
			let angle = self.phase + i as f32 * 1.73;
			let c = self.at(0.57 + 0.2 * angle.sin(), 0.25 + 0.05 * i as f32);
			let width = self.rect.width() * (0.055 + 0.052 * (1. + angle.cos()));
			let d = vec2(width, 0.);
			self.p.line_segment(
				[c - d, c + d],
				Stroke::new(
					1. + (i % 3) as f32 * 1.6,
					Color::from_rgba_unmultiplied(122, 162, 215, 52),
				),
			);
		}
		self.mountain(horizon, 0.183, 1., Color::from_rgb(45, 64, 118));
		self.mountain(horizon, 0.113, 2., Color::from_rgb(21, 36, 83));
		self.gradient(&[
			(horizon, WATER),
			(0.78, Color::from_rgb(18, 46, 89)),
			(1., Color::from_rgb(6, 13, 40)),
		]);
		// Foreshortened moonlight fragments. The narrowest strokes sit at the horizon.
		for i in 0..if self.economy { 50 } else { 104 } {
			let k = i as f32;
			let depth = (0.31 + k * 0.618034).fract();
			let t = self.phase * 3. + k * 2.79;
			let lit = i % 3 != 0;
			let u = if lit {
				x + (0.02 + depth * 0.094) * t.sin()
			} else {
				(k * 0.754878).fract()
			};
			let y = horizon + (1. - horizon) * depth * depth;
			let pos = self.at(u, y);
			let d = vec2(
				(0.018 + 0.025 * depth) * (1. + 0.56 * t.cos()) * self.rect.width(),
				0.,
			);
			let tint = if lit {
				MOON
			} else {
				Color::from_rgb(120, 165, 223)
			};
			let c = tint.gamma_multiply((0.20 + 0.23 * (1. + t.cos())) * (1. - depth * 0.8));
			self.p
				.line_segment([pos - d, pos + d], Stroke::new(0.85 + depth * 1.35, c));
		}
	}

	fn polar_sky(&self) {
		let horizon = 0.83;
		let mint = Color::from_rgb(73, 247, 193);
		let polar = Color::from_rgb(121, 121, 255);
		self.gradient(&[
			(0., Color::from_rgb(5, 11, 30)),
			(0.45, Color::from_rgb(12, 49, 76)),
			(horizon, Color::from_rgb(87, 127, 150)),
			(1., Color::from_rgb(9, 17, 45)),
		]);
		self.stars(0.77, Color::from_rgb(219, 244, 255));
		// Folds in the curtain form a luminous lower edge with high, soft rays.
		for j in 0..if self.economy { 2 } else { 3 } {
			let mut mesh = Mesh::default();
			let n = if self.economy { 88 } else { 162 };
			mesh.reserve_vertices((n + 1) * 5);
			mesh.reserve_triangles(n * 8);
			let k = j as f32;
			for i in 0..=n {
				let u = i as f32 / n as f32;
				let t = self.phase + 2.64 * k;
				let a = TAU * u;
				let lobe = (0.86 * a + t).sin();
				let ripple = (a * 2.5 + t + 1.4 * lobe).sin();
				let ray = (a * 23. + t * 2. + ripple * 4.).cos();
				let y = 0.4
					+ 0.061 * k
					+ 0.115 * lobe
					+ 0.055 * ripple
					+ 0.014 * (a * 7. + t * 2.).cos();
				let length = 0.23 + 0.08 * (ripple + 1.) + 0.072 * ray;
				let opacity = (0.49 + 0.17 * ray) * (0.68 + 0.32 * (a + t).cos());
				let shade = mix(mint, polar, 0.5 + 0.5 * (t - a).sin());
				for (delta, alpha) in [
					(-length, 0.),
					(-0.36 * length, 0.28),
					(-0.04 * length, 0.88),
					(0., 1.),
					(0.025, 0.),
				] {
					mesh.colored_vertex(
						self.at(u - delta * 0.07, y + delta),
						shade.gamma_multiply(opacity * alpha),
					);
				}
				if i > 0 {
					stitch(&mut mesh, i as u32 * 5, 5);
				}
			}
			self.p.add(Shape::mesh(mesh));
		}
		self.mountain(horizon, 0.20, 1., Color::from_rgb(51, 86, 114));
		self.mountain(0.91, 0.21, 2., Color::from_rgb(25, 48, 82));
		self.mountain(1., 0.204, 3., Color::from_rgb(10, 22, 50));
		for i in 0..if self.economy { 18 } else { 44 } {
			let k = i as f32;
			let age = (k * 0.618034 + self.phase / TAU).fract();
			let pos = self.at(
				(0.754878 * k + 0.017 * (k + self.phase * 2.).sin()).rem_euclid(1.),
				age,
			);
			let c = Color::WHITE.gamma_multiply((PI * age).sin() * 0.56);
			self.p.circle_filled(pos, 0.84 + 0.52 * (i % 3) as f32, c);
		}
	}

	fn neon_horizon(&self) {
		let pink = Color::from_rgb(255, 67, 169);
		let violet = Color::from_rgb(161, 85, 255);
		let horizon = 0.66;
		let vanishing = 0.682;
		let skyline = Color::from_rgb(27, 15, 61);
		self.gradient(&[
			(0., Color::from_rgb(10, 6, 32)),
			(0.33, Color::from_rgb(64, 19, 105)),
			(horizon, Color::from_rgb(245, 68, 137)),
			(1., Color::from_rgb(14, 6, 34)),
		]);
		self.stars(0.52, Color::from_rgb(241, 194, 255));
		let center = self.at(vanishing, 0.425 + 0.012 * self.phase.sin());
		let r = self.rect.width().min(self.rect.height()) * 0.19;
		self.glow(center, 2.18 * r, pink.gamma_multiply(0.66));
		// Latitude slices follow a circular outline. Wider gaps toward the bottom.
		let mut disc = Mesh::default();
		for j in 0..12 {
			let top = if j == 0 { -1. } else { (j - 1) as f32 / 11. };
			let end = if j == 0 {
				0.
			} else {
				j as f32 / 11. - 0.012 - 0.04 * top
			};
			let n = if j == 0 { 28 } else { 5 };
			for i in 0..=n {
				let t = i as f32 / n as f32;
				let lat = if j == 0 {
					-(t * PI * 0.5).cos()
				} else {
					top + (end - top) * t
				};
				let d = r * (1. - lat * lat).max(0.).sqrt();
				let shade = mix(Color::from_rgb(255, 218, 113), pink, 0.5 + 0.5 * lat);
				let id = disc.vertices.len() as u32;
				disc.colored_vertex(center + vec2(-d, lat * r), shade);
				disc.colored_vertex(center + vec2(d, lat * r), shade);
				if i > 0 {
					stitch(&mut disc, id, 2);
				}
			}
		}
		self.p.add(Shape::mesh(disc));

		// Leave a valley underneath the sun, then build a layered skyline.
		for layer in 0..2 {
			let n = if self.economy { 30 } else { 44 };
			for i in 0..n {
				let u = i as f32 / n as f32;
				let k = i as f32 + layer as f32 * 1.331;
				let distance = ((u - vanishing).abs() * 4.8).min(1.);
				let h = 0.018 + (0.02 + (k * 0.41421).fract() * 0.221) * distance;
				let rect = Rect::from_min_max(
					self.at(u, horizon - h),
					self.at(u + 1.06 / n as f32, horizon),
				);
				let col = if layer == 0 {
					Color::from_rgb(74, 32, 102)
				} else {
					skyline
				};
				self.p.rect_filled(rect, 0, col);
				if layer == 1 && i % 3 == 1 {
					let tip = rect.center_top() - vec2(0., 0.018 * self.rect.height());
					self.p
						.line_segment([rect.center_top(), tip], Stroke::new(1.2, skyline));
					self.p.circle_filled(
						tip,
						1.3,
						pink.gamma_multiply(0.62 + 0.38 * (self.phase * 2. + k).sin()),
					);
				}
				if !self.economy && layer == 1 && rect.height() > 20. {
					let a = rect.min + vec2(rect.width() * 0.15, 6.);
					self.p.line_segment(
						[a, a + vec2(rect.width() * 0.4, 0.)],
						Stroke::new(1.6, pink.gamma_multiply(0.57)),
					);
				}
			}
		}
		self.gradient(&[
			(horizon, Color::from_rgb(53, 22, 87)),
			(1., Color::from_rgb(13, 7, 34)),
		]);
		let origin = self.at(vanishing, horizon);
		for i in -21..=21 {
			let point = self.at(vanishing + i as f32 * 0.087, 1.);
			self.p.line_segment(
				[origin, point],
				Stroke::new(1., violet.gamma_multiply(0.55)),
			);
		}
		for i in 0..13 {
			let progress = (i as f32 + (self.phase * 3. / TAU).fract()) / 13.;
			let y = horizon + (1. - horizon) * progress * progress;
			let from = self.at(0., y);
			let to = self.at(1., y);
			let ink = mix(pink, violet, progress).gamma_multiply(0.7);
			self.p
				.line_segment([from, to], Stroke::new(1. + progress, ink));
		}
		self.p.line_segment(
			[self.at(0., horizon), self.at(1., horizon)],
			Stroke::new(1.8, pink),
		);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn all_scenes_render_valid_bounded_meshes_on_narrow_and_wide_windows() {
		let ctx = Context::default();
		for mode in [Motion::MoonTide, Motion::PolarSky, Motion::NeonHorizon] {
			for economy in [true, false] {
				for size in [vec2(320., 840.), vec2(1920., 1080.)] {
					let rect = Rect::from_min_size(Pos2::ZERO, size);
					let output = ctx.run_ui(Default::default(), |_| {
						paint(
							&ctx,
							rect,
							super::super::Frame {
								mode,
								economy,
								phase: 2.,
								..Default::default()
							},
						);
					});
					let mut vertices = 0;
					for item in &output.shapes {
						if let Shape::Mesh(mesh) = &item.shape {
							assert!(mesh.is_valid());
							assert!(
								mesh.vertices
									.iter()
									.all(|v| v.pos.x.is_finite() && v.pos.y.is_finite())
							);
							vertices += mesh.vertices.len();
						}
					}
					assert!(vertices > 0 && vertices < 4000);
					assert!(output.shapes.len() < 400);
					output.drop_without_applying_deltas();
				}
			}
		}
	}
}
