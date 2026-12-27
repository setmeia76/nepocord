//! Device-local presentation and sound choices. No microphone audio or presence content is saved.
use serde::{Deserialize, Serialize};

mod speech;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpeechEffect {
	#[default]
	Off,
	Fire,
	Electric,
	Orbit,
	Hearts,
	Sakura,
	Crystal,
	Equalizer,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpeechStyle {
	Pixel,
	#[default]
	Hd,
	Minimal,
	Neon,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechLook {
	pub effect: SpeechEffect,
	pub style: SpeechStyle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
	#[default]
	Economy,
	Balanced,
	Ultra,
}

/// Instantaneous, normalized levels only. No audio data is serialized.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Spectrum {
	pub sub: f32,
	pub bass: f32,
	pub mid: f32,
	pub high: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProfileLook {
	pub first: u32,
	pub last: u32,
	pub badge: bool,
}

pub const OVERLAY_SCALE: std::ops::RangeInclusive<u16> = 75..=200;
pub const OVERLAY_OPACITY: std::ops::RangeInclusive<u8> = 40..=100;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OverlayCorner {
	#[default]
	TopLeft,
	TopRight,
	BottomLeft,
	BottomRight,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
	#[default]
	// Retired gradients should not invalidate the rest of a saved profile.
	#[serde(alias = "Aurora", alias = "Sunset", alias = "Prism")]
	Off,
	Dio,
	Signalis,
	Giorno,
	Meimei,
	Pulse,
	MoonTide,
	PolarSky,
	NeonHorizon,
	Pulse333,
	Sakura,
	NightTrain,
	SolarEclipse,
}
impl Motion {
	pub fn is_illustrated(self) -> bool {
		matches!(self, Self::Sakura | Self::NightTrain | Self::SolarEclipse)
	}

	pub fn is_pulse(self) -> bool {
		matches!(self, Self::Pulse | Self::Pulse333)
	}
	pub fn is_clip(self) -> bool {
		matches!(self, Self::Signalis | Self::Giorno | Self::Meimei)
	}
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
	Chipmunk,
	Giant,
	Duck,
	Alien,
	Ghost,
	Jelly,
}
impl Filter {
	/// In discriminant order, matching the audio worker's atomic settings.
	pub const ALL: [Self; 12] = [
		Self::Clean,
		Self::Robot,
		Self::Radio,
		Self::Tremolo,
		Self::Crystal,
		Self::LoFi,
		Self::Chipmunk,
		Self::Giant,
		Self::Duck,
		Self::Alien,
		Self::Ghost,
		Self::Jelly,
	];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
	pub high_contrast: bool,
	pub reduce_motion: bool,
	pub local_apps: bool,
	pub battery_indicator: bool,
	/// Local game overlay. Independent of sharing game activity with Discord.
	pub game_overlay: bool,
	pub pulse_equalizer: bool,
	pub pulse_particles: bool,
	pub pulse_ripples: bool,
	pub pulse_waves: bool,
	pub pulse_cover: bool,
	pub pulse_background: bool,
	pub pulse_system_audio: bool,
	pub ultra: bool,
	pub overlay_scale: u16,
	pub speech_style: SpeechStyle,
	pub speech_effect: SpeechEffect,
	pub show_speech_effects: bool,
	pub show_shared_profiles: bool,
	pub personal_badge: bool,
	pub personal_colors: [u32; 2],
	/// These preferences only apply to the authenticated account with a local activation.
	pub personal_media: bool,
	pub personal_style: u8,
	pub personal_size: u8,
	pub personal_captions: bool,
	pub overlay_corner: OverlayCorner,
	pub overlay_speakers_only: bool,
	pub overlay_opacity: u8,
	pub motion: Motion,
	pub time_stop: bool,
	pub stop_seconds: u8,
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
			high_contrast: false,
			reduce_motion: false,
			local_apps: true,
			battery_indicator: true,
			game_overlay: false,
			pulse_equalizer: true,
			pulse_particles: true,
			pulse_ripples: true,
			pulse_waves: true,
			pulse_cover: true,
			pulse_background: true,
			pulse_system_audio: false,
			ultra: false,
			overlay_scale: 125,
			speech_style: SpeechStyle::Hd,
			speech_effect: SpeechEffect::Off,
			show_speech_effects: true,
			show_shared_profiles: true,
			personal_badge: true,
			personal_colors: [0x9765ff, 0xff5eae],
			personal_media: true,
			personal_style: 1,
			personal_size: 128,
			personal_captions: true,
			overlay_corner: OverlayCorner::default(),
			overlay_speakers_only: false,
			overlay_opacity: 90,
			motion: Motion::Off,
			time_stop: true,
			stop_seconds: 5,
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
	pub fn pulse_enabled(self) -> bool {
		self.pulse_background
			|| self.pulse_cover
			|| self.pulse_waves
			|| self.pulse_ripples
			|| self.pulse_particles
			|| self.pulse_equalizer
	}
	/// Preserve the existing economy flag when loading a pre-0.3.7 settings file.
	pub fn quality(self) -> Quality {
		if self.economy {
			Quality::Economy
		} else if self.ultra {
			Quality::Ultra
		} else {
			Quality::Balanced
		}
	}
	pub fn set_quality(&mut self, quality: Quality) {
		self.economy = quality == Quality::Economy;
		self.ultra = quality == Quality::Ultra;
	}
	pub fn speech_look(self) -> SpeechLook {
		SpeechLook {
			effect: self.speech_effect,
			style: self.speech_style,
		}
	}
	pub fn profile_look(self) -> Option<ProfileLook> {
		let [first, last] = match self.personal_style {
			1 => [0x9765ff, 0xff5eae],
			2 => [0x4785ff, 0x22e1e8],
			3 => [0xffca46, 0xff7538],
			4 => [0x31d7a8, 0xb7f03b],
			5 => [0xff5067, 0x9122fc],
			6 => [0xa6b5ce, 0x586786],
			7 => self.personal_colors,
			_ => return None,
		};
		Some(ProfileLook {
			first,
			last,
			badge: self.personal_badge,
		})
	}

	pub fn valid(self) -> bool {
		self.personal_style <= 7
			&& self.personal_colors.iter().all(|color| *color <= 0xffffff)
			&& matches!(self.personal_size, 48 | 80 | 128)
			&& OVERLAY_SCALE.contains(&self.overlay_scale)
			&& OVERLAY_OPACITY.contains(&self.overlay_opacity)
			&& (1..=15).contains(&self.stop_seconds)
			&& self.intensity <= 100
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
	One,
	Two,
	Three,
	Four,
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
	pub const IMPORTED: [Self; 4] = [Self::One, Self::Two, Self::Three, Self::Four];
	pub fn slot(self) -> Option<usize> {
		Self::IMPORTED.iter().position(|p| *p == self)
	}
	pub fn decode(index: usize) -> Option<Self> {
		Self::ALL.into_iter().chain(Self::IMPORTED).nth(index)
	}
	pub fn notes(self) -> [f32; 4] {
		match self {
			Self::Chime => [659., 988., 1318., 0.],
			Self::Level => [523., 659., 784., 1047.],
			Self::Bounce => [330., 196., 330., 196.],
			Self::Drum => [164., 110., 82., 55.],
			Self::Question => [440., 0., 523., 659.],
			Self::Spark => [1175., 1568., 1318., 1760.],
			Self::One | Self::Two | Self::Three | Self::Four => [0.; 4],
		}
	}
}

/// Four call pads and four local cues. Import and IO are desktop responsibilities.
pub const SLOTS: usize = 8;
pub const MAX_AUDIO: usize = 4 * 48000;
pub struct LocalClip {
	pub name: String,
	pub pcm: Box<[i16]>,
}
impl LocalClip {
	pub fn sample(&self, index: usize) -> f32 {
		self.pcm.get(index).copied().unwrap_or(0) as f32 / 32768.
	}
}
use std::sync::{Arc, RwLock};
static AUDIO: RwLock<[Option<Arc<LocalClip>>; SLOTS]> = RwLock::new([const { None }; SLOTS]);
pub fn set_audio(slot: usize, clip: Option<LocalClip>) {
	if let Some(dest) = AUDIO
		.write()
		.unwrap_or_else(|e| e.into_inner())
		.get_mut(slot)
	{
		*dest = clip.map(Arc::new);
	}
}
pub fn audio(slot: usize) -> Option<Arc<LocalClip>> {
	AUDIO.try_read().ok()?.get(slot)?.clone()
}
pub fn cue_slot(sound: crate::notification_preferences::Sound) -> Option<usize> {
	use crate::notification_preferences::Sound;
	match sound {
		Sound::UserJoin => Some(4),
		Sound::UserLeave => Some(5),
		Sound::Mute => Some(6),
		Sound::IncomingRing => Some(7),
		_ => None,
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

/// One recent local sample. Neither hardware identifiers nor file paths cross the UI boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryReading {
	pub name: String,
	pub percent: u8,
	pub charging: bool,
	pub minutes: u8,
}
