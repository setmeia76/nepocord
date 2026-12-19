//! Stateless configuration and a single bounded effect chain per 48 kHz capture worker.
//! No allocation, IO, device callbacks or new threads. Never retain audio across gate changes.
use model::studio::{Filter, Pad, Preferences, SoundPack, tone};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(super) struct Controls {
	settings: AtomicU64,
	command: AtomicU64,
}
impl Controls {
	pub(super) fn select(&self, p: Preferences) {
		let bytes = [
			p.filter as u8,
			p.mix.min(100),
			p.pad_volume.min(100),
			0,
			0,
			0,
			0,
			0,
		];
		self.settings
			.store(u64::from_le_bytes(bytes), Ordering::Relaxed);
	}
	pub(super) fn play(&self, pad: Pad, generation: u64) {
		self.command
			.store((generation << 8) | (pad as u64 + 1), Ordering::Release);
	}
	pub(super) fn cancel(&self) {
		self.command.store(0, Ordering::Release);
	}
}

#[derive(Default)]
pub(super) struct Processor {
	effect: Filter,
	phase: f32,
	low: f32,
	high: f32,
	hold: f32,
	sample: u8,
	clip: Option<(Pad, usize, Option<std::sync::Arc<model::studio::LocalClip>>)>,
	generation: u64,
}
impl Processor {
	pub(super) fn process(
		&mut self,
		samples: &mut [f32],
		controls: &Controls,
		generation: u64,
		audible: bool,
	) -> bool {
		let [mode, mix, volume, ..] = controls.settings.load(Ordering::Relaxed).to_le_bytes();
		let filter = Filter::ALL.get(mode as usize).copied().unwrap_or_default();
		if self.generation != generation {
			*self = Self {
				generation,
				..Self::default()
			};
		}
		if filter != self.effect || !audible || mix == 0 {
			self.effect = filter;
			self.low = 0.;
			self.high = 0.;
			self.hold = 0.;
			self.sample = 0;
			self.phase = 0.;
		}
		let request = controls.command.swap(0, Ordering::AcqRel);
		if request != 0
			&& request >> 8 == generation
			&& let Some(pad) = Pad::decode(((request & 255) as usize).wrapping_sub(1))
		{
			self.clip = match pad.slot() {
				Some(slot) => model::studio::audio(slot).map(|clip| (pad, 0, Some(clip))),
				None => Some((pad, 0, None)),
			};
		}
		if volume == 0 {
			self.clip = None;
		}
		if audible && filter != Filter::Clean && mix != 0 {
			let wet = f32::from(mix) / 100.;
			for value in samples.iter_mut() {
				let dry = *value;
				let transformed = match filter {
					Filter::Clean => dry,
					Filter::Robot => dry * self.osc(73.0),
					Filter::Radio => {
						// A 300 Hz high-pass followed by a 3 kHz low-pass and soft saturation.
						self.low += 0.0385 * (dry - self.low);
						self.high += 0.325 * (dry - self.low - self.high);
						let v = self.high * 3.5;
						v / (1. + v.abs())
					}
					Filter::Tremolo => dry * (0.60 + 0.40 * self.osc(6.)),
					Filter::Crystal => dry * (0.40 + 0.60 * self.osc(410.)),
					Filter::LoFi => {
						if self.sample == 0 {
							self.hold = (dry * 64.).round() / 64.;
						}
						self.sample = (self.sample + 1) % 6;
						self.hold
					}
				};
				*value = (dry + (transformed - dry) * wet).clamp(-1., 1.);
			}
		}
		let Some((pad, mut offset, custom)) = self.clip.take() else {
			return audible;
		};
		let gain = f32::from(volume) / 100.;
		for sample in samples {
			let mic = if audible { *sample } else { 0. };
			*sample = (mic
				+ gain
					* custom.as_ref().map_or_else(
						|| tone(SoundPack::Original, pad.notes(), offset, 48000),
						|c| c.sample(offset),
					))
			.clamp(-1., 1.);
			offset += 1;
		}
		let length = custom.as_ref().map_or(24000, |c| c.pcm.len());
		self.clip = (offset < length).then_some((pad, offset, custom));
		true
	}
	fn osc(&mut self, hz: f32) -> f32 {
		use std::f32::consts::TAU;
		self.phase += TAU * hz / 48000.;
		if self.phase >= TAU {
			self.phase -= TAU;
		}
		self.phase.sin()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn dry_is_bit_exact_and_every_effect_is_bounded() {
		let mut fx = Processor::default();
		let c = Controls::default();
		let source = std::array::from_fn::<_, 960, _>(|i| (i as f32 * 0.071).sin());
		for filter in Filter::ALL {
			for mix in [0, 65, 100] {
				c.select(Preferences {
					filter,
					mix,
					..Default::default()
				});
				let mut frame = source;
				assert!(fx.process(&mut frame, &c, 1, true));
				assert_eq!(frame == source, filter == Filter::Clean || mix == 0);
				assert!(frame.iter().all(|s| s.abs() <= 1.));
			}
		}
	}
	#[test]
	fn imported_audio_obeys_gate_and_volume() {
		use model::studio::{LocalClip, set_audio};
		set_audio(
			0,
			Some(LocalClip {
				name: "sample".into(),
				pcm: vec![16384; 2500].into_boxed_slice(),
			}),
		);
		let mut fx = Processor::default();
		let c = Controls::default();
		c.select(Preferences {
			pad_volume: 50,
			..Default::default()
		});
		let mut frame = [0.9; 960];
		c.play(Pad::One, 4);
		assert!(fx.process(&mut frame, &c, 4, false));
		assert!(frame.iter().all(|s| *s == 0.25));
		assert!(!fx.process(&mut frame, &c, 5, false));
		set_audio(0, None);
		c.play(Pad::One, 5);
		assert!(!fx.process(&mut frame, &c, 5, false));
	}
	#[test]
	fn a_pad_cannot_open_the_microphone_or_resume_after_mute() {
		let mut fx = Processor::default();
		let c = Controls::default();
		c.select(Preferences::default());
		c.play(Pad::Chime, 4);
		let mut frame = [0.95; 960];
		assert!(fx.process(&mut frame, &c, 4, false));
		assert!(frame.iter().all(|s| s.abs() < 0.2));
		assert!(!fx.process(&mut frame, &c, 5, false));
		c.play(Pad::Chime, 5);
		assert!(!fx.process(&mut frame, &c, 6, false));
		c.play(Pad::Spark, 6);
		for _ in 0..25 {
			assert!(fx.process(&mut frame, &c, 6, false));
		}
		assert!(!fx.process(&mut frame, &c, 6, false));
	}
}
