use crate::{Channel, Id};

/// Which device-local shortcut list a channel belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shortcut {
	Pinned,
	Favorite,
}

/// Outcome of one shortcut write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreferenceEdit {
	Unchanged,
	Changed,
	CapacityReached,
}

/// Device-local channel navigation preferences, isolated by account; never synchronized to Discord.
/// At most 256 IDs (2 KiB of ID payload) across all lists.
/// Vec order is display order: index 0 is shown first, and a new entry goes to the front.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ChannelPreferences {
	pub favorites: Vec<Id>,
	/// Most recent additions first. Server shortcuts are separate from channel IDs.
	/// A zero slot follows the global theme. Slots 1..=10 identify built-in presets.
	pub favorite_guilds: Vec<(Id, u8)>,
	pub pinned: Vec<Id>,
	pub collapsed_categories: Vec<Id>,
	/// Last opened channel per server, oldest first; bounded separately from the lists above.
	pub last_channels: Vec<(Id, Id)>,
}

impl ChannelPreferences {
	pub const MAX_GUILDS: usize = 24;
	pub const MAX_ENTRIES: usize = 256;
	pub const MAX_JSON_BYTES: usize = 8192;
	/// Keeps the worst case (256 list IDs plus these pairs of 20-digit IDs) under the JSON cap.
	pub const MAX_LAST_CHANNELS: usize = 32;

	pub fn is_valid(&self) -> bool {
		// ponytail: duplicate scans are capped at 256 IDs; use a set if this limit grows.
		self.favorites
			.len()
			.saturating_add(self.pinned.len())
			.saturating_add(self.collapsed_categories.len())
			<= Self::MAX_ENTRIES
			&& self
				.favorites
				.capacity()
				.saturating_add(self.pinned.capacity())
				.saturating_add(self.collapsed_categories.capacity())
				<= Self::MAX_ENTRIES * 3
			&& self.favorite_guilds.len() <= Self::MAX_GUILDS
			&& self.favorite_guilds.capacity() <= Self::MAX_GUILDS * 2
			&& self
				.favorite_guilds
				.iter()
				.enumerate()
				.all(|(index, (id, slot))| {
					id.0 != 0
						&& *slot <= 10
						&& !self.favorite_guilds[..index]
							.iter()
							.any(|(other, _)| other == id)
				})
			&& self.last_channels.len() <= Self::MAX_LAST_CHANNELS
			&& self.last_channels.capacity() <= Self::MAX_LAST_CHANNELS * 2
			&& self
				.last_channels
				.iter()
				.enumerate()
				.all(|(index, (guild, channel))| {
					guild.0 != 0
						&& channel.0 != 0
						&& !self.last_channels[..index]
							.iter()
							.any(|(id, _)| id == guild)
				})
			&& [&self.favorites, &self.pinned, &self.collapsed_categories]
				.into_iter()
				.all(|ids| {
					ids.iter()
						.enumerate()
						.all(|(index, id)| id.0 != 0 && !ids[..index].contains(id))
				})
	}

	pub fn guild_theme(&self, id: Id) -> Option<u8> {
		self.favorite_guilds
			.iter()
			.find(|(guild, _)| *guild == id)
			.map(|(_, slot)| *slot)
	}
	pub fn set_guild_theme(&mut self, id: Id, slot: u8) -> bool {
		let Some((_, current)) = self
			.favorite_guilds
			.iter_mut()
			.find(|(guild, _)| *guild == id)
		else {
			return false;
		};
		if slot > 10 || *current == slot {
			return false;
		}
		*current = slot;
		true
	}

	pub fn toggle_guild(&mut self, id: Id) -> PreferenceEdit {
		if id.0 == 0 || !self.is_valid() {
			return PreferenceEdit::Unchanged;
		}
		if let Some(i) = self.favorite_guilds.iter().position(|(g, _)| *g == id) {
			self.favorite_guilds.remove(i);
		} else {
			if self.favorite_guilds.len() >= Self::MAX_GUILDS {
				return PreferenceEdit::CapacityReached;
			}
			self.favorite_guilds.insert(0, (id, 0));
		}
		PreferenceEdit::Changed
	}

	pub fn move_guild(&mut self, id: Id, down: bool) -> bool {
		let Some(i) = self.favorite_guilds.iter().position(|(g, _)| *g == id) else {
			return false;
		};
		let Some(j) = i.checked_add_signed(if down { 1 } else { -1 }) else {
			return false;
		};
		if j >= self.favorite_guilds.len() {
			return false;
		}
		self.favorite_guilds.swap(i, j);
		true
	}

	fn list(&self, kind: Shortcut) -> &Vec<Id> {
		match kind {
			Shortcut::Pinned => &self.pinned,
			Shortcut::Favorite => &self.favorites,
		}
	}

	/// Display-ordered ids of one list.
	pub fn ids(&self, kind: Shortcut) -> &[Id] {
		self.list(kind)
	}

	pub fn contains(&self, kind: Shortcut, channel: Id) -> bool {
		self.list(kind).contains(&channel)
	}

	/// Home pins are 1:1 and group DMs only.
	pub fn can_pin(channel: &Channel) -> bool {
		channel.id.0 != 0 && channel.guild.is_none() && matches!(channel.kind, 1 | 3)
	}

	/// Server favorites are guild channels that are not categories.
	pub fn can_favorite(channel: &Channel) -> bool {
		channel.id.0 != 0 && channel.guild.is_some() && channel.kind != 4
	}

	/// Idempotent. Turning a shortcut on inserts it at the front of its list.
	pub fn set(&mut self, kind: Shortcut, channel: Id, on: bool) -> PreferenceEdit {
		if channel.0 == 0 || !self.is_valid() || self.contains(kind, channel) == on {
			return PreferenceEdit::Unchanged;
		}
		let full = self.favorites.len() + self.pinned.len() + self.collapsed_categories.len()
			== Self::MAX_ENTRIES;
		let ids = match kind {
			Shortcut::Pinned => &mut self.pinned,
			Shortcut::Favorite => &mut self.favorites,
		};
		if on {
			if full {
				return PreferenceEdit::CapacityReached;
			}
			ids.insert(0, channel);
		} else {
			ids.retain(|id| *id != channel);
		}
		PreferenceEdit::Changed
	}

	/// Moves an existing pin before or after another pin in display order.
	pub fn reorder_pinned(&mut self, source: Id, target: Id, after: bool) -> bool {
		let (Some(source), Some(target)) = (
			self.pinned.iter().position(|id| *id == source),
			self.pinned.iter().position(|id| *id == target),
		) else {
			return false;
		};
		if source == target {
			return false;
		}
		let destination = target + usize::from(after) - usize::from(source < target);
		match source.cmp(&destination) {
			std::cmp::Ordering::Less => self.pinned[source..=destination].rotate_left(1),
			std::cmp::Ordering::Greater => self.pinned[destination..=source].rotate_right(1),
			std::cmp::Ordering::Equal => return false,
		}
		true
	}

	pub fn category_collapsed(&self, category: Id) -> bool {
		self.collapsed_categories.contains(&category)
	}

	pub fn set_category_collapsed(&mut self, category: Id, collapsed: bool) -> PreferenceEdit {
		if category.0 == 0 || !self.is_valid() || self.category_collapsed(category) == collapsed {
			return PreferenceEdit::Unchanged;
		}
		if collapsed {
			if self.favorites.len() + self.pinned.len() + self.collapsed_categories.len()
				== Self::MAX_ENTRIES
			{
				return PreferenceEdit::CapacityReached;
			}
			self.collapsed_categories.push(category);
		} else {
			self.collapsed_categories.retain(|id| *id != category);
		}
		PreferenceEdit::Changed
	}

	/// Records the channel a server reopens to; returns whether anything changed.
	pub fn remember_channel(&mut self, guild: Id, channel: Id) -> bool {
		if guild.0 == 0 || channel.0 == 0 || self.last_channels.last() == Some(&(guild, channel)) {
			return false;
		}
		self.last_channels.retain(|(id, _)| *id != guild);
		if self.last_channels.len() >= Self::MAX_LAST_CHANNELS {
			self.last_channels.remove(0);
		}
		self.last_channels.push((guild, channel));
		true
	}

	/// Drops a confirmed-deleted channel from every local navigation list.
	pub fn forget(&mut self, channel: Id) -> bool {
		let count = |value: &Self| {
			value.favorites.len()
				+ value.pinned.len()
				+ value.collapsed_categories.len()
				+ value.last_channels.len()
		};
		let before = count(self);
		self.favorites.retain(|id| *id != channel);
		self.pinned.retain(|id| *id != channel);
		self.collapsed_categories.retain(|id| *id != channel);
		self.last_channels.retain(|(_, id)| *id != channel);
		before != count(self)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reject_oversized_recent_history_even_when_capacity_fits() {
		let mut p = ChannelPreferences::default();
		for id in 1..=ChannelPreferences::MAX_LAST_CHANNELS as u64 {
			assert!(p.remember_channel(Id(id), Id(id)));
		}
		assert!(p.is_valid());
		p.last_channels.push((Id(100), Id(101)));
		assert!(p.last_channels.capacity() <= ChannelPreferences::MAX_LAST_CHANNELS * 2);
		assert!(!p.is_valid());
	}

	#[test]
	fn favorite_guilds_are_bounded_ordered_and_independent_of_channels() {
		let mut p = ChannelPreferences::default();
		assert_eq!(p.toggle_guild(Id(0)), PreferenceEdit::Unchanged);
		for id in 1..=24 {
			assert_eq!(p.toggle_guild(Id(id)), PreferenceEdit::Changed);
		}
		assert_eq!(p.toggle_guild(Id(25)), PreferenceEdit::CapacityReached);
		assert!(!p.move_guild(Id(24), false));
		assert!(!p.move_guild(Id(1), true));
		assert!(!p.set_guild_theme(Id(23), 11));
		assert!(p.set_guild_theme(Id(23), 10));
		assert!(p.move_guild(Id(23), false));
		assert_eq!(p.favorite_guilds[0], (Id(23), 10));
		assert!(p.move_guild(Id(23), true));
		assert!(!p.forget(Id(23)));
		assert_eq!(p.toggle_guild(Id(23)), PreferenceEdit::Changed);
		assert_eq!(p.guild_theme(Id(23)), None);
		p.favorite_guilds.push((Id(24), 1));
		assert!(!p.is_valid());
	}
}
