//! Paint directly over the selected still. All timing comes from the focused
//! animation clock. No particle simulation, readback, or per-frame uploads.
use super::{Frame, background_painter};
use egui::{Color32 as C, Context, Mesh, Pos2, Rect, Shape, TextureId, Vec2, pos2, vec2};
use model::studio::Motion;
use std::f32::consts::{PI, TAU};

pub(super) fn paint(ctx: &Context, rect: Rect, frame: Frame, (id, size): (TextureId, Vec2)) {
	let painter = background_painter(ctx, rect);
	let uv = crate::avatars::cover_uv(size, rect.size());
	// Keep the gate, the train and the sun in view in portrait windows.
	let offset = vec2((1. - uv.width()) * 0.72, (1. - uv.height()) * 0.34);
	let crop = Rect::from_min_size(offset.to_pos2(), uv.size());
	let full = size * (rect.width() / size.x).max(rect.height() / size.y);
	let art = Rect::from_min_size(rect.min - offset * full, full);
	painter.image(id, rect, crop, C::WHITE);
	let mut mesh = Mesh::default();
	let t = frame.phase;
	let eco = frame.economy;
	match frame.mode {
		Motion::Sakura => petals(&mut mesh, rect, art, t, eco),
		Motion::NightTrain => shower(&mut mesh, rect, art, t, eco),
		Motion::SolarEclipse => corona(&mut mesh, rect, art, t, eco),
		_ => return,
	}
	// Preserve detail near the focal point while shading the message column.
	let veil = |alpha: u8| C::from_black_alpha((alpha as f32 * frame.strength) as u8);
	for (a, b, l, r) in [
		(0., 0.38, 142, 130),
		(0.38, 0.7, 130, 78),
		(0.7, 1., 78, 108),
	] {
		let tl = rect.lerp_inside(vec2(a, 0.));
		let br = rect.lerp_inside(vec2(b, 1.));
		quad(
			&mut mesh,
			[tl, pos2(tl.x, br.y), br, pos2(br.x, tl.y)],
			veil(l),
			veil(r),
		);
	}
	painter.add(Shape::mesh(mesh));
}

fn quad(m: &mut Mesh, points: [Pos2; 4], a: C, b: C) {
	let i = m.vertices.len() as u32;
	for (point, color) in points.into_iter().zip([a, a, b, b]) {
		m.colored_vertex(point, color);
	}
	m.add_triangle(i, i + 1, i + 2);
	m.add_triangle(i, i + 2, i + 3);
}

fn glow(m: &mut Mesh, center: Pos2, r: f32, color: C) {
	let i = m.vertices.len() as u32;
	m.colored_vertex(center, color);
	for k in 0..=20 {
		m.colored_vertex(
			center + Vec2::angled(k as f32 * TAU / 20.) * r,
			C::TRANSPARENT,
		);
		if k > 0 {
			m.add_triangle(i, i + k, i + k + 1);
		}
	}
}

fn petals(m: &mut Mesh, rect: Rect, art: Rect, t: f32, eco: bool) {
	for (x, y) in [(0.592, 0.535), (0.896, 0.479)] {
		let a = 0.42 + 0.1 * (t * 4. + x * 14.).sin() + 0.06 * (t * 9.).cos();
		glow(
			m,
			art.lerp_inside(vec2(x, y)),
			art.height() * 0.062,
			C::from_rgb(255, 152, 56).gamma_multiply(a),
		);
	}
	for i in 1..=if eco { 22 } else { 54 } {
		let k = i as f32;
		let depth = (k * 0.754878).fract();
		let age = (k * 0.618034 + (1. + (i % 2) as f32) * t / TAU).fract();
		let turn = k * 3.5 + t * 3.;
		let x = ((k * 0.4361).fract() + 0.21 - 0.41 * age + 0.045 * turn.sin()).rem_euclid(1.);
		let c = rect.lerp_inside(vec2(x, age + 0.015 * turn.cos()));
		let axis = Vec2::angled(turn + 0.65 * (k + t).sin()) * (1.8 + 4. * depth);
		let edge = axis.rot90() * (0.1 + 0.5 * (t * 5. + k).sin().abs());
		let opacity = (PI * age).sin() * (0.46 + depth * 0.5);
		let bright = C::from_rgb(255, 217, 231).gamma_multiply(opacity);
		let rose = C::from_rgb(253, 132, 172).gamma_multiply(opacity);
		// Asymmetric petal with a pale folded edge and a small central notch.
		quad(
			m,
			[c - axis, c + edge, c + axis, c + 0.63 * axis - 0.18 * edge],
			bright,
			rose,
		);
		quad(
			m,
			[
				c - axis,
				c + 0.63 * axis - 0.18 * edge,
				c + 0.8 * axis - 0.65 * edge,
				c - edge,
			],
			rose,
			bright,
		);
	}
}

fn shower(m: &mut Mesh, rect: Rect, art: Rect, t: f32, eco: bool) {
	let lamp = C::from_rgb(255, 185, 76);
	for x in [0.789, 0.812] {
		glow(
			m,
			art.lerp_inside(vec2(x, 0.396)),
			art.height() * 0.048,
			lamp.gamma_multiply(0.47 + 0.14 * (t * 3.).sin()),
		);
	}
	let cyan = C::from_rgb(136, 239, 255);
	for i in 1..=if eco { 80 } else { 210 } {
		let k = i as f32;
		let d = (0.754878 * k).fract();
		let y = (k * 0.41421 + t / TAU * (4 + i % 4) as f32).fract();
		let x = (k * 0.56984 - 0.09 * y).rem_euclid(1.);
		let head = rect.lerp_inside(vec2(x, y));
		let tail = head + vec2(0.13, -1.) * (5. + 21. * d);
		let w = vec2(0.35 + 0.32 * d, 0.);
		quad(
			m,
			[tail - w, tail + w, head + w, head - w],
			C::TRANSPARENT,
			cyan.gamma_multiply(0.22 + 0.32 * d),
		);
	}
	// Broken reflections, constrained to the canal and the wet walkway.
	for i in 1..=if eco { 16 } else { 44 } {
		let k = i as f32;
		let x = [0.452, 0.775, 0.908, 0.739][i % 4];
		let y = 0.67 + 0.33 * (k * 0.618034).fract();
		let wave = k * 9. + 4. * t;
		let center = art.lerp_inside(vec2(x + 0.021 * wave.sin(), y));
		let length = vec2((0.008 + 0.007 * wave.cos()) * art.width(), 0.);
		let color = if i % 2 == 0 { lamp } else { cyan };
		let w = vec2(0., 0.9);
		quad(
			m,
			[
				center - length,
				center - length + w,
				center + length + w,
				center + length,
			],
			color.gamma_multiply(0.49),
			C::TRANSPARENT,
		);
	}
}

fn corona(m: &mut Mesh, rect: Rect, art: Rect, t: f32, eco: bool) {
	let center = art.lerp_inside(vec2(0.706, 0.277));
	let radius = art.height() * 0.14;
	let gold = C::from_rgb(255, 201, 89);
	let fire = C::from_rgb(255, 87, 21);
	let n = if eco { 64 } else { 128 };
	for i in 0..n {
		let ray = |j: usize| {
			let a = TAU * j as f32 / n as f32;
			let u = Vec2::angled(a);
			let flare = 0.13 + 0.052 * (a * 5. + t * 2.).sin() + 0.045 * (a * 13. - 3. * t).cos();
			(center + u * radius, center + u * radius * (1. + flare))
		};
		let (a, b) = ray(i);
		let (c, d) = ray(i + 1);
		quad(
			m,
			[a, c, d, b],
			fire.gamma_multiply(0.57 + 0.19 * (t * 3.).sin()),
			C::TRANSPARENT,
		);
	}
	let spark = center + Vec2::angled(-t) * radius;
	glow(m, spark, radius * 0.32, gold.gamma_multiply(0.72));
	glow(m, spark, radius * 0.07, C::WHITE);
	for i in 1..=if eco { 26 } else { 68 } {
		let k = i as f32;
		let age = (k * 0.21132 + t / TAU * (1 + i % 3) as f32).fract();
		let x = (k * 0.618034 + 0.17 * age + 0.023 * (t * 4. + k).cos()).fract();
		let c = rect.lerp_inside(vec2(x, 1. - age * 0.72));
		let v = vec2(1., -1.5) * (0.7 + (k * 0.704).fract() * 2.);
		let w = v.rot90() * 0.3;
		let a = (age * PI).sin();
		quad(
			m,
			[c + v, c + w, c - v, c - w],
			gold.gamma_multiply(a),
			fire.gamma_multiply(0.48 * a),
		);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn effects_fit_one_bounded_batch_across_sizes_and_cycles() {
		for effect in [petals, shower, corona] {
			for size in [vec2(320., 840.), vec2(1920., 1080.), vec2(2400., 600.)] {
				let rect = Rect::from_min_size(Pos2::ZERO, size);
				for t in [0., 0.51, 3.11, TAU] {
					let mut last = 0;
					for eco in [true, false] {
						let mut mesh = Mesh::default();
						effect(&mut mesh, rect, rect, t, eco);
						assert!(mesh.is_valid() && mesh.vertices.iter().all(|v| v.pos.is_finite()));
						assert!(mesh.vertices.len() > last && mesh.vertices.len() < 1200);
						last = mesh.vertices.len();
					}
				}
			}
		}
	}
}
