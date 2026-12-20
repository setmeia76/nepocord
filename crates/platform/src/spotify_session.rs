//! Owner-only playback preview from Windows media controls. Never use a
//! window title, the existence of a process or a browser session as playback.
use windows::{
	Media::Control::{
		GlobalSystemMediaTransportControlsSessionManager as Manager,
		GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
	},
	Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

#[derive(Default)]
pub struct Players {
	pub spotify: Option<(String, Option<String>)>,
	pub spotifast: bool,
	pub spotifast_track: Option<(String, Option<String>)>,
}

fn spotifast_source(id: &str) -> bool {
	let base = id.rsplit(['/', '\\']).next().unwrap_or_default();
	base.eq_ignore_ascii_case("spotifast.exe") || id.eq_ignore_ascii_case("spotifast")
}

#[allow(unsafe_code)]
fn has_controls() -> bool {
	use windows::{Win32::UI::WindowsAndMessaging::FindWindowW, core::w};
	// SAFETY: these literals match fastframe-now-playing's hidden control window.
	unsafe { FindWindowW(w!("spotifastMediaControls"), w!("Spotifast")) }.is_ok()
}

fn spotify_source(id: &str) -> bool {
	let base = id.rsplit(['/', '\\']).next().unwrap_or_default();
	base.eq_ignore_ascii_case("Spotify.exe")
		|| id.eq_ignore_ascii_case("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")
		|| id.eq_ignore_ascii_case("Spotify")
}

fn text(value: windows::core::HSTRING) -> Option<String> {
	let value: String = value
		.to_string_lossy()
		.chars()
		.filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
		.take(128)
		.collect();
	let value = value.trim();
	(!value.is_empty()).then(|| value.to_owned())
}

async fn current(players: &mut Players, linked: bool) -> Option<()> {
	let manager = Manager::RequestAsync().ok()?.await.ok()?;
	let sessions = manager.GetSessions().ok()?;
	for i in 0..sessions.Size().ok()?.min(32) {
		let Ok(session) = sessions.GetAt(i) else {
			continue;
		};
		let Ok(id) = session.SourceAppUserModelId() else {
			continue;
		};
		let id = id.to_string_lossy();
		let fast = spotifast_source(&id);
		if fast {
			players.spotifast = true;
		} else if linked || !spotify_source(&id) {
			continue;
		}
		let playing = || {
			session
				.GetPlaybackInfo()
				.and_then(|info| info.PlaybackStatus())
				.ok()
				== Some(Status::Playing)
		};
		if !playing() {
			continue;
		}
		let Ok(op) = session.TryGetMediaPropertiesAsync() else {
			continue;
		};
		let Ok(media) = op.await else { continue };
		if !playing() {
			continue;
		}
		if let Some(title) = media.Title().ok().and_then(text) {
			let track = (title, media.Artist().ok().and_then(text));
			if fast {
				players.spotifast_track = Some(track);
				break;
			}
			players.spotify = Some(track);
		}
	}
	None
}

/// Called only on a Tokio blocking worker. Keep the entire WinRT operation
/// and its apartment on that thread, with a timeout for unresponsive players.
#[allow(unsafe_code)]
pub fn playing(linked: bool) -> Players {
	let mut data = Players {
		spotifast: has_controls(),
		..Default::default()
	};
	let _ = read(&mut data, linked);
	data
}

#[allow(unsafe_code)]
fn read(data: &mut Players, linked: bool) -> Option<()> {
	struct Apartment;
	impl Drop for Apartment {
		fn drop(&mut self) {
			// SAFETY: paired with the successful initialization below on this same thread.
			unsafe { RoUninitialize() }
		}
	}
	// SAFETY: blocking worker in a multithreaded apartment. All interfaces
	// drop inside block_on, before Apartment. Incompatible apartments opt out.
	unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
	let _apartment = Apartment;
	tokio::runtime::Handle::try_current().ok()?.block_on(async {
		tokio::time::timeout(std::time::Duration::from_secs(2), current(data, linked))
			.await
			.ok()
			.flatten()
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn exact_spotifast_session_names_only() {
		assert!(spotifast_source(r"C:\Apps\Spotifast.exe"));
		assert!(spotifast_source("SPOTIFAST"));
		for app in [
			"FakeSpotifast.exe",
			"Spotifast-Setup.exe",
			"Spotify.exe",
			"firefox.exe",
			"Spotifast.exe.bak",
		] {
			assert!(!spotifast_source(app));
		}
	}
	#[test]
	fn only_spotify_sessions_are_eligible() {
		assert!(spotify_source(r"C:\Users\Test\Spotify.exe"));
		assert!(spotify_source(
			"SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
		));
		for other in [
			"Chrome.exe",
			"spotify.exe.exe",
			"FakeSpotify.exe",
			"SpotifyHelper.exe",
		] {
			assert!(!spotify_source(other));
		}
	}
}
