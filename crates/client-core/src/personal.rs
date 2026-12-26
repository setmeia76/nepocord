//! Local presentation and attachment options. No guild, account or subscription flags are written.
use crate::{Command, State, auth::AuthState};
use model::{Id, ImageShare};

// The public build contains only a commitment. The random per-owner grant
// is issued separately, outside the install directory and the session DB.
// This controls local presentation, never remote permissions or authentication.
const BINDING: [u8; 32] = [
	30, 216, 75, 38, 166, 220, 202, 224, 201, 219, 209, 131, 147, 157, 114, 194, 123, 107, 39, 251,
	127, 231, 82, 80, 156, 24, 216, 235, 155, 238, 88, 59,
];

fn matches_grant(key: &[u8; 32], account: Id, expected: &[u8; 32]) -> bool {
	use sha2::{Digest, Sha256};
	let digest: [u8; 32] = Sha256::new()
		.chain_update(b"Nepocord ADM v1\0")
		.chain_update(key)
		.chain_update(account.0.to_le_bytes())
		.finalize()
		.into();
	account.0 != 0 && digest == *expected
}

fn read_grant(path: &std::path::Path) -> Option<zeroize::Zeroizing<[u8; 32]>> {
	use std::io::Read;
	let metadata = path.symlink_metadata().ok()?;
	if !metadata.is_file() || metadata.len() != 32 {
		return None;
	}
	let mut file = std::fs::File::open(path).ok()?;
	let mut bytes = zeroize::Zeroizing::new([0u8; 32]);
	file.read_exact(&mut *bytes).ok()?;
	(file.read(&mut [0]).ok()? == 0).then_some(bytes)
}

fn installed_grant() -> Option<zeroize::Zeroizing<[u8; 32]>> {
	if !cfg!(windows) {
		return None;
	}
	let root = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
	if !root.is_absolute() {
		return None;
	}
	read_grant(&root.join("nepocord-rust").join("adm-v1.key"))
}

/// Submission-time choices. Do not infer these again after the asynchronous download.
pub struct MediaOptions {
	pub edge: u8,
	pub caption: String,
	pub reply: Option<crate::Reply>,
}

static GRANT: std::sync::OnceLock<Option<zeroize::Zeroizing<[u8; 32]>>> =
	std::sync::OnceLock::new();

impl State {
	// The published code identifies a design only. It is not accepted as an activation.
	pub(crate) fn public_style_code(&self) -> Option<u64> {
		use sha2::{Digest, Sha256};
		if !self.personal_owner() {
			return None;
		}
		let grant = GRANT.get()?.as_ref()?;
		let bytes = Sha256::new()
			.chain_update(b"Nepocord display code v1\0")
			.chain_update(&**grant)
			.finalize();
		Some(u64::from_le_bytes(bytes[..8].try_into().ok()?))
	}
	pub fn personal_owner(&self) -> bool {
		// No per-frame file IO or hashing. Always recheck the authenticated
		// account and demo state, even when switching users without a restart.
		let Some(id) = self.authenticated_owner_candidate() else {
			return false;
		};
		let Some(key) = GRANT.get_or_init(installed_grant) else {
			return false;
		};
		thread_local! {
			static LAST: std::cell::Cell<Option<(Id, bool)>> = const { std::cell::Cell::new(None) };
		}
		LAST.with(|last| {
			if let Some((cached, enabled)) = last.get()
				&& cached == id
			{
				return enabled;
			}
			let enabled = matches_grant(key, id, &BINDING);
			last.set(Some((id, enabled)));
			enabled
		})
	}

	fn authenticated_owner_candidate(&self) -> Option<Id> {
		if self.demo || self.auth != AuthState::Authenticated {
			return None;
		}
		self.user.as_ref().map(|me| me.id)
	}

	/// Consult the current catalogs, not the URL label or a guild cache from a previous session.
	pub fn personal_artwork_allowed(&self, channel: Id, asset: ImageShare) -> bool {
		if self.selected != Some(channel) || !self.can_send(channel) {
			return false;
		}
		match asset {
			ImageShare::Emoji { id, animated } => {
				self.custom_emoji(id).is_some_and(|(guild, emoji)| {
					emoji.animated == animated
						&& self
							.custom_emoji_unavailable_reason(channel, guild.id, emoji)
							.is_none()
				})
			}
			ImageShare::Sticker { id, format_type } => self.guilds.iter().any(|guild| {
				guild.stickers.iter().flatten().any(|s| {
					s.id == id
						&& s.guild_id == Some(guild.id)
						&& s.format_type == format_type
						&& s.valid()
						&& s.available
						&& (self
							.channel(channel)
							.and_then(|c| c.guild)
							.is_none_or(|target| target == guild.id)
							|| self.permission(channel, model::permissions::USE_EXTERNAL_STICKERS)
								== Some(true))
				})
			}),
		}
	}

	pub fn prepare_personal_images(
		&mut self,
		names: &[&str],
		original: &str,
		options: &MediaOptions,
	) -> Option<Command> {
		let channel = self.selected?;
		if self.reply != options.reply {
			self.status = "A resposta mudou durante o preparo das imagens. Confira o rascunho e envie novamente.";
			return None;
		}
		let (images, _) = artwork(original)?;
		if !self.personal_owner()
			|| names.len() != images.len()
			|| !images
				.iter()
				.all(|a| self.personal_artwork_allowed(channel, *a))
		{
			self.status = "A conta ou as permissões da mídia mudaram. Confira o rascunho.";
			return None;
		}
		// Keep the new draft separate, and apply the usual rate, attachment and content limits.
		let cmd =
			self.prepare_message_content(names, None, true, Some(&options.caption), options.reply)?;
		self.reply = None;
		if let Command::Send { nonce, .. } = &cmd {
			self.remember_pending_draft(nonce, original.to_owned());
		}
		Some(cmd)
	}
}

/// Only canonical picker markup is eligible. Preserve code, escaped links, spoilers
/// and other Markdown intact instead of accidentally turning hidden links into files.
pub fn artwork(draft: &str) -> Option<(Vec<ImageShare>, String)> {
	if draft.len() > 8192 || !draft.contains("](") || draft.contains('`') || draft.contains("||") {
		return None;
	}
	let mut text = String::new();
	let mut assets = Vec::new();
	let mut rest = draft;
	while let Some(start) = rest.find('[') {
		let before = &rest[..start];
		if before.ends_with(['\\', '!']) || assets.len() == 10 {
			return None;
		}
		let (asset, name, len) = ImageShare::markdown_prefix(&rest[start..])?;
		if asset.markdown(&name)?.as_str() != &rest[start..start + len] {
			return None;
		}
		text.push_str(before);
		// Never merge two pieces of text into a mention or a URL.
		if !text.is_empty() && !text.ends_with(char::is_whitespace) {
			text.push(' ');
		}
		assets.push(asset);
		rest = &rest[start + len..];
	}
	text.push_str(rest);
	if assets.is_empty() {
		return None;
	}
	Some((assets, text.trim().to_owned()))
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn caption_retains_text_and_rejects_ambiguous_or_oversized_markdown() {
		let a = ImageShare::Emoji {
			id: Id(7),
			animated: true,
		};
		let tag = a.markdown("oi").unwrap();
		assert_eq!(
			artwork(&format!("olá {tag}")).unwrap(),
			(vec![a], "olá".into())
		);
		assert_eq!(artwork(&format!("@eve{tag}ryone")).unwrap().1, "@eve ryone");
		assert_eq!(artwork(&tag.repeat(10)).unwrap().0.len(), 10);
		for bad in [
			format!("||{tag}||"),
			format!("`{tag}`"),
			format!("\\{tag}"),
			tag.repeat(11),
			format!("{tag} [texto](https://example.org)"),
		] {
			assert!(artwork(&bad).is_none());
		}
	}

	#[test]
	fn activation_requires_the_original_key_and_authenticated_account() {
		// A synthetic, independent test vector. Never commit a personal key or account.
		let test_binding = [
			44, 249, 26, 255, 176, 221, 213, 35, 193, 253, 244, 209, 243, 144, 138, 34, 232, 39,
			101, 36, 230, 81, 41, 230, 46, 253, 105, 194, 111, 182, 60, 150,
		];
		let mut state = State {
			user: Some(crate::tests::message(1).author),
			..Default::default()
		};
		let can_use = |state: &State, key: [u8; 32]| {
			state
				.authenticated_owner_candidate()
				.is_some_and(|id| matches_grant(&key, id, &test_binding))
		};
		state.user.as_mut().unwrap().id = Id(42);
		state.auth = AuthState::Authenticated;
		state.demo = true;
		assert!(!can_use(&state, [7; 32]));
		state.demo = false;
		assert!(can_use(&state, [7; 32]));
		assert!(!can_use(&state, [8; 32]));
		assert!(!state.personal_owner());
		state.user.as_mut().unwrap().id = Id(43);
		assert!(!can_use(&state, [7; 32]));
		state.user.as_mut().unwrap().id = Id(42);
		state.auth = AuthState::Expired;
		assert!(!can_use(&state, [7; 32]));
		state.auth = AuthState::Authenticated;
		state.user = None;
		assert!(!can_use(&state, [7; 32]));
	}

	#[test]
	fn changed_reply_target_does_not_get_attached_to_previous_media() {
		let mut state = State {
			selected: Some(Id(7)),
			reply: Some(crate::Reply::to(Id(19))),
			..Default::default()
		};
		let options = MediaOptions {
			edge: 80,
			caption: "teste".into(),
			reply: Some(crate::Reply::to(Id(18))),
		};
		assert!(
			state
				.prepare_personal_images(&["a.png"], "texto", &options)
				.is_none()
		);
		assert_eq!(state.reply.unwrap().target(), Id(19));
		assert!(state.pending.is_empty());
		assert!(state.status.starts_with("A resposta mudou"));
	}
	#[test]
	fn only_an_exact_length_activation_file_is_read() {
		let root = std::env::temp_dir().join(format!("nepocord-grant-{}", std::process::id()));
		std::fs::create_dir(&root).unwrap();
		let file = root.join("test.key");
		assert!(read_grant(&file).is_none());
		for len in [0, 31, 32, 33, 512] {
			std::fs::write(&file, vec![7; len]).unwrap();
			assert_eq!(read_grant(&file).is_some(), len == 32);
		}
		std::fs::remove_file(file).unwrap();
		std::fs::remove_dir(root).unwrap();
	}
}
