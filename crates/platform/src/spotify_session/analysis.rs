//! Streaming four-band meter. No PCM history or spectrum-sized allocations.
//! Both channels contribute power independently, including out-of-phase bass.
use model::studio::Spectrum;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

pub(super) const RATE: u32 = 48_000;

// Second-order Butterworth sections. Double precision keeps the sub-bass
// crossover stable without the cost and latency of buffering an FFT window.
#[derive(Clone, Copy)]
struct Filter {
	b0: f64,
	b1: f64,
	a1: f64,
	a2: f64,
}

impl Filter {
	fn new(hz: f64, high: bool) -> Self {
		let angle = 2. * PI * hz / f64::from(RATE);
		let (sin, cos) = angle.sin_cos();
		let alpha = sin * FRAC_1_SQRT_2;
		let norm = 1. / (1. + alpha);
		let b0 = 0.5 * (if high { 1. + cos } else { 1. - cos }) * norm;
		Self {
			b0,
			b1: if high { -2. * b0 } else { 2. * b0 },
			a1: -2. * cos * norm,
			a2: (1. - alpha) * norm,
		}
	}

	#[inline]
	fn apply(self, state: &mut [f64; 2], x: f64) -> f64 {
		let y = self.b0 * x + state[0];
		state[0] = self.b1 * x - self.a1 * y + state[1];
		state[1] = self.b0 * x - self.a2 * y;
		y
	}
}

pub(super) struct Analyzer {
	sections: [Filter; 7],
	delay: [[[f64; 2]; 7]; 2],
}

impl Default for Analyzer {
	fn default() -> Self {
		Self {
			sections: [
				Filter::new(17., true),
				Filter::new(68., false),
				Filter::new(68., true),
				Filter::new(250., false),
				Filter::new(250., true),
				Filter::new(3000., false),
				Filter::new(3000., true),
			],
			delay: Default::default(),
		}
	}
}

#[derive(Default)]
pub(super) struct Block {
	energy: [f64; 4],
	samples: usize,
	peak: f32,
}

impl Block {
	pub(super) fn levels(self) -> (f32, Spectrum) {
		let [sub, bass, mid, high] = self
			.energy
			.map(|e| ((2. * e / self.samples.max(1) as f64).sqrt() as f32).min(1.));
		(
			self.peak,
			Spectrum {
				sub,
				bass,
				mid,
				high,
			},
		)
	}
}

impl Analyzer {
	pub(super) fn reset(&mut self) {
		self.delay = Default::default();
	}

	pub(super) fn consume(&mut self, bytes: &[u8], block: &mut Block) {
		let f = &self.sections;
		for frame in bytes.chunks_exact(4) {
			for (s, pcm) in self.delay.iter_mut().zip(frame.chunks_exact(2)) {
				let x = f64::from(i16::from_le_bytes([pcm[0], pcm[1]])) / 32768.;
				block.peak = block.peak.max(x.abs() as f32);
				let clean = f[0].apply(&mut s[0], x);
				let sub = f[1].apply(&mut s[1], clean);
				let lo = f[2].apply(&mut s[2], clean);
				let bass = f[3].apply(&mut s[3], lo);
				let hi = f[4].apply(&mut s[4], lo);
				let mid = f[5].apply(&mut s[5], hi);
				let high = f[6].apply(&mut s[6], hi);
				for (sum, value) in block.energy.iter_mut().zip([sub, bass, mid, high]) {
					*sum += value * value;
				}
				block.samples += 1;
			}
		}
		// Prevent denormals on long runs of digital silence.
		for value in self.delay.iter_mut().flatten().flatten() {
			if value.abs() < 1e-18 {
				*value = 0.;
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn isolated_tones_light_the_correct_band_even_with_inverted_stereo() {
		for (index, hz) in [38., 125., 1000., 7600.].into_iter().enumerate() {
			let mut analyzer = Analyzer::default();
			let mut block = Block::default();
			let mut frame = [0; 4];
			for i in 0..RATE / 4 {
				let x = (24576. * (2. * PI * hz * f64::from(i) / f64::from(RATE)).sin()) as i16;
				frame[..2].copy_from_slice(&x.to_le_bytes());
				frame[2..].copy_from_slice(&(-x).to_le_bytes());
				analyzer.consume(&frame, &mut block);
			}
			let (peak, b) = block.levels();
			assert!((0.74..=0.75).contains(&peak));
			for (i, level) in [b.sub, b.bass, b.mid, b.high].into_iter().enumerate() {
				if i == index {
					assert!(level > 0.6, "{hz}: {b:?}");
				} else {
					assert!(level < 0.31, "{hz}: {b:?}");
				}
			}
		}
	}

	#[test]
	fn dropped_packets_and_pauses_do_not_replay_audio() {
		let mut analyzer = Analyzer::default();
		analyzer.consume(&[127; 160], &mut Block::default());
		analyzer.reset();
		let mut block = Block::default();
		analyzer.consume(&[0; 256], &mut block);
		assert_eq!(block.levels(), (0., Spectrum::default()));
		assert_eq!(Block::default().levels(), (0., Spectrum::default()));
	}
}
