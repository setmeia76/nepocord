//! Device-local presentation and sound choices. No microphone audio or presence content is saved.
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
	#[default]
	Off,
	Aurora,
	Sunset,
	Prism,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoundPack {
	#[default]
	Original,
	Glass,
	Arcade,
	Soft,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Filter {
	#[default]
	Clean,
	Robot,
	Radio,
	Tremolo,
	Crystal,
	LoFi,
}
impl Filter {
	pub const ALL: [Self; 6] = [
		Self::Clean,
		Self::Robot,
		Self::Radio,
		Self::Tremolo,
		Self::Crystal,
		Self::LoFi,
	];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
	pub motion: Motion,
	pub intensity: u8,
	pub period: u8,
	pub economy: bool,
	pub filter: Filter,
	pub mix: u8,
	pub pack: SoundPack,
	pub pad_volume: u8,
}
impl Default for Preferences {
	fn default() -> Self {
		Self {
			motion: Motion::Off,
			intensity: 45,
			period: 16,
			economy: true,
			filter: Filter::Clean,
			mix: 65,
			pack: SoundPack::Original,
			pad_volume: 45,
		}
	}
}
impl Preferences {
	pub fn valid(self) -> bool {
		self.intensity <= 100
			&& (4..=60).contains(&self.period)
			&& self.mix <= 100
			&& self.pad_volume <= 100
	}
}

/// One brief synthesized clip. Uses the same timeline for local playback and call transmission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad {
	Chime,
	Level,
	Bounce,
	Drum,
	Question,
	Spark,
}
impl Pad {
	pub const ALL: [Self; 6] = [
		Self::Chime,
		Self::Level,
		Self::Bounce,
		Self::Drum,
		Self::Question,
		Self::Spark,
	];
	pub fn notes(self) -> [f32; 4] {
		match self {
			Self::Chime => [659., 988., 1318., 0.],
			Self::Level => [523., 659., 784., 1047.],
			Self::Bounce => [330., 196., 330., 196.],
			Self::Drum => [164., 110., 82., 55.],
			Self::Question => [440., 0., 523., 659.],
			Self::Spark => [1175., 1568., 1318., 1760.],
		}
	}
}

pub fn tone(pack: SoundPack, notes: [f32; 4], index: usize, rate: usize) -> f32 {
	use std::f32::consts::TAU;
	let length = rate / 8;
	if length == 0 {
		return 0.;
	}
	let Some(&freq) = notes.get(index / length) else {
		return 0.;
	};
	if freq == 0. {
		return 0.;
	}
	let t = (index % length) as f32 / length as f32;
	let phase = TAU * freq * (index % length) as f32 / rate as f32;
	let envelope = (t * 24.).min(1.) * (1. - t).powi(2);
	let wave = match pack {
		SoundPack::Arcade => {
			if phase.sin() >= 0. {
				0.50
			} else {
				-0.50
			}
		}
		SoundPack::Glass => 0.76 * phase.sin() + 0.24 * (phase * 2.01).sin(),
		SoundPack::Soft => (phase * 0.5).sin() * 0.75,
		SoundPack::Original => phase.sin(),
	};
	wave * envelope * 0.40
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn legacy_and_bounds() {
		let mut p = Preferences::default();
		assert!(p.valid());
		p.period = 0;
		assert!(!p.valid());
		p.period = 60;
		p.mix = 101;
		assert!(!p.valid());
	}
	#[test]
	fn clips_are_finite_bounded_and_stop() {
		for pad in Pad::ALL {
			for pack in [
				SoundPack::Original,
				SoundPack::Arcade,
				SoundPack::Glass,
				SoundPack::Soft,
			] {
				let samples = (0..24000)
					.map(|i| tone(pack, pad.notes(), i, 48000))
					.collect::<Vec<_>>();
				assert!(samples.iter().all(|v| v.abs() <= 0.401));
				assert!(samples.iter().any(|v| v.abs() > 0.1));
				assert_eq!(tone(pack, pad.notes(), 24000, 48000), 0.);
			}
		}
	}
}
