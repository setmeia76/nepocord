//! The cover palette is computed once per change, on the desktop's decoding worker.
//! Only four levels and the fallback volume meter cross the audio/UI boundary.
use crate::design::mix;
use egui::{
	Color32, ColorImage, Context, Mesh, Painter, Rect, Shape, Stroke, StrokeKind, TextureId, Vec2,
	pos2, vec2,
};
use model::studio::{Preferences, Quality, Spectrum};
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

#[derive(Clone, Copy, Default)]
pub(super) struct Layers {
	quality: Quality,
	background: bool,
	cover: bool,
	waves: bool,
	equalizer: bool,
	ripples: bool,
	particles: bool,
}

impl From<Preferences> for Layers {
	fn from(p: Preferences) -> Self {
		Self {
			quality: p.quality(),
			background: p.pulse_background,
			cover: p.pulse_cover,
			waves: p.pulse_waves,
			equalizer: p.pulse_equalizer,
			ripples: p.pulse_ripples,
			particles: p.pulse_particles,
		}
	}
}

impl Layers {
	pub(super) fn interval(self, response: &Response) -> u64 {
		if response.quiet() {
			return detail(self.quality, 125, 83, 67);
		}
		detail(self.quality, 100, 40, 25)
	}
}

fn detail<T>(quality: Quality, eco: T, balanced: T, ultra: T) -> T {
	match quality {
		Quality::Economy => eco,
		Quality::Balanced => balanced,
		Quality::Ultra => ultra,
	}
}

/// Each band has an independent fast envelope and a moving baseline. Sustained
/// tones keep the equalizer raised without firing an impulse on every frame.
#[derive(Clone, Copy, Default)]
struct Band {
	level: f32,
	baseline: f32,
	last: f32,
	attack: f32,
	reference: f32,
	crest: f32,
}

impl Band {
	fn tick(&mut self, input: f32, dt: f32) -> f32 {
		let signal = if input.is_finite() {
			(input - 0.0004).clamp(0., 3.)
		} else {
			0.
		};
		// Quiet player sessions should still move the dial. Adapt to the
		// recent loudest passage, with a floor to keep noise from swelling
		// to full scale. This gain is visual only, after the noise gate.
		self.reference = signal.max(self.reference * (-0.65 * dt).exp());
		let target = (signal / (0.12 + 0.96 * self.reference)).sqrt();
		let change = target - self.last;
		let rise = target - self.baseline;
		self.last = target;
		let rate = if target > self.level { 37. } else { 11. };
		self.level += (target - self.level) * (1. - (-rate * dt).exp());
		// A falling marker, independent of the frame rate and bar decay.
		self.crest = self.level.max(self.crest - 1.65 * dt);
		self.baseline += (target - self.baseline) * (1. - (-4.5 * dt).exp());
		let impulse = if change > 0.045 && rise > 0.045 {
			(1.6 * change + rise).min(1.)
		} else {
			0.
		};
		self.attack = (self.attack * (-8. * dt).exp()).max(impulse);
		impulse
	}
}

/// Fixed-size histories keep short accents visible even on low refresh rates.
/// Ages are in seconds and only advance while the window has focus.
#[derive(Clone, Copy, Default)]
struct Burst {
	age: f32,
	strength: f32,
	angle: f32,
}
const LIFETIME: f32 = 0.88;

fn advance(bursts: &mut [Burst; 3], impulse: f32, dt: f32) {
	for b in &mut *bursts {
		b.age = (b.age + dt).min(LIFETIME);
		if b.age >= LIFETIME {
			b.strength = 0.;
		}
	}
	if impulse > 0.22 && (bursts[0].strength == 0. || bursts[0].age >= 0.23) {
		let angle = (bursts[0].angle + 2.4) % TAU;
		bursts.rotate_right(1);
		bursts[0] = Burst {
			age: 0.,
			strength: impulse,
			angle,
		};
	}
}

#[derive(Clone, Copy)]
pub(super) struct Response {
	start: [Color32; 2],
	target: [Color32; 2],
	progress: f32,
	sub: Band,
	bass: Band,
	mid: Band,
	high: Band,
	drive: f32,
	rings: [Burst; 3],
	sparks: [Burst; 3],
}

impl Default for Response {
	fn default() -> Self {
		Self {
			start: DEFAULT,
			target: DEFAULT,
			progress: 1.,
			sub: Band::default(),
			bass: Band::default(),
			mid: Band::default(),
			high: Band::default(),
			drive: 0.,
			rings: Default::default(),
			sparks: Default::default(),
		}
	}
}

impl Response {
	fn palette(&self) -> [Color32; 2] {
		let u = self.progress * self.progress * (3. - 2. * self.progress);
		std::array::from_fn(|i| mix(self.start[i], self.target[i], u))
	}

	pub(super) fn reset_audio(&mut self) {
		*self = Self {
			start: self.start,
			target: self.target,
			progress: self.progress,
			drive: self.drive,
			..Default::default()
		};
	}

	fn quiet(&self) -> bool {
		self.progress >= 1.
			&& self.rings[0].strength == 0.
			&& self.sparks[0].strength == 0.
			&& [self.sub, self.bass, self.mid, self.high]
				.iter()
				.all(|b| b.level < 0.01)
	}

	pub(super) fn tick(
		&mut self,
		next: Option<[Color32; 2]>,
		peak: f32,
		spectrum: Option<Spectrum>,
		dt: f32,
	) {
		let next = next.unwrap_or(DEFAULT);
		if self.target != next {
			self.start = self.palette();
			self.target = next;
			self.progress = 0.;
		}
		if dt <= 0. || !dt.is_finite() {
			return;
		}
		self.progress = (self.progress + dt / 0.85).min(1.);
		// Some(zero) means silence. Only an unavailable analyzer can fall
		// back to the player meter; never mix an unrelated peak into a band.
		let (sub, bass, mid, high) = match spectrum {
			Some(s) => (s.sub * 1.8, s.bass * 1.6, s.mid * 1.8, s.high * 3.),
			None => (peak, peak, peak, peak),
		};
		self.sub.tick(sub, dt);
		let kick = self.bass.tick(bass, dt);
		self.mid.tick(mid, dt);
		let treble = self.high.tick(high, dt);
		// Integrate velocity, never multiply the global angle by a changing
		// meter value. A fast attack should accelerate the flow, not teleport it.
		let velocity = self.mid.level * 0.46 + self.bass.attack * 0.83 + self.high.level * 0.18;
		self.drive = (self.drive + dt * velocity) % TAU;
		advance(&mut self.rings, kick, dt);
		advance(&mut self.sparks, treble, dt);
	}
}

/// A temporary palette for both surfaces and opaque controls. Keep the
/// underlying theme intact, including any extension settings.
pub(super) fn dark_palette() -> crate::design::Palette {
	let mut p = crate::design::builtin_colors(true, crate::design::Variant::Eclipse);
	p.base = Color32::from_gray(6);
	p.sidebar = Color32::from_gray(14);
	p.chat = Color32::from_gray(18);
	p.canvas = p.chat;
	p.surface = p.sidebar;
	p.raised = Color32::from_gray(30);
	p.hover = Color32::from_gray(41);
	p.selected = Color32::from_rgb(64, 23, 30);
	p.border = Color32::from_gray(56);
	p.text_strong = Color32::from_gray(250);
	p.text = Color32::from_gray(230);
	p.muted = Color32::from_gray(172);
	p.link = Color32::from_rgb(249, 153, 161);
	p.accent = Color32::from_rgb(157, 26, 43);
	p.accent_text = Color32::WHITE;
	p.mention_bg = Color32::from_rgb(77, 25, 32);
	p.mention_text = Color32::from_rgb(255, 196, 202);
	p.backdrop = None;
	p
}

fn sleeve(rect: Rect) -> Rect {
	let inset = (rect.width() - 720.).clamp(0., 300.);
	let side = (rect.height() * 0.33).min((rect.width() - inset) * 0.44);
	let center = rect.center() + vec2(inset * 0.5, -rect.height() * 0.04);
	Rect::from_center_size(center, Vec2::splat(side))
}

fn sky(rect: Rect, art: Rect, phase: f32, colors: [Color32; 2], level: f32, dark: bool) -> Mesh {
	let mut mesh = Mesh::default();
	mesh.reserve_vertices(17 * 11);
	mesh.reserve_triangles(16 * 10 * 2);
	let base = if dark {
		Color32::from_gray(3)
	} else {
		Color32::from_rgb(8, 8, 18)
	};
	let [a, b] = colors;
	let night = mix(base, a, if dark { 0.02 } else { 0.16 });
	let dusk = mix(base, b, if dark { 0.1 } else { 0.19 });
	// The two light pools breathe outward on sub-bass. Keep sky opacity
	// bounded even with solid white or highly saturated artwork.
	let orbit = Vec2::angled(phase) * (0.49 + 0.5 * level);
	let spread = 1. / (1. + level * 0.68);
	for y in 0..=10 {
		for x in 0..=16 {
			let u = x as f32 / 16.;
			let v = y as f32 / 10.;
			let pos = rect.min + vec2(rect.width() * u, rect.height() * v);
			let d = (pos - art.center()) / art.width();
			let halo = (0.27 + level * 0.17) / (1. + 1.8 * spread * (d - orbit).length_sq());
			let halo2 = (0.27 + level * 0.16) / (1. + 1.6 * spread * (d + orbit).length_sq());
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

// A kick travels from beneath the sleeve towards both edges. Pulso traces a
// smooth swell; 333 draws a narrow, angular double pulse with a trailing dip.
// Sample once per column, sharing displacement and light across all strands.
fn wave_front(distance: f32, ring: Burst, dark: bool) -> f32 {
	if ring.strength == 0. {
		return 0.;
	}
	let age = ring.age / LIFETIME;
	let x = (distance - age * 0.92) * 7.;
	if x.abs() >= 1. {
		return 0.;
	}
	let shape = if dark {
		(1. - 4. * x.abs()).max(0.) - 0.52 * (1. - 3. * (x + 0.33).abs()).max(0.)
			+ 0.24 * (1. - 3. * (x - 0.55).abs()).max(0.)
	} else {
		(1. - x * x).powi(2) * (1. - 5. * x * x)
	};
	shape * ring.strength * (1. - age)
}

fn waves(
	rect: Rect,
	phase: f32,
	response: &Response,
	quality: Quality,
	colors: [Color32; 3],
	dark: bool,
) -> Mesh {
	let mut mesh = Mesh::default();
	let steps = detail(quality, 64, 96, 128);
	let tracks = detail(quality, 2, 4, 5);
	mesh.reserve_vertices((steps + 1) * tracks * 5);
	mesh.reserve_triangles(steps * tracks * 8);
	let stride = (tracks * 5) as u32;
	let origin = (sleeve(rect).center().x - rect.left()) / rect.width();
	let amplitude = 0.016 + response.mid.level * if dark { 0.045 } else { 0.064 };
	for i in 0..=steps {
		let u = i as f32 / steps as f32;
		let a = TAU * u;
		let distance = (u - origin).abs();
		let mut front = wave_front(distance, response.rings[0], dark);
		if quality != Quality::Economy {
			front += wave_front(distance, response.rings[1], dark);
		}
		let light = front.abs().min(1.);
		let glow = 6. + response.mid.level * 10. + light * 9.;
		for j in 0..tracks {
			let k = j as f32;
			let t = if j % 2 == 1 { -phase } else { phase };
			let ripple = 0.7 * (a * (2. + k * 0.5) - t * 3. + k).sin()
				+ (0.2 + 0.1 * response.mid.attack) * (a * (6. + k) + t * 2. + k).sin();
			let y = rect.height()
				* (0.817 + 0.019 * k + ripple * amplitude - front * (0.092 - 0.016 * k));
			let pos = rect.min + vec2(rect.width() * u, y);
			let color = mix(colors[j % 3], colors[(j + 1) % 3], u);
			let color = if light > 0. {
				mix(color, colors[2], light * 0.75)
			} else {
				color
			};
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
					mesh.add_triangle(n - stride, n, n + 1);
					mesh.add_triangle(n - stride, n + 1, n - stride + 1);
				}
			}
		}
	}
	mesh
}

// Around each half of the circle, bins run from sub-bass at the bottom to
// treble at the top. Interpolation fills the gaps between the four meters.
fn orbit(
	art: Rect,
	phase: f32,
	response: &Response,
	colors: [Color32; 3],
	quality: Quality,
	dark: bool,
) -> Mesh {
	let count = detail(quality, 64, 112, 168);
	let mut mesh = Mesh::default();
	let markers = if quality == Quality::Economy {
		0
	} else {
		count / 4
	};
	let ticks = if dark { count / 4 * 3 } else { count };
	mesh.reserve_vertices(ticks * 8 + markers * if dark { 4 } else { 5 });
	mesh.reserve_triangles(ticks * 6 + markers * if dark { 2 } else { 4 });
	let radius = art.width() * (0.77 + 0.034 * response.bass.attack);
	let bands = [response.sub, response.bass, response.mid, response.high];
	for i in 0..count {
		// Separate the dark dial into triplets of cut metal ticks.
		if dark && i % 4 == 2 {
			continue;
		}
		let turn = i as f32 / count as f32;
		let angle = TAU * (turn + 0.25);
		let pos = (turn.min(1. - turn) * 6.).clamp(0., 3.);
		let j = (pos as usize).min(2);
		let blend = |a: f32, b: f32| a + (b - a) * (pos - j as f32);
		let level = blend(bands[j].level, bands[j + 1].level);
		let accent = blend(bands[j].attack, bands[j + 1].attack);
		let dir = Vec2::angled(angle);
		let side = dir.rot90() * (radius * 1.65 / count as f32);
		let pulse = if dark {
			let sweep = 0.5 + 0.5 * (angle * 3. - phase * 4.).cos();
			let step = if i % 4 == 0 { 1. } else { 0.66 };
			step * (0.52 + 0.48 * sweep.powi(3))
		} else {
			0.67 + 0.20 * (angle * 10. - phase * 5.).sin() + 0.13 * (angle * 23. + phase * 6.).cos()
		};
		let height = radius * (0.015 + level * 0.21 * pulse + accent * 0.055);
		let color = mix(colors[0], colors[1], 0.5 + 0.5 * (angle + phase).cos());
		let cap = mix(color, colors[2], 0.3 + 0.7 * accent);
		let body = color.gamma_multiply(0.49 + level * 0.38);
		let tip = cap.gamma_multiply(0.68 + level * 0.32);
		for (n, (shift, tint, width)) in [
			(-radius * 0.04, Color32::TRANSPARENT, 1.4),
			(0., body, 1.),
			(height, tip, 0.85),
			(
				height + radius * (0.02 + accent * 0.07),
				Color32::TRANSPARENT,
				1.15,
			),
		]
		.into_iter()
		.enumerate()
		{
			let p = art.center() + dir * (radius + shift);
			let idx = mesh.vertices.len() as u32;
			mesh.colored_vertex(p - side * width, tint);
			mesh.colored_vertex(p + side * width, tint);
			if n > 0 {
				mesh.add_triangle(idx - 2, idx - 1, idx);
				mesh.add_triangle(idx, idx - 1, idx + 1);
			}
		}
		if markers > 0 && i % 4 == 0 {
			let crest = blend(bands[j].crest, bands[j + 1].crest);
			if crest > 0.04 {
				let gap = radius * (0.03 + (crest - level) * 0.14);
				let tint = cap.gamma_multiply(crest);
				let center = art.center() + dir * (radius + height + gap);
				let width = radius * 0.014;
				if dark {
					let idx = mesh.vertices.len() as u32;
					for v in [-side, side, -side + dir * width, side + dir * width] {
						mesh.colored_vertex(center + v, tint);
					}
					mesh.add_triangle(idx, idx + 1, idx + 2);
					mesh.add_triangle(idx + 2, idx + 1, idx + 3);
				} else {
					glint(&mut mesh, center, dir * width * 1.35, side * 1.4, tint);
				}
			}
		}
	}
	mesh
}

fn ripples(art: Rect, response: &Response, colors: [Color32; 3], quality: Quality) -> Mesh {
	let steps = detail(quality, 52, 88, 132);
	let mut mesh = Mesh::default();
	let rings = response.rings[..detail(quality, 1, 2, 3)]
		.iter()
		.filter(|ring| ring.strength > 0.);
	let count = rings.clone().count();
	mesh.reserve_vertices(count * (steps + 1) * 4);
	mesh.reserve_triangles(count * steps * 6);
	for ring in rings {
		let t = ring.age / LIFETIME;
		let radius = art.width() * (0.74 + 1.10 * t * (2. - t));
		let width = art.width() * (0.055 + t * 0.1);
		let fade = ring.strength * (1. - t).powi(2);
		for i in 0..=steps {
			let a = TAU * i as f32 / steps as f32;
			let dir = Vec2::angled(a);
			let tint = mix(colors[0], colors[1], 0.5 + 0.5 * (a + ring.angle).sin());
			let idx = mesh.vertices.len() as u32;
			for (offset, opacity) in [(-width, 0.), (-2., 0.15), (0., 0.75), (2., 0.)] {
				mesh.colored_vertex(
					art.center() + dir * (radius + offset),
					tint.gamma_multiply(fade * opacity),
				);
			}
			if i > 0 {
				for n in idx..idx + 3 {
					mesh.add_triangle(n - 4, n, n + 1);
					mesh.add_triangle(n - 4, n + 1, n - 3);
				}
			}
		}
	}
	mesh
}

// Draw a whole field of glints in one small batch. Each diamond has an
// opaque core and fades linearly to transparent at the edges.
fn glint(mesh: &mut Mesh, center: egui::Pos2, axis: Vec2, side: Vec2, color: Color32) {
	let i = mesh.vertices.len() as u32;
	mesh.colored_vertex(center, color);
	for v in [axis, side, -axis, -side] {
		mesh.colored_vertex(center + v, Color32::TRANSPARENT);
	}
	for (a, b) in [(1, 2), (2, 3), (3, 4), (4, 1)] {
		mesh.add_triangle(i, i + a, i + b);
	}
}

fn particles(
	rect: Rect,
	art: Rect,
	phase: f32,
	response: &Response,
	colors: [Color32; 3],
	quality: Quality,
) -> Mesh {
	let count = detail(quality, 30, 68, 112);
	let sparks = detail(quality, 14, 26, 40);
	let mut mesh = Mesh::default();
	let bursts = response.sparks.iter().filter(|b| b.strength > 0.);
	let total = count + sparks * bursts.clone().count();
	mesh.reserve_vertices(total * 5);
	mesh.reserve_triangles(total * 4);
	for i in 0..count {
		let k = i as f32;
		let age = (k * 0.618034 + phase / TAU).fract();
		let pos = rect.left_bottom()
			+ vec2(
				rect.width() * (0.013 + 0.974 * (k * 0.754878).fract()) + 18. * (phase + k).sin(),
				-rect.height() * (0.085 + 0.85 * age),
			);
		let opacity = (PI * age).sin() * (0.64 + 0.35 * response.high.level);
		let color = colors[i % 3].gamma_multiply(opacity);
		let size = 1.6 + (k % 4.) * 0.66 + response.high.level * 2.4;
		glint(&mut mesh, pos, vec2(size, 0.), vec2(0., size), color);
	}
	for burst in bursts {
		let t = burst.age / LIFETIME;
		let fade = (1. - t).powi(2);
		for i in 0..sparks {
			let k = i as f32;
			let length = 0.46 + (k * 0.377).fract() * 0.89;
			let curl = if i % 2 == 0 { 0.53 } else { -0.53 };
			let dir = Vec2::angled(k * 2.4 + burst.angle + curl * t);
			let distance = art.width() * (0.79 + (1. - fade) * length);
			let pos = art.center() + dir * distance;
			let tangent = dir + dir.rot90() * (curl * (0.5 + t));
			let tint =
				mix(colors[i % 2], colors[2], fade).gamma_multiply((1. - t) * burst.strength);
			glint(
				&mut mesh,
				pos,
				tangent * (2.5 + 12. * fade),
				tangent.rot90() * (1. + 1.2 * length),
				tint,
			);
		}
	}
	mesh
}

fn record(painter: &Painter, art: Rect, phase: f32, colors: [Color32; 3], dark: bool) {
	let r = art.width() * 0.48;
	let center = art.center();
	painter.circle_filled(
		center,
		r,
		if dark {
			Color32::from_gray(12)
		} else {
			Color32::from_rgb(13, 13, 24)
		},
	);
	for band in [0.49, 0.56, 0.65, 0.73, 0.76, 0.81, 0.86, 0.95, 1.] {
		painter.circle_stroke(
			center,
			r * band,
			Stroke::new(1., Color32::from_white_alpha(45)),
		);
	}
	painter.circle_filled(center, r * 0.37, mix(colors[0], colors[1], 0.38));
	painter.circle_filled(
		center,
		r * 0.065,
		if dark {
			Color32::BLACK
		} else {
			Color32::from_rgb(25, 12, 54)
		},
	);
	painter.circle_filled(
		center + Vec2::angled(phase * 2.) * r * 0.22,
		r * 0.037,
		colors[2],
	);
}

// Registration marks and a small vector 333 imprint. No extra textures,
// fonts or timers. The marks move with the kick, independently of the sleeve.
fn imprint(painter: &Painter, art: Rect, bass: Band) {
	if art.width() < 80. {
		return;
	}
	let frame = art.expand(4. + bass.attack * 5.);
	let len = art.width() * 0.085;
	let red = Stroke::new(1.6, Color32::from_rgb(202, 36, 54));
	for (corner, x, y) in [
		(frame.left_top(), 1., 1.),
		(frame.left_bottom(), 1., -1.),
		(frame.right_top(), -1., 1.),
		(frame.right_bottom(), -1., -1.),
	] {
		painter.line_segment([corner, corner + vec2(x * len, 0.)], red);
		painter.line_segment([corner, corner + vec2(0., y * len)], red);
	}
	let u = (art.width() * 0.013).clamp(1.4, 4.);
	for i in [-1., 0., 1.] {
		let anchor = frame.center_bottom() + vec2((i * 3. - 1.) * u, 2. * u);
		for y in [0., 1.5, 3.] {
			painter.line_segment([anchor + vec2(0., y * u), anchor + vec2(2., y) * u], red);
		}
		painter.line_segment([anchor + vec2(2., 0.) * u, anchor + vec2(2., 3.) * u], red);
	}
}

fn pulsing_cover(art: Rect, bass: Band) -> Rect {
	art.expand(art.width() * (bass.level * 0.011 + bass.attack * 0.019))
}

pub(super) fn paint(ctx: &Context, rect: Rect, frame: super::Frame, cover: Option<TextureId>) {
	let background = super::background_painter(ctx, rect);
	let mut painter = background.clone();
	let layers = frame.layers;
	let response = &frame.pulse;
	let phase = (frame.phase + response.drive) % TAU;
	let art = sleeve(rect);
	let dark = frame.mode == model::studio::Motion::Pulse333;
	let tones = if dark {
		[Color32::from_rgb(141, 10, 28), Color32::from_gray(52)]
	} else {
		response.palette()
	};
	let colors = if dark {
		[
			Color32::from_rgb(191, 26, 44),
			Color32::from_rgb(120, 10, 25),
			Color32::from_rgb(202, 174, 176),
		]
	} else {
		[
			mix(tones[0], Color32::WHITE, 0.36),
			mix(tones[1], Color32::WHITE, 0.32),
			mix(mix(tones[0], tones[1], 0.45), Color32::WHITE, 0.76),
		]
	};
	if layers.background {
		painter.add(Shape::mesh(sky(
			rect,
			art,
			phase,
			tones,
			response.sub.level,
			dark,
		)));
	} else {
		let theme =
			crate::design::colors(ctx.theme() == egui::Theme::Dark, crate::design::variant());
		painter.rect_filled(rect, 0, theme.base.to_opaque());
	}
	painter.multiply_opacity(0.55 + 0.45 * frame.strength);
	if layers.ripples && response.rings[0].strength > 0. {
		painter.add(Shape::mesh(ripples(art, response, colors, layers.quality)));
	}
	if layers.waves {
		painter.add(Shape::mesh(waves(
			rect,
			phase,
			response,
			layers.quality,
			colors,
			dark,
		)));
	}
	if layers.particles {
		painter.add(Shape::mesh(particles(
			rect,
			art,
			phase,
			response,
			colors,
			layers.quality,
		)));
	}
	if layers.equalizer {
		painter.add(Shape::mesh(orbit(
			art,
			phase,
			response,
			colors,
			layers.quality,
			dark,
		)));
	}
	if layers.cover {
		let art = pulsing_cover(art, response.bass);
		if let Some(id) = cover {
			let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
			if dark {
				painter.add(
					egui::epaint::RectShape::filled(art, 1, Color32::from_gray(212))
						.with_texture(id, uv),
				);
				imprint(&painter, art, response.bass);
			} else {
				for i in [3., 2., 1.] {
					painter.rect_filled(
						art.expand(i * (4. + response.bass.attack * 3.)),
						15,
						colors[1].gamma_multiply(0.052),
					);
				}
				painter.add(
					egui::epaint::RectShape::filled(art, 10, Color32::WHITE).with_texture(id, uv),
				);
				painter.rect_stroke(
					art,
					10,
					Stroke::new(1.5, colors[2].gamma_multiply(0.6)),
					StrokeKind::Inside,
				);
			}
		} else {
			record(&painter, art, phase, colors, dark);
		}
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
		response.tick(Some(red), 1., None, 0.35);
		let before = response.palette();
		assert_ne!(before, DEFAULT);
		assert_ne!(before, red);
		response.tick(Some(blue), 0., None, 0.);
		assert_eq!(response.palette(), before);
		response.tick(Some(blue), 0., None, 1.);
		assert_eq!(response.palette(), blue);
		assert!(response.quiet());
		response.tick(None, 0., None, 1.);
		assert_eq!(response.palette(), DEFAULT);
	}

	#[test]
	fn waves_follow_meter_and_economy_reduces_geometry() {
		let rect = Rect::from_min_size(pos2(11., 20.), vec2(1600., 900.));
		let colors = [DEFAULT[0], DEFAULT[1], Color32::WHITE];
		let art = sleeve(rect);
		assert!(sky(rect, art, 0., DEFAULT, 1., false).is_valid());
		let silence = Response::default();
		let mut response = silence;
		response.tick(None, 1., None, 0.1);
		for dark in [false, true] {
			let quiet = waves(rect, 0., &silence, Quality::Balanced, colors, dark);
			let loud = waves(rect, 0., &response, Quality::Balanced, colors, dark);
			let eco = waves(rect, 0., &response, Quality::Economy, colors, dark);
			assert!(quiet.is_valid() && loud.is_valid() && eco.is_valid());
			assert!(loud.calc_bounds().height() > quiet.calc_bounds().height());
			assert!(eco.vertices.len() < loud.vertices.len() / 2);
			for quality in [Quality::Economy, Quality::Balanced, Quality::Ultra] {
				let idle = orbit(art, 0., &silence, colors, quality, dark);
				let meter = orbit(art, 0., &response, colors, quality, dark);
				assert!(
					meter.is_valid() && meter.calc_bounds().height() > idle.calc_bounds().height()
				);
				if quality == Quality::Economy {
					assert_eq!(meter.vertices.len(), idle.vertices.len());
				} else {
					assert!(meter.vertices.len() > idle.vertices.len());
				}
			}
		}
		for quality in [Quality::Economy, Quality::Balanced, Quality::Ultra] {
			assert!(ripples(art, &response, colors, quality).is_valid());
			assert!(particles(rect, art, 0., &response, colors, quality).is_valid());
		}
	}

	#[test]
	fn adaptive_response_lifts_quiet_music_but_rejects_noise_and_releases_peaks() {
		let mut band = Band::default();
		assert_eq!(band.tick(0.0003, 0.1), 0.);
		assert_eq!(band.level, 0.);
		assert!(band.tick(0.01, 0.1) > 0.22);
		assert!(band.level > 0.2);
		band.tick(3., 0.1);
		assert!(band.level <= 1.);
		let crest = band.crest;
		band.tick(0., 0.1);
		assert!(band.crest < crest && band.crest > band.level);
		band.tick(0., 1.);
		assert!(band.crest < 0.001);
	}

	#[test]
	fn kick_front_travels_then_fades_and_drive_freezes_without_focus() {
		let mut response = Response::default();
		response.tick(None, 0.35, None, 0.04);
		assert!(response.drive > 0.);
		let ring = response.rings[0];
		for dark in [false, true] {
			assert!(wave_front(0., ring, dark) > 0.9);
			assert_eq!(wave_front(0.23, ring, dark), 0.);
		}
		assert_ne!(wave_front(0.03, ring, false), wave_front(0.03, ring, true));
		response.tick(None, 0., None, LIFETIME * 0.25);
		for dark in [false, true] {
			let ring = response.rings[0];
			assert_eq!(wave_front(0., ring, dark), 0.);
			assert!((0.7..0.8).contains(&wave_front(0.23, ring, dark)));
		}
		let before = response.drive;
		response.reset_audio();
		response.tick(None, 0.93, None, 0.);
		assert!(response.quiet());
		assert_eq!(response.drive, before);
		assert_eq!(wave_front(0.23, response.rings[0], false), 0.);
	}

	#[test]
	fn independent_bands_drive_bloom_kicks_waves_and_treble_bursts() {
		let render = |s| {
			let mut r = Response::default();
			r.tick(None, 1., Some(s), 0.08);
			r
		};
		let idle = render(Spectrum::default());
		assert!(
			idle.quiet(),
			"a genuine silent reading must override a stale peak"
		);
		let sub = render(Spectrum {
			sub: 0.5,
			..Default::default()
		});
		assert!(sub.sub.level > 0.5 && sub.rings[0].strength == 0. && sub.sparks[0].strength == 0.);
		let kick = Spectrum {
			bass: 0.7,
			..Default::default()
		};
		let mut bass = render(kick);
		let art = Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(220.));
		assert!(pulsing_cover(art, bass.bass).width() > art.width());
		assert!(bass.rings[0].strength > 0. && bass.sparks[0].strength == 0.);
		for _ in 0..15 {
			bass.tick(None, 0., Some(kick), 0.08);
		}
		assert_eq!(
			bass.rings[0].strength, 0.,
			"a held note must not keep retriggering"
		);
		let mid = render(Spectrum {
			mid: 0.33,
			..Default::default()
		});
		assert!(mid.mid.level > 0.4 && mid.bass.level == 0. && mid.high.level == 0.);
		let mut treble = render(Spectrum {
			high: 0.2,
			..Default::default()
		});
		assert!(treble.sparks[0].strength > 0. && treble.rings[0].strength == 0.);
		treble.reset_audio();
		assert!(treble.quiet());
	}

	#[test]
	fn idle_slows_each_quality_and_bad_meter_values_do_not_poison_following_frames() {
		let mut response = Response::default();
		response.tick(
			None,
			f32::INFINITY,
			Some(Spectrum {
				sub: f32::NAN,
				bass: f32::INFINITY,
				mid: -1.,
				high: f32::NEG_INFINITY,
			}),
			0.05,
		);
		assert!(response.quiet());
		let mut active = response;
		active.tick(None, 0.55, None, 0.05);
		let mut last = u64::MAX;
		for quality in [Quality::Economy, Quality::Balanced, Quality::Ultra] {
			let layers = Layers {
				quality,
				..Default::default()
			};
			let interval = layers.interval(&active);
			assert!(interval < last && interval < layers.interval(&response));
			last = interval;
		}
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
