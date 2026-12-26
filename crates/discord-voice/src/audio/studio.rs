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

// Shared by the pitch, vibrato and echo presets. 16 KiB per capture worker.
const HISTORY: usize = 4096;
struct Delay {
	buffer: [f32; HISTORY],
	head: usize,
	phase: f32,
}
impl Default for Delay {
	fn default() -> Self {
		Self {
			buffer: [0.; HISTORY],
			head: 0,
			phase: 0.,
		}
	}
}
impl Delay {
	fn push(&mut self, sample: f32) {
		self.head = (self.head + 1) & (HISTORY - 1);
		self.buffer[self.head] = sample;
	}

	/// Fractional delay in samples, interpolated toward the next older sample.
	fn tap(&self, delay: f32) -> f32 {
		debug_assert!(delay >= 0. && delay < (HISTORY - 1) as f32);
		let whole = delay as usize;
		let i = self.head.wrapping_sub(whole) & (HISTORY - 1);
		let j = i.wrapping_sub(1) & (HISTORY - 1);
		self.buffer[i] + (self.buffer[j] - self.buffer[i]) * (delay - whole as f32)
	}

	/// Two read heads half a cycle apart. Each reads at the target rate and
	/// fades to zero before wrapping. The 30 ms window adds ~15 ms on average,
	/// keeping the number of samples per frame and the speaker's cadence intact.
	fn transpose(&mut self, sample: f32, ratio: f32) -> f32 {
		const WINDOW: f32 = 1440.;
		self.push(sample);
		self.phase += (1. - ratio) / WINDOW;
		if self.phase < 0. {
			self.phase += 1.;
		} else if self.phase >= 1. {
			self.phase -= 1.;
		}
		let other = if self.phase < 0.5 {
			self.phase + 0.5
		} else {
			self.phase - 0.5
		};
		let x = 1. - (2. * self.phase - 1.).abs();
		let weight = x * x * (3. - 2. * x);
		self.tap(self.phase * WINDOW) * weight + self.tap(other * WINDOW) * (1. - weight)
	}
}

#[derive(Default)]
pub(super) struct Processor {
	effect: Filter,
	phase: f32,
	carrier: f32,
	delay: Delay,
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
		let filter = if audible && mix != 0 {
			Filter::ALL.get(mode as usize).copied().unwrap_or_default()
		} else {
			Filter::Clean
		};
		if self.generation != generation {
			*self = Self {
				generation,
				..Self::default()
			};
		}
		// Clear history on a closed gate, bypass or preset change. Do this
		// once per transition, never repeatedly during silent frames.
		if filter != self.effect {
			self.effect = filter;
			self.low = 0.;
			self.high = 0.;
			self.hold = 0.;
			self.sample = 0;
			self.phase = 0.;
			self.carrier = 0.;
			self.delay = Delay::default();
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
		if filter != Filter::Clean {
			let wet = f32::from(mix) / 100.;
			for value in samples.iter_mut() {
				// Do not let a bad input sample poison the filters or their history.
				let dry = if value.is_finite() { *value } else { 0. };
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
					Filter::Chipmunk => {
						self.low += 0.68 * (dry - self.low);
						self.delay.transpose(self.low, 1.5)
					}
					Filter::Giant => {
						let deep = self.delay.transpose(dry, 2. / 3.);
						self.low += 0.33 * (deep - self.low);
						let v = 1.7 * self.low;
						v / (1. + v.abs())
					}
					Filter::Duck => {
						// A nasal 1.38 kHz band-pass (Q 1.8) above a higher voice.
						let raised = self.delay.transpose(dry, 1.26);
						let band = 0.047534 * raised + self.low;
						self.low = 1.873937 * band + self.high;
						self.high = -0.047534 * raised - 0.904933 * band;
						let v = 4.8 * band;
						0.32 * raised + 0.68 * v / (1. + v.abs())
					}
					Filter::Alien => {
						let hz = 126. + 98. * self.osc(4.5);
						dry * (0.2 + 0.8 * oscillator(&mut self.carrier, hz))
					}
					Filter::Ghost => {
						// Two moving reflections without feedback or an unbounded tail.
						self.delay.push(dry);
						let drift = 68. * self.osc(2.3);
						0.50 * dry
							+ 0.36 * self.delay.tap(1248. + drift)
							+ 0.26 * self.delay.tap(3696. - drift)
					}
					Filter::Jelly => {
						self.delay.push(dry);
						let wobble = 280. + 190. * self.osc(7.);
						self.delay.tap(wobble)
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
		oscillator(&mut self.phase, hz)
	}
}

fn oscillator(phase: &mut f32, hz: f32) -> f32 {
	use std::f32::consts::TAU;
	*phase += TAU * hz / 48000.;
	if *phase >= TAU {
		*phase -= TAU;
	}
	phase.sin()
}

#[cfg(test)]
mod tests {
	use super::*;
	fn controls(filter: Filter) -> Controls {
		let c = Controls::default();
		c.select(Preferences {
			filter,
			mix: 100,
			..Default::default()
		});
		c
	}

	#[test]
	fn filter_discriminants_round_trip_through_the_audio_controls() {
		for filter in Filter::ALL {
			let mut processor = Processor::default();
			processor.process(&mut [0.1; 960], &controls(filter), 1, true);
			assert_eq!(processor.effect, filter);
		}
	}

	#[test]
	fn pitch_moves_in_the_expected_direction_at_constant_frame_rate() {
		use std::f32::consts::TAU;
		for (filter, target) in [
			(Filter::Chipmunk, 300),
			(Filter::Giant, 133),
			(Filter::Duck, 252),
		] {
			let mut processor = Processor::default();
			let c = controls(filter);
			let mut previous = 0.;
			let mut rising = 0i32;
			// A 200 Hz tone spans exactly four periods in each 20 ms frame.
			let tone = std::array::from_fn::<_, 960, _>(|i| 0.35 * (i as f32 * TAU / 240.).sin());
			for frame in 0..53 {
				let mut samples = tone;
				assert!(processor.process(&mut samples, &c, 1, true));
				for value in samples {
					if frame >= 3 && value > 0. && previous <= 0. {
						rising += 1;
					}
					previous = value;
				}
			}
			assert!(
				(rising - target).abs() <= 2,
				"{filter:?} produced {rising} Hz"
			);
		}
	}

	#[test]
	fn delay_history_cannot_cross_gate_bypass_generation_or_preset_boundaries() {
		let ghost = controls(Filter::Ghost);
		for reset in 0..4 {
			let mut processor = Processor::default();
			processor.process(&mut [0.8; 960], &ghost, 10, true);
			assert!(processor.delay.buffer.contains(&0.8));
			let mut quiet = [0.; 960];
			let mut generation = 10;
			match reset {
				0 => assert!(!processor.process(&mut quiet, &ghost, generation, false)),
				1 => {
					let bypass = Controls::default();
					bypass.select(Preferences {
						filter: Filter::Ghost,
						mix: 0,
						..Default::default()
					});
					processor.process(&mut quiet, &bypass, generation, true);
				}
				2 => {
					generation += 1;
					processor.process(&mut quiet, &ghost, generation, true);
				}
				_ => {
					processor.process(&mut quiet, &controls(Filter::Giant), generation, true);
				}
			}
			assert!(processor.delay.buffer.iter().all(|&v| v == 0.));
			for _ in 0..6 {
				assert!(quiet.iter().all(|&v| v == 0.));
				processor.process(&mut quiet, &ghost, generation, true);
			}
		}
	}

	#[test]
	fn new_filters_stay_finite_and_keep_phase_across_uneven_blocks() {
		let source: Vec<f32> = (0..11400)
			.map(|i| match i {
				311 => f32::NAN,
				877 => f32::INFINITY,
				_ => 1.4 * (i as f32 * 0.032).sin(),
			})
			.collect();
		for filter in [
			Filter::Chipmunk,
			Filter::Giant,
			Filter::Duck,
			Filter::Alien,
			Filter::Ghost,
			Filter::Jelly,
		] {
			let c = controls(filter);
			let mut output = source.clone();
			Processor::default().process(&mut output, &c, 1, true);
			let mut chunked = source.clone();
			let mut processor = Processor::default();
			for frame in chunked.chunks_mut(173) {
				processor.process(frame, &c, 1, true);
			}
			assert!(output.iter().all(|s| s.abs() <= 1.));
			assert!(output[10000..].iter().any(|s| s.abs() > 0.05));
			assert_eq!(output, chunked, "{filter:?}");
		}
	}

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
