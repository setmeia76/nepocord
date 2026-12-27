//! Explicit, human-visible status suffix for compatible clients. No network client,
//! free-form URLs, credentials, executable content, or changes to Discord privileges.
use crate::{State, auth::AuthState};
use model::{
	Id,
	studio::{ProfileLook, SpeechEffect as Fx, SpeechLook, SpeechStyle},
};
use sha2::{Digest, Sha256};

const PREFIX: &str = "[Nepo:";
const PUBLIC_LOOK: [u8; 32] = [
	225, 224, 148, 55, 75, 207, 16, 223, 123, 146, 212, 161, 93, 96, 85, 145, 209, 11, 88, 36, 147,
	118, 121, 154, 88, 90, 156, 194, 91, 9, 69, 95,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Showcase {
	pub speech: SpeechLook,
	pub profile: Option<ProfileLook>,
}
fn name(fx: Fx) -> &'static str {
	match fx {
		Fx::Off => "Perfil",
		Fx::Fire => "Fogo",
		Fx::Electric => "Raio",
		Fx::Orbit => "Orbita",
		Fx::Hearts => "Amor",
		Fx::Sakura => "Sakura",
		Fx::Crystal => "Cristal",
		Fx::Equalizer => "EQ",
	}
}

fn display_commitment(id: Id, code: u64) -> [u8; 32] {
	Sha256::new()
		.chain_update(b"Nepocord public look v1\0")
		.chain_update(id.0.to_le_bytes())
		.chain_update(code.to_le_bytes())
		.finalize()
		.into()
}

type Marker<'a> = (&'a str, SpeechLook, Option<(ProfileLook, u64)>);
fn suffix(text: &str) -> Option<Marker<'_>> {
	if text.len() > 512 {
		return None;
	}
	let (prior, tail) = text.strip_suffix(']')?.rsplit_once(PREFIX)?;
	let prior = if prior.is_empty() {
		prior
	} else {
		prior.strip_suffix(' ')?
	};
	let (tag, profile) = match tail.split_once(':') {
		Some((tag, params)) => {
			if params.len() != 29 || !params.bytes().all(|c| c.is_ascii_hexdigit()) {
				return None;
			}
			let value = u64::from_str_radix(&params[..13], 16).ok()?;
			if value >> 48 > 1 {
				return None;
			}
			let look = ProfileLook {
				first: ((value >> 24) & 0xffffff) as u32,
				last: (value & 0xffffff) as u32,
				badge: value >> 48 == 1,
			};
			(
				tag,
				Some((look, u64::from_str_radix(&params[13..], 16).ok()?)),
			)
		}
		None => (tail, None),
	};
	// Original v0.3.6 markers keep the smooth rendering and still round-trip.
	let (tag, style) = match tag.split_once('.') {
		None => (tag, SpeechStyle::Hd),
		Some((name, "Pixel")) => (name, SpeechStyle::Pixel),
		Some((name, "Mini")) => (name, SpeechStyle::Minimal),
		Some((name, "Neon")) => (name, SpeechStyle::Neon),
		_ => return None,
	};
	let effect = [
		Fx::Off,
		Fx::Fire,
		Fx::Electric,
		Fx::Orbit,
		Fx::Hearts,
		Fx::Sakura,
		Fx::Crystal,
		Fx::Equalizer,
	]
	.into_iter()
	.find(|fx| name(*fx) == tag)?;
	if effect == Fx::Off && (profile.is_none() || style != SpeechStyle::Hd) {
		return None;
	}
	Some((prior, SpeechLook { effect, style }, profile))
}
fn decoded(text: &str, user: Id, expected: &[u8; 32]) -> Option<Showcase> {
	let (_, speech, data) = suffix(text)?;
	let profile =
		data.and_then(|(look, code)| (display_commitment(user, code) == *expected).then_some(look));
	Some(Showcase { speech, profile })
}
/// Returns the user's existing text verbatim, unless the final token is a well-formed marker.
pub fn without_tag(text: &str) -> &str {
	suffix(text).map_or(text, |(prior, ..)| prior)
}
/// Only the known effect/style pair crosses the voice event queue.
pub fn speech_marker(text: &str) -> Option<SpeechLook> {
	let (_, look, _) = suffix(text)?;
	(look.effect != Fx::Off).then_some(look)
}
/// Composition never truncates the user's text. The caller must check the Discord
/// character and byte limits on the complete preview before letting the user apply it.
fn compose(text: &str, speech: SpeechLook, profile: Option<(ProfileLook, u64)>) -> String {
	let fx = speech.effect;
	let mut out = without_tag(text).to_owned();
	if fx == Fx::Off && profile.is_none() {
		return out;
	}
	if !out.is_empty() {
		out.push(' ');
	}
	out.push_str(PREFIX);
	out.push_str(name(fx));
	if fx != Fx::Off {
		out.push_str(match speech.style {
			SpeechStyle::Pixel => ".Pixel",
			SpeechStyle::Minimal => ".Mini",
			SpeechStyle::Neon => ".Neon",
			SpeechStyle::Hd => "",
		});
	}
	if let Some((look, code)) = profile {
		use std::fmt::Write;
		let _ = write!(
			out,
			":{}{:06x}{:06x}{:016x}",
			u8::from(look.badge),
			look.first,
			look.last,
			code
		);
	}
	out.push(']');
	out
}
impl State {
	pub fn showcase_preview(&self, text: &str, effect: Fx, profile: Option<ProfileLook>) -> String {
		self.styled_preview(
			text,
			SpeechLook {
				effect,
				..Default::default()
			},
			profile,
		)
	}
	pub fn styled_preview(
		&self,
		text: &str,
		speech: SpeechLook,
		profile: Option<ProfileLook>,
	) -> String {
		let verified = profile.and_then(|look| self.public_style_code().map(|code| (look, code)));
		compose(text, speech, verified)
	}

	/// Restrict decoration to a live, visible presence of the actual author.
	pub fn shared_look(
		&self,
		user: Id,
		status: Option<&str>,
		text: Option<&str>,
	) -> Option<ProfileLook> {
		if !self.gateway_connected
			|| self.auth != AuthState::Authenticated
			|| self.demo
			|| !matches!(status, Some("online" | "idle" | "dnd"))
			|| self.user.as_ref().is_none_or(|me| me.id == user)
			|| self.user_blocked(user) == Some(true)
			|| self.user_ignored(user) == Some(true)
		{
			return None;
		}
		decoded(text?, user, &PUBLIC_LOOK)?.profile
	}

	pub fn speech_effect(&self, user: Id, prefs: &model::studio::Preferences) -> Fx {
		self.speech_look(user, prefs).effect
	}
	pub fn speech_look(&self, user: Id, prefs: &model::studio::Preferences) -> SpeechLook {
		if prefs.high_contrast
			|| prefs.reduce_motion
			|| !prefs.show_speech_effects
			|| self.auth != AuthState::Authenticated
			|| self.demo
		{
			return SpeechLook::default();
		}
		if self.user.as_ref().is_some_and(|me| me.id == user) {
			return prefs.speech_look();
		}
		if !self.gateway_connected
			|| self.user_blocked(user) == Some(true)
			|| self.user_ignored(user) == Some(true)
		{
			return SpeechLook::default();
		}
		let read = |status: Option<&str>, text: Option<&str>| {
			if matches!(status, Some("online" | "idle" | "dnd")) {
				text.and_then(speech_marker).unwrap_or_default()
			} else {
				SpeechLook::default()
			}
		};
		// A startup snapshot can still be on screen before this user's first live event.
		if !self.saved_presences.contains(&user)
			&& let Some(p) = self.presence_for(user)
		{
			return read(p.status.as_deref(), p.custom_status.as_deref());
		}
		if let Some(call) = &self.voice.active
			&& let Some(guild) = call.guild
			&& self.can_view(call.channel)
			&& call.participants.iter().any(|p| p.user == user)
		{
			if let Some(look) = self.voice.speech.get(&user) {
				return *look;
			}
			if let Some(list) = self.members.as_ref().filter(|list| {
				list.guild == Some(guild)
					&& list.freshness == model::Freshness::Fresh
					&& self.can_view(list.channel)
			}) && let Some(member) = list.slots.iter().flatten().find_map(|slot| match slot {
				model::MemberSlot::Person(m) if m.user.id == user => Some(m),
				_ => None,
			}) {
				return read(member.status.as_deref(), member.custom_status.as_deref());
			}
			if let Some(member) = self
				.voice
				.roster
				.iter()
				.find(|e| {
					e.guild == guild && e.channel == call.channel && e.participant.user == user
				})
				.and_then(|e| e.member.as_ref())
				.filter(|m| m.user.id == user)
			{
				return read(member.status.as_deref(), member.custom_status.as_deref());
			}
		}
		SpeechLook::default()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn public_effects_roundtrip_without_stacking_or_overwriting_text() {
		for effect in [
			Fx::Fire,
			Fx::Electric,
			Fx::Orbit,
			Fx::Hearts,
			Fx::Sakura,
			Fx::Crystal,
			Fx::Equalizer,
		] {
			for style in [
				SpeechStyle::Pixel,
				SpeechStyle::Hd,
				SpeechStyle::Minimal,
				SpeechStyle::Neon,
			] {
				let speech = SpeechLook { effect, style };
				let tag = compose("🎙️ Em call", speech, None);
				assert_eq!(
					decoded(&tag, Id(10), &PUBLIC_LOOK),
					Some(Showcase {
						speech,
						profile: None
					})
				);
				assert_eq!(compose(&tag, speech, None), tag);
				assert_eq!(compose(&tag, SpeechLook::default(), None), "🎙️ Em call");
				assert_eq!(without_tag(&compose("", speech, None)), "");
			}
		}
		assert_eq!(
			compose(
				"[Nepo:Amor.Mini]",
				SpeechLook {
					effect: Fx::Fire,
					style: SpeechStyle::Hd
				},
				None
			),
			"[Nepo:Fogo]"
		);
		for invalid in [
			"[Nepo:Perfil]",
			"[Nepo:Fogo.Pixel.Mini]",
			"[Nepo:Raio.Falso]",
			"[Nepo:Perfil.Mini:00000000000000000000000000000]",
			"[Nepo:https://x]",
			"a[Nepo:Fogo]",
			"[Nepo:Fogo:🤍]",
			"[Nepo:Fogo]x",
		] {
			assert_eq!(without_tag(invalid), invalid);
		}
	}
	#[test]
	fn public_marker_does_not_transfer_profile_to_another_author() {
		let look = ProfileLook {
			first: 0x01ff00,
			last: 0xffee77,
			badge: true,
		};
		let speech = SpeechLook {
			effect: Fx::Orbit,
			style: SpeechStyle::Pixel,
		};
		let text = compose("Olá", speech, Some((look, 7)));
		let binding = display_commitment(Id(42), 7);
		assert_eq!(decoded(&text, Id(42), &binding).unwrap().speech, speech);
		assert_eq!(
			decoded(&text, Id(42), &binding).unwrap().profile,
			Some(look)
		);
		assert_eq!(decoded(&text, Id(43), &binding).unwrap().profile, None);
		assert_eq!(without_tag(&text), "Olá");
		let state = State::default();
		assert_eq!(state.showcase_preview("", Fx::Off, Some(look)), "");
	}
	#[test]
	fn switching_off_animation_wins_over_the_senders_choice() {
		let mut state = State {
			auth: AuthState::Authenticated,
			user: Some(crate::tests::message(2).author),
			..Default::default()
		};
		state.demo = false;
		let id = state.user.as_ref().unwrap().id;
		let mut p = model::studio::Preferences {
			speech_effect: Fx::Fire,
			..Default::default()
		};
		assert_eq!(state.speech_effect(id, &p), Fx::Fire);
		p.reduce_motion = true;
		assert_eq!(state.speech_effect(id, &p), Fx::Off);
		p.reduce_motion = false;
		p.show_speech_effects = false;
		assert_eq!(state.speech_effect(id, &p), Fx::Off);
	}
}
