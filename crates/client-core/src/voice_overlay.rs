//! Small, local-only snapshot for the in-game overlay. No profile requests,
//! global voice directory, ringing recipients or transport data are included.
use crate::{State, auth::AuthState, voice::Phase};
use model::{Channel, Id, MemberSlot, User};

pub const MAX_ROWS: usize = 8;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
	pub user: Id,
	pub name: String,
	/// A bounded 40 x 40 unpremultiplied sRGB thumbnail, populated by desktop.
	pub avatar: Option<std::sync::Arc<[u8]>>,
	pub effect: model::studio::SpeechEffect,
	pub style: model::studio::SpeechStyle,
	pub speaking: bool,
	pub muted: bool,
	pub deafened: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Roster {
	pub rows: Vec<Row>,
	/// Count after all filters, before truncation. Never count hidden participants.
	pub total: usize,
}

pub fn roster(state: &State, speaking: &[Id], speakers_only: bool) -> Roster {
	roster_with_mutes(state, speaking, speakers_only, &[], false, false)
}

pub fn roster_with_mutes(
	state: &State,
	speaking: &[Id],
	speakers_only: bool,
	muted_users: &[u64],
	self_muted: bool,
	self_deafened: bool,
) -> Roster {
	let (Some(call), Some(me)) = (&state.voice.active, &state.user) else {
		return Roster::default();
	};
	if state.auth != AuthState::Authenticated
		|| !matches!(call.phase, Phase::Connected | Phase::Waiting)
		|| !state.can_view(call.channel)
	{
		return Roster::default();
	}
	let Some(channel) = state
		.channel(call.channel)
		.filter(|c| c.guild == call.guild)
	else {
		return Roster::default();
	};
	// The participant array is in gateway update order. Keep a bounded set
	// with priority for live speakers, then self. Don't resolve names for
	// rows that won't be displayed, even in a large Stage channel.
	let mut result = Roster::default();
	let deaf = self_deafened || call.deafened || call.server_deafened;
	let priority = |row: &Row| (!row.speaking, row.user != me.id, row.user);
	let mut consider = |user: Id, muted: bool, deafened: bool| {
		let muted = muted || deafened || muted_users.contains(&user.0);
		let speaking = !deaf && !muted && speaking.contains(&user);
		if speakers_only && !speaking {
			return;
		}
		result.total += 1;
		let row = Row {
			user,
			name: String::new(),
			avatar: None,
			effect: Default::default(),
			style: Default::default(),
			speaking,
			muted,
			deafened,
		};
		let rows = &mut result.rows;
		let rank = priority(&row);
		let at = rows.partition_point(|r| priority(r) < rank);
		if at == MAX_ROWS {
			return;
		}
		if rows.is_empty() {
			rows.reserve_exact(MAX_ROWS);
		} else if rows.len() == MAX_ROWS {
			rows.pop();
		}
		rows.insert(at, row);
	};
	// The local toggles take effect before Discord echoes the participant.
	consider(
		me.id,
		self_muted || call.self_muted() || call.server_muted || call.stage_listen_only(),
		deaf,
	);
	for p in &call.participants {
		if p.user == me.id
			|| p.user.0 == 0
			|| state.user_blocked(p.user) == Some(true)
			|| state.user_ignored(p.user) == Some(true)
			|| (channel.guild.is_none() && !channel.recipients.iter().any(|u| u.id == p.user))
		{
			continue;
		}
		consider(
			p.user,
			p.muted || p.server_muted || !p.stage_speaker(),
			p.deafened || p.server_deafened,
		);
	}
	// Speech should light a row, not move it every time the microphone opens.
	result
		.rows
		.sort_unstable_by_key(|r| (r.user != me.id, r.user));
	for (index, row) in result.rows.iter_mut().enumerate() {
		let name = identity(state, channel, me, row.user).map(|(_, name)| name);
		row.name = clean_name(name.unwrap_or(""), index);
	}
	result
}

fn identity<'a>(
	state: &'a State,
	channel: &'a Channel,
	me: &'a User,
	id: Id,
) -> Option<(&'a User, &'a str)> {
	if let Some(guild) = channel.guild {
		let member = state
			.voice
			.roster
			.iter()
			.find(|e| e.guild == guild && e.channel == channel.id && e.participant.user == id)
			.and_then(|e| e.member.as_ref())
			.filter(|m| m.user.id == id)
			.or_else(|| {
				let list = state
					.members
					.as_ref()
					.filter(|list| list.guild == Some(guild))?;
				list.slots.iter().flatten().find_map(|slot| match slot {
					MemberSlot::Person(m) if m.user.id == id => Some(m),
					_ => None,
				})
			});
		if let Some(m) = member {
			return Some((
				&m.user,
				m.nick
					.as_deref()
					.filter(|nick| !nick.trim().is_empty())
					.unwrap_or(&m.user.name),
			));
		}
	}
	if id == me.id {
		Some((me, &me.name))
	} else {
		channel
			.recipients
			.iter()
			.find(|u| u.id == id)
			.or_else(|| state.friend(id))
			.map(|u| (u, u.name.as_str()))
	}
}

pub fn avatar_key(state: &State, user: Id) -> Option<String> {
	let call = state.voice.active.as_ref()?;
	let channel = state.channel(call.channel)?;
	let (peer, _) = identity(state, channel, state.user.as_ref()?, user)?;
	Some(peer.avatar_key())
}

// Keep each label a single, short line. Strip embedded NULs and bidi
// formatting controls before the name reaches a native text renderer.
fn clean_name(name: &str, index: usize) -> String {
	let mut out = String::with_capacity(name.len().min(96));
	out.extend(name.trim().chars()
		.filter(|c| !c.is_control() && !matches!(c, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'))
		.take(48));
	if out.trim().is_empty() {
		format!("#{}", index + 1)
	} else {
		out
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::voice::{Participant, RosterEntry};

	fn person(id: u64) -> Participant {
		Participant {
			user: Id(id),
			muted: false,
			deafened: false,
			server_muted: false,
			server_deafened: false,
			video: false,
			streaming: false,
			suppressed: false,
			request_to_speak: false,
		}
	}

	fn joined(guild: bool) -> State {
		let mut owner = crate::tests::message(1).author;
		owner.id = Id(1);
		owner.name = "Luna".into();
		let mut peer = owner.clone();
		peer.id = Id(2);
		peer.name = "Sol".into();
		let mut state = State {
			auth: AuthState::Authenticated,
			gateway_connected: true,
			user: Some(owner),
			guilds: vec![model::Guild {
				id: Id(10),
				name: "Test".into(),
				banner: None,
				icon: None,
				default_message_notifications: None,
				stickers: None,
				emojis: None,
			}],
			channels: vec![Channel {
				id: Id(20),
				guild: guild.then_some(Id(10)),
				kind: if guild { 2 } else { 1 },
				name: "Voice".into(),
				recipients: if guild { Vec::new() } else { vec![peer] },
				position: 0,
				slowmode: 0,
				last_message: None,
				user_limit: None,
				bitrate: None,
				parent_id: None,
				icon: None,
				owner: None,
				member_list_id: None,
				message_count: None,
				tags: None,
			}],
			..Default::default()
		};
		crate::tests::grant_permissions(&mut state);
		state.start_call(Id(20), false).unwrap();
		let call = state.voice.active.as_mut().unwrap();
		call.phase = Phase::Connected;
		call.participants = vec![person(2)];
		state
	}
	#[test]
	fn speech_from_guild_peer_without_dm_respects_call_scope_and_local_settings() {
		use model::studio::{Preferences, SpeechEffect, SpeechLook, SpeechStyle};
		let mut state = joined(true);
		state.demo = false;
		let request = state.voice.active.as_ref().unwrap().request;
		let mut prefs = Preferences::default();
		let look = SpeechLook {
			effect: SpeechEffect::Crystal,
			style: SpeechStyle::Neon,
		};
		let event = |request, user, look| crate::voice::Event::Speech {
			guild: Id(10),
			channel: Id(20),
			request,
			user,
			look,
		};
		state.apply_voice(event(request + 1, Id(2), look));
		state.apply_voice(event(request, Id(3), look));
		assert!(state.voice.speech.is_empty());
		state.apply_voice(event(request, Id(2), look));
		assert_eq!(state.speech_look(Id(2), &prefs), look);
		prefs.show_speech_effects = false;
		assert_eq!(state.speech_effect(Id(2), &prefs), SpeechEffect::Off);
		prefs.show_speech_effects = true;
		state.gateway_connected = false;
		assert_eq!(state.speech_effect(Id(2), &prefs), SpeechEffect::Off);
		state.gateway_connected = true;
		state.apply_voice(event(request, Id(2), SpeechLook::default()));
		assert_eq!(state.speech_effect(Id(2), &prefs), SpeechEffect::Off);
		state.leave_call();
		assert!(state.voice.speech.is_empty());
	}
	#[test]
	fn speech_resync_replaces_an_explicit_removal_with_a_new_member_marker() {
		use model::studio::{Preferences, SpeechEffect, SpeechLook};
		let mut state = joined(true);
		state.demo = false;
		state.selected = Some(Id(20));
		state.freshness = model::Freshness::Fresh;
		let prefs = Preferences::default();
		let mut user = state.user.clone().unwrap();
		user.id = Id(2);
		let mut list = model::MemberList {
			guild: Some(Id(10)),
			channel: Id(20),
			request: 42,
			start: 0,
			total: 1,
			lazy: false,
			freshness: model::Freshness::Fresh,
			groups: vec![],
			ranges: vec![],
			slots: vec![Some(MemberSlot::Person(model::Member {
				user,
				nick: None,
				roles: vec![],
				status: Some("online".into()),
				custom_status: Some("[Nepo:Fogo]".into()),
				activities: vec![],
				clients: Default::default(),
			}))],
		};
		state.members = Some(list.clone());
		assert_eq!(state.speech_effect(Id(2), &prefs), SpeechEffect::Fire);
		state.apply_voice(crate::voice::Event::Speech {
			guild: Id(10),
			channel: Id(20),
			user: Id(2),
			request: state.voice.active.as_ref().unwrap().request,
			look: SpeechLook::default(),
		});
		assert_eq!(state.speech_effect(Id(2), &prefs), SpeechEffect::Off);
		if let Some(MemberSlot::Person(row)) = &mut list.slots[0] {
			row.custom_status = Some("[Nepo:Sakura.Neon]".into());
		}
		state.apply(crate::Envelope {
			generation: state.generation,
			event: crate::Event::Members(list),
		});
		assert_eq!(state.speech_effect(Id(2), &prefs), SpeechEffect::Sakura);
	}

	#[test]
	fn dm_excludes_absent_recipients_and_respects_local_mute_and_deafen() {
		let mut state = joined(false);
		state
			.voice
			.active
			.as_mut()
			.unwrap()
			.participants
			.extend([person(1), person(3)]);
		let active = [Id(1), Id(2), Id(3)];
		let all = roster(&state, &active, false);
		assert_eq!(all.total, 2);
		assert_eq!(all.rows[0].name, "Luna");
		assert_eq!(all.rows[1].name, "Sol");
		assert!(all.rows.iter().all(|r| r.speaking));
		let muted = roster_with_mutes(&state, &active, true, &[2], false, false);
		assert_eq!(muted.total, 1);
		assert_eq!(muted.rows[0].user, Id(1));
		assert_eq!(
			roster_with_mutes(&state, &active, true, &[2], true, false).total,
			0
		);
		assert_eq!(
			roster_with_mutes(&state, &active, true, &[], false, true).total,
			0
		);
		state.voice.active.as_mut().unwrap().phase = Phase::Failed;
		assert!(roster(&state, &active, false).rows.is_empty());
	}
	#[test]
	fn guild_names_are_scoped_and_control_free() {
		let mut state = joined(true);
		let mut peer = state.user.clone().unwrap();
		peer.id = Id(2);
		state.voice.roster.push(RosterEntry {
			channel: Id(20),
			guild: Id(10),
			participant: person(2),
			member: Some(model::Member {
				user: peer,
				nick: Some("L\u{202e}u\0z\n".into()),
				status: None,
				roles: vec![],
				custom_status: None,
				activities: vec![],
				clients: Default::default(),
			}),
		});
		assert_eq!(roster(&state, &[], false).rows[1].name, "Luz");
		state.permissions = Default::default();
		assert_eq!(roster(&state, &[], false), Roster::default());
	}
	#[test]
	fn overflow_prioritizes_speakers_and_keeps_order_across_gateway_updates() {
		let mut state = joined(true);
		state.voice.active.as_mut().unwrap().participants = (2..=16).map(person).collect();
		let data = roster(&state, &[Id(16)], false);
		assert_eq!(data.total, 16);
		assert_eq!(data.rows.len(), MAX_ROWS);
		assert_eq!(data.rows.last().unwrap().user, Id(16));
		state.voice.active.as_mut().unwrap().participants.reverse();
		assert_eq!(data, roster(&state, &[Id(16)], false));
		state.voice.active.as_mut().unwrap().participants[0].server_muted = true;
		assert!(roster(&state, &[Id(16)], true).rows.is_empty());
	}
}
