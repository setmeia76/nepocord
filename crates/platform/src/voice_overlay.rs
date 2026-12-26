//! Local, click-through Windows overlay. No game hooks, injection or frame capture.
//! A single worker owns the window and checks foreground changes even in the tray.
use client_core::voice_overlay::Roster;
use model::{
	registered_games::{RegisteredGame, RunningGame, normalize},
	studio::{OverlayCorner, Quality},
};
use std::{sync::Arc, thread, time::Duration};
use tokio::sync::watch;

mod window;

#[derive(Clone, Default)]
struct Snapshot {
	roster: Roster,
	corner: OverlayCorner,
	opacity: u8,
	scale: u16,
	quality: Quality,
	games: Arc<[RegisteredGame]>,
	running: Option<RunningGame>,
}

// Installers can change both the directory and the executable between updates.
fn family(base: &str) -> &str {
	match base {
		"roblox.exe" => "robloxplayerbeta.exe",
		"gta5_enhanced.exe" => "gta5.exe",
		_ => base,
	}
}

// A few common games can be recognized before the user has ever turned on
// activity sharing. Other titles use the registered list or an existing scan.
fn detected(path: &str, games: &[RegisteredGame], running: Option<&RunningGame>) -> bool {
	let Some(path) = normalize(path) else {
		return false;
	};
	let base = path.rsplit('/').next().unwrap_or_default();
	// Explicitly adding the new path wins over an old removal. A legacy
	// automatic record containing only a file name needs fresh confirmation
	// from the scan or the built-in list (e.g. gh.exe can be GitHub CLI).
	if let Some(game) = games
		.iter()
		.find(|g| g.executable == path && path.contains('/'))
	{
		return !game.hidden;
	}
	let title = family(base);
	if games.iter().any(|g| {
		g.hidden
			&& (family(g.executable.rsplit('/').next().unwrap_or_default()) == title
				|| (title == "robloxplayerbeta.exe"
					&& g.application == Some(model::Id(363445589247131668))))
	}) {
		return false;
	}
	if games
		.iter()
		.any(|g| g.executable == base && g.application.is_none())
	{
		return true;
	}
	if let Some(current) = running
		&& (current.executable == path || current.executable == base)
	{
		return current
			.application
			.is_none_or(|id| !games.iter().any(|g| g.hidden && g.application == Some(id)));
	}
	matches!(
		base,
		"robloxplayerbeta.exe"
			| "roblox.exe"
			| "cs2.exe"
			| "dota2.exe"
			| "valorant-win64-shipping.exe"
			| "league of legends.exe"
			| "fortniteclient-win64-shipping.exe"
			| "overwatch.exe"
			| "r5apex.exe"
			| "rocketleague.exe"
			| "minecraft.windows.exe"
			| "gta5.exe"
			| "gta5_enhanced.exe"
			| "rainbowsix.exe"
			| "eldenring.exe"
			| "rustclient.exe"
			| "terraria.exe"
			| "stardew valley.exe"
			| "wow.exe"
			| "ffxiv_dx11.exe"
			| "hollow_knight.exe"
			| "geometrydash.exe"
			| "brawlhalla.exe"
			| "osu!.exe"
			| "genshinimpact.exe"
	)
}

struct Worker {
	send: watch::Sender<Snapshot>,
	thread: thread::Thread,
}

#[derive(Default)]
pub struct Overlay {
	worker: Option<Worker>,
}

impl Overlay {
	/// Drop the sender before waking the worker so it immediately destroys
	/// its native resources. Never block the audio/UI thread waiting for GDI.
	pub fn stop(&mut self) {
		if let Some(worker) = self.worker.take() {
			drop(worker.send);
			worker.thread.unpark();
		}
	}

	#[allow(clippy::too_many_arguments)]
	pub fn update(
		&mut self,
		roster: Roster,
		corner: OverlayCorner,
		opacity: u8,
		games: &[RegisteredGame],
		running: Option<&RunningGame>,
		scale: u16,
		quality: Quality,
	) {
		if self.worker.as_ref().is_some_and(|w| w.send.is_closed()) {
			self.stop();
		}
		if self.worker.is_none() {
			if roster.rows.is_empty() {
				return;
			}
			let (send, receive) = watch::channel(Snapshot::default());
			let Ok(handle) = thread::Builder::new()
				.name("voice-overlay".into())
				.spawn(move || window::run(receive))
			else {
				return;
			};
			self.worker = Some(Worker {
				send,
				thread: handle.thread().clone(),
			});
		}
		let Some(worker) = &self.worker else { return };
		// A watch channel keeps just the latest state even if the game or
		// desktop compositor stalls. Copy the game list only when edited.
		let changed = worker.send.send_if_modified(|previous| {
			let games_changed = previous.games.as_ref() != games;
			if !games_changed
				&& previous.roster == roster
				&& previous.corner == corner
				&& previous.opacity == opacity
				&& previous.scale == scale
				&& previous.quality == quality
				&& previous.running.as_ref() == running
			{
				return false;
			}
			if games_changed {
				previous.games = games.into();
			}
			previous.roster = roster;
			previous.corner = corner;
			previous.opacity = opacity;
			previous.scale = scale;
			previous.quality = quality;
			if previous.running.as_ref() != running {
				previous.running = running.cloned();
			}
			true
		});
		if changed {
			worker.thread.unpark();
		}
	}
}

impl Drop for Overlay {
	fn drop(&mut self) {
		self.stop();
	}
}

const POLL: Duration = Duration::from_millis(125);

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn removed_games_stay_hidden_after_updates_but_explicit_paths_can_be_added_again() {
		let mut games = vec![RegisteredGame {
			executable: "c:/roblox/v1/robloxplayerbeta.exe".into(),
			name: "ROBLOX".into(),
			application: Some(model::Id(363445589247131668)),
			hidden: true,
			last_played: None,
		}];
		let new_path = "c:/roblox/v2/robloxplayerbeta.exe";
		assert!(!detected(new_path, &games, None));
		assert!(!detected("c:/roblox/v3/roblox.exe", &games, None));
		games.push(RegisteredGame {
			executable: new_path.into(),
			hidden: false,
			..games[0].clone()
		});
		assert!(detected(new_path, &games, None));
		let mut legacy = RegisteredGame {
			executable: "gh.exe".into(),
			application: Some(model::Id(12)),
			..games[1].clone()
		};
		let cli = "c:/github/gh.exe";
		assert!(!detected(cli, std::slice::from_ref(&legacy), None));
		legacy.application = None;
		assert!(detected(cli, &[legacy], None));
	}

	#[test]
	fn only_the_foreground_executable_counts_and_hidden_overrides_matching() {
		assert!(detected(r"C:\Games\RobloxPlayerBeta.EXE", &[], None));
		assert!(!detected(r"C:\Games\RobloxPlayerLauncher.exe", &[], None));
		assert!(!detected(r"C:\Games\cs2.exe\notepad.exe", &[], None));
		let mut game = RegisteredGame {
			executable: "c:/games/custom.exe".into(),
			name: "Test".into(),
			hidden: false,
			application: None,
			last_played: None,
		};
		assert!(detected(
			r"C:\Games\Custom.exe",
			std::slice::from_ref(&game),
			None
		));
		assert!(!detected(
			"d:/other/custom.exe",
			std::slice::from_ref(&game),
			None
		));
		game.hidden = true;
		game.executable = "cs2.exe".into();
		assert!(!detected("c:/games/cs2.exe", &[game], None));
		let current = RunningGame {
			executable: "c:/games/new.exe".into(),
			name: "New".into(),
			application: None,
			renamed: false,
		};
		assert!(detected("c:/games/new.exe", &[], Some(&current)));
		assert!(!detected("c:/else/new.exe", &[], Some(&current)));
	}
}
