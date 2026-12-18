//! Small procedural backdrop. One mesh, no image decoding or work when switched off.
use egui::{Color32, Context, Mesh, Rect};
use model::studio::{Motion, Preferences};
use std::cell::Cell;

#[derive(Clone, Copy, Default)]
struct Frame {
	mode: Motion,
	strength: f32,
	phase: f32,
	previous: Option<f64>,
}

thread_local! {static CURRENT:Cell<Frame> = const {Cell::new(Frame{mode:Motion::Off,strength:0.,phase:0.,previous:None})};}

pub(super) fn enabled() -> bool {
	CURRENT.get().mode != Motion::Off
}

pub fn animate(ctx: &Context, p: Preferences) {
	if p.motion == Motion::Off || p.intensity == 0 {
		CURRENT.set(Frame::default());
		return;
	}
	let (time, visible) = ctx.input(|i| {
		(
			i.time,
			i.focused
				&& i.viewport().minimized != Some(true)
				&& i.viewport().visible() != Some(false),
		)
	});
	let mut frame = CURRENT.get();
	frame.mode = p.motion;
	frame.strength = f32::from(p.intensity.min(100)) / 100.;
	if visible {
		if let Some(last) = frame.previous {
			let dt = (time - last).clamp(0., 0.25) as f32;
			frame.phase = (frame.phase
				+ dt * std::f32::consts::TAU / f32::from(p.period.clamp(4, 60)))
				% std::f32::consts::TAU;
		}
		ctx.request_repaint_after(std::time::Duration::from_millis(if p.economy {
			100
		} else {
			40
		}));
	}
	frame.previous = visible.then_some(time);
	CURRENT.set(frame);
}

pub(super) fn reveal(p: &mut crate::design::Palette) {
	let frame = CURRENT.get();
	if frame.mode == Motion::Off {
		return;
	}
	let factor = 1. - 0.46 * frame.strength;
	for layer in [
		&mut p.base,
		&mut p.sidebar,
		&mut p.chat,
		&mut p.canvas,
		&mut p.surface,
	] {
		*layer = layer.gamma_multiply(factor);
	}
}

fn gradient(frame: Frame, rect: Rect, base: Color32) -> Mesh {
	let light = base.r() as u16 + base.g() as u16 + base.b() as u16 > 390;
	let colors = match frame.mode {
		Motion::Aurora => [0x057d88, 0x3840b4, 0x10ac95],
		Motion::Sunset => [0xd84260, 0x8a2879, 0xe68034],
		_ => [0x7633bf, 0x0055ca, 0xf04ec1],
	}
	.map(|rgb: u32| Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
	let mut mesh = Mesh::default();
	let t = frame.phase;
	let blend = if light { 0.44 } else { 0.64 };
	for y in 0..=8u32 {
		for x in 0..=12u32 {
			let u = x as f32 / 12.;
			let v = y as f32 / 8.;
			let a = 0.5 + 0.5 * (t + u * 4. + (v * 4. - t).sin()).sin();
			let b = (0.5 + 0.5 * (t + v * 5. - u * 3.).cos()).powi(2);
			let color =
				crate::design::mix(crate::design::mix(colors[0], colors[1], a), colors[2], b);
			let tint = crate::design::mix(base.to_opaque(), color, blend)
				.gamma_multiply(f32::from(base.a()) / 255.);
			mesh.colored_vertex(
				rect.min + egui::vec2(u * rect.width(), v * rect.height()),
				tint,
			);
			if x > 0 && y > 0 {
				let i = y * 13 + x;
				mesh.add_triangle(i - 14, i - 13, i);
				mesh.add_triangle(i - 14, i, i - 1);
			}
		}
	}
	mesh
}

pub(super) fn animated_mesh(rect: Rect, base: Color32) -> Option<Mesh> {
	let frame = CURRENT.get();
	(frame.mode != Motion::Off).then(|| gradient(frame, rect, base))
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn motion_changes_the_mesh_and_reverts_to_zero_work() {
		let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.));
		let base = Color32::from_rgb(6, 8, 24);
		for mode in [Motion::Aurora, Motion::Sunset, Motion::Prism] {
			let mut f = Frame {
				mode,
				..Default::default()
			};
			let a = gradient(f, rect, base);
			f.phase = 1.;
			let b = gradient(f, rect, base);
			assert!(a.is_valid() && b.is_valid());
			assert_eq!(a.vertices.len(), 117);
			assert_ne!(a.vertices[7].color, b.vertices[7].color);
		}
		animate(&Context::default(), Preferences::default());
		assert!(animated_mesh(rect, base).is_none());
	}
}
