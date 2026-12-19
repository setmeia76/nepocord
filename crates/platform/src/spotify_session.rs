//! Owner-only playback preview from Windows media controls. Never use a
//! window title, the existence of a process or a browser session as playback.
use windows::{
	Media::Control::{
		GlobalSystemMediaTransportControlsSessionManager as Manager,
		GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
	},
	Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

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

async fn current() -> Option<(String, Option<String>)> {
	let manager = Manager::RequestAsync().ok()?.await.ok()?;
	let sessions = manager.GetSessions().ok()?;
	for i in 0..sessions.Size().ok()?.min(32) {
		let Ok(session) = sessions.GetAt(i) else {
			continue;
		};
		if !session
			.SourceAppUserModelId()
			.is_ok_and(|id| spotify_source(&id.to_string_lossy()))
		{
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
			return Some((title, media.Artist().ok().and_then(text)));
		}
	}
	None
}

/// Called only on a Tokio blocking worker. Keep the entire WinRT operation
/// and its apartment on that thread, with a timeout for unresponsive players.
#[allow(unsafe_code)]
pub fn playing() -> Option<(String, Option<String>)> {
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
		tokio::time::timeout(std::time::Duration::from_secs(2), current())
			.await
			.ok()
			.flatten()
	})
}

#[cfg(test)]
mod tests {
	use super::*;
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
