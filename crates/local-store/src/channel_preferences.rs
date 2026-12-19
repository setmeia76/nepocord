use super::{LocalStore, Result, StoreError};
use model::{ChannelPreferences, Id};
use rusqlite::{OptionalExtension, params};

impl LocalStore {
	pub fn channel_preferences(&self, account: Id) -> Result<ChannelPreferences> {
		let value: Option<Option<String>> = self.0.query_row(
			"SELECT CASE WHEN typeof(value)='text' AND length(CAST(value AS BLOB))<=8192 THEN value ELSE NULL END FROM channel_preferences WHERE account=?1",
			[account.to_string()], |row| row.get(0)).optional()?;
		let mut value = match value {
			None => ChannelPreferences::default(),
			Some(None) => return Err(StoreError::Incompatible),
			Some(Some(value)) => serde_json::from_str::<ChannelPreferences>(&value)
				.map_err(|_| StoreError::Incompatible)?,
		};
		// Previous versions checked allocation but accepted 33–64 recent entries.
		// Keep the newest records without discarding unrelated shortcuts or themes.
		let limit = ChannelPreferences::MAX_LAST_CHANNELS;
		let count = value.last_channels.len();
		if count > limit && count <= limit * 2 {
			value.last_channels.drain(..count - limit);
		}
		if !value.is_valid() {
			return Err(StoreError::Incompatible);
		}
		Ok(value)
	}

	pub fn save_channel_preferences(&self, account: Id, value: &ChannelPreferences) -> Result<()> {
		if !value.is_valid() {
			return Err(StoreError::Capacity);
		}
		let value = serde_json::to_string(value).map_err(|_| StoreError::Incompatible)?;
		if value.len() > ChannelPreferences::MAX_JSON_BYTES {
			return Err(StoreError::Capacity);
		}
		self.0.execute(
			"INSERT INTO channel_preferences(account,value) VALUES(?1,?2) ON CONFLICT(account) DO UPDATE SET value=excluded.value",
			params![account.to_string(), value],
		)?;
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use model::{PreferenceEdit, Shortcut};

	#[test]
	fn legacy_history_keeps_the_latest_channels_and_all_server_favorites() {
		let store =
			LocalStore::initialize(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
		let mut legacy = ChannelPreferences::default();
		legacy.toggle_guild(Id(7));
		legacy.set_guild_theme(Id(7), 8);
		legacy.last_channels = (1..=33).map(|i| (Id(i), Id(i + 100))).collect();
		assert!(store.save_channel_preferences(Id(5), &legacy).is_err());
		let json = serde_json::to_string(&legacy).unwrap();
		store
			.0
			.execute(
				"INSERT INTO channel_preferences(account,value) VALUES(?1,?2)",
				params!["5", json],
			)
			.unwrap();
		let recovered = store.channel_preferences(Id(5)).unwrap();
		assert_eq!(recovered.last_channels, legacy.last_channels[1..]);
		assert_eq!(recovered.guild_theme(Id(7)), Some(8));
		store.save_channel_preferences(Id(5), &recovered).unwrap();
		assert_eq!(store.channel_preferences(Id(5)).unwrap(), recovered);
	}

	#[test]
	fn server_favorites_fit_the_existing_row_and_do_not_cross_accounts() {
		let store =
			LocalStore::initialize(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
		let mut p: ChannelPreferences = serde_json::from_str(r#"{"favorites":["7"]}"#).unwrap();
		assert!(p.favorite_guilds.is_empty());
		p.favorites = (0..256).map(|i| Id(u64::MAX - i)).collect();
		for i in 0..32 {
			let id = Id(u64::MAX - i);
			p.remember_channel(id, id);
			if i < 24 {
				p.toggle_guild(id);
				assert!(p.set_guild_theme(id, 10));
			}
		}
		assert!(serde_json::to_vec(&p).unwrap().len() <= ChannelPreferences::MAX_JSON_BYTES);
		store.save_channel_preferences(Id(4), &p).unwrap();
		assert_eq!(store.channel_preferences(Id(4)).unwrap(), p);
		assert!(
			store
				.channel_preferences(Id(5))
				.unwrap()
				.favorite_guilds
				.is_empty()
		);
	}

	#[test]
	fn collapsed_categories_round_trip_are_bounded_and_cleared_only_for_the_account() {
		let mut store =
			LocalStore::initialize(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
		let mut value = ChannelPreferences::default();
		assert_eq!(
			value.set(Shortcut::Favorite, Id(0), true),
			PreferenceEdit::Unchanged
		);
		assert_eq!(
			value.set(Shortcut::Favorite, Id(9), true),
			PreferenceEdit::Changed
		);
		assert_eq!(
			value.set(Shortcut::Pinned, Id(9), true),
			PreferenceEdit::Changed
		);
		assert_eq!(
			value.set_category_collapsed(Id(10), true),
			PreferenceEdit::Changed
		);
		store.save_channel_preferences(Id(1), &value).unwrap();
		store.save_channel_preferences(Id(2), &value).unwrap();
		assert_eq!(store.channel_preferences(Id(1)).unwrap(), value);
		assert_eq!(
			store.channel_preferences(Id(3)).unwrap(),
			ChannelPreferences::default()
		);
		assert_eq!(
			value.set(Shortcut::Favorite, Id(9), false),
			PreferenceEdit::Changed
		);
		assert_eq!(
			value.set_category_collapsed(Id(10), false),
			PreferenceEdit::Changed
		);
		for id in 1..ChannelPreferences::MAX_ENTRIES as u64 {
			assert_eq!(
				value.set(Shortcut::Favorite, Id(id), true),
				PreferenceEdit::Changed
			);
		}
		assert_eq!(
			value.set(Shortcut::Pinned, Id(10), true),
			PreferenceEdit::CapacityReached
		);
		assert_eq!(value.favorites[0], Id(255));
		store.save_channel_preferences(Id(1), &value).unwrap();
		assert!(serde_json::to_vec(&value).unwrap().len() <= ChannelPreferences::MAX_JSON_BYTES);
		value.favorites.push(Id(999));
		assert_eq!(
			store.save_channel_preferences(Id(1), &value),
			Err(StoreError::Capacity)
		);
		value.favorites.pop();
		value.favorites[0] = value.favorites[1];
		assert_eq!(
			store.save_channel_preferences(Id(1), &value),
			Err(StoreError::Capacity)
		);
		store.forget_account(Id(1)).unwrap();
		assert_eq!(
			store.channel_preferences(Id(1)).unwrap(),
			ChannelPreferences::default()
		);
		assert_eq!(
			store.channel_preferences(Id(2)).unwrap().favorites,
			vec![Id(9)]
		);
		assert!(
			store
				.channel_preferences(Id(2))
				.unwrap()
				.category_collapsed(Id(10))
		);
		store
			.0
			.execute(
				"UPDATE channel_preferences SET value=?1 WHERE account='2'",
				[r#"{"favorites":["9","9"],"pinned":[]}"#],
			)
			.unwrap();
		assert_eq!(
			store.channel_preferences(Id(2)),
			Err(StoreError::Incompatible)
		);
		// Bound reads even if an externally modified database bypassed its SQL constraints.
		store
			.0
			.execute_batch("PRAGMA ignore_check_constraints=ON;")
			.unwrap();
		store
			.0
			.execute(
				"UPDATE channel_preferences SET value=?1 WHERE account='2'",
				["x".repeat(ChannelPreferences::MAX_JSON_BYTES + 1)],
			)
			.unwrap();
		assert_eq!(
			store.channel_preferences(Id(2)),
			Err(StoreError::Incompatible)
		);
	}
}
