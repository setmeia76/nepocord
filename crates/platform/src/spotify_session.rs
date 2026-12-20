//! Owner-only playback preview from Windows media controls. Never use a
//! window title, the existence of a process or a browser session as playback.
use std::time::{Duration, Instant};
use windows::{
	Media::Control::{
		GlobalSystemMediaTransportControlsSessionManager as Manager,
		GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
		GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
	},
	Storage::Streams::DataReader,
	Win32::{
		Media::Audio::Endpoints::IAudioMeterInformation,
		System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
	},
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

// The same session supplies the title and the optional visualizer cover.
async fn current(players: &mut Players, linked: bool) -> Option<Properties> {
	let mut selected = None;
	let request: windows_future::IAsyncOperation<Manager> = Manager::RequestAsync().ok()?;
	let manager = request.await.ok()?;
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
			selected = Some(media);
			if fast {
				players.spotifast_track = Some(track);
				break;
			}
			players.spotify = Some(track);
		}
	}
	selected
}

struct Apartment;
impl Apartment {
	#[allow(unsafe_code)]
	fn enter() -> Option<Self> {
		// SAFETY: this worker is allowed to initialize an MTA. Incompatible apartments opt out.
		unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
		Some(Self)
	}
}
impl Drop for Apartment {
	#[allow(unsafe_code)]
	fn drop(&mut self) {
		// SAFETY: paired with the successful initialization above on this same thread.
		unsafe { RoUninitialize() }
	}
}

/// Called only on a Tokio blocking worker. Keep the entire WinRT operation
/// and its apartment on that thread, with a timeout for unresponsive players.
pub fn playing(linked: bool) -> Players {
	let mut data = Players {
		spotifast: has_controls(),
		..Default::default()
	};
	if let Some(_apartment) = Apartment::enter()
		&& let Ok(runtime) = tokio::runtime::Handle::try_current()
	{
		runtime.block_on(async {
			let _ = tokio::time::timeout(Duration::from_secs(2), current(&mut data, linked)).await;
		});
	}
	data
}

const MAX_ART: u64 = 2 * 1024 * 1024;

fn image_size(n: u64) -> Option<u32> {
	(1..=MAX_ART).contains(&n).then_some(n as u32)
}

async fn artwork(properties: &Properties) -> Option<Vec<u8>> {
	let stream = properties
		.Thumbnail()
		.ok()?
		.OpenReadAsync()
		.ok()?
		.await
		.ok()?;
	let size = image_size(stream.Size().ok()?)?;
	let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
	if reader.LoadAsync(size).ok()?.await.ok()? != size {
		return None;
	}
	let mut bytes = vec![0; size as usize];
	reader.ReadBytes(&mut bytes).ok()?;
	Some(bytes)
}

#[derive(PartialEq, Eq)]
struct Song {
	fast: bool,
	track: (String, Option<String>),
	album: Option<String>,
}

async fn song() -> Option<(Song, Properties)> {
	let mut players = Players::default();
	let properties = current(&mut players, false).await?;
	let id = Song {
		fast: players.spotifast_track.is_some(),
		track: players.spotifast_track.or(players.spotify)?,
		album: properties.AlbumTitle().ok().and_then(text),
	};
	Some((id, properties))
}

// Query the per-application scalar peak on render devices only. There is no
// loopback stream, microphone, sample buffer, or fallback to the entire mix.
#[allow(unsafe_code)]
fn meters(fast: bool) -> Vec<IAudioMeterInformation> {
	use windows::{
		Win32::{
			Media::Audio::{
				AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
				IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
			},
			System::{
				Com::{CLSCTX_ALL, CoCreateInstance},
				RemoteDesktop::ProcessIdToSessionId,
			},
		},
		core::Interface,
	};
	let mut meters = Vec::new();
	// SAFETY: called on the same initialized MTA thread that owns these COM
	// interfaces. Session IDs are written to local u32s and indices are bounded.
	unsafe {
		let mut owner = 0;
		if ProcessIdToSessionId(std::process::id(), &mut owner).is_err() {
			return meters;
		}
		let Ok(devices) =
			CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
				.and_then(|e| e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE))
		else {
			return meters;
		};
		for i in 0..devices.GetCount().unwrap_or_default().min(8) {
			let Ok(sessions) = devices
				.Item(i)
				.and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
				.and_then(|m| m.GetSessionEnumerator())
			else {
				continue;
			};
			for j in 0..sessions.GetCount().unwrap_or_default().min(64) {
				let Ok(session) = sessions.GetSession(j) else {
					continue;
				};
				if session.GetState().ok() != Some(AudioSessionStateActive) {
					continue;
				}
				let Ok(pid) = session
					.cast::<IAudioSessionControl2>()
					.and_then(|s| s.GetProcessId())
				else {
					continue;
				};
				let mut user = 0;
				if pid == 0 || ProcessIdToSessionId(pid, &mut user).is_err() || user != owner {
					continue;
				}
				let Some(path) = crate::processes::image_path(pid) else {
					continue;
				};
				if matches_player(fast, &path)
					&& let Ok(meter) = session.cast::<IAudioMeterInformation>()
				{
					meters.push(meter);
					if meters.len() == 8 {
						return meters;
					}
				}
			}
		}
	}
	meters
}

fn matches_player(fast: bool, path: &str) -> bool {
	if fast {
		spotifast_source(path)
	} else {
		spotify_source(path)
	}
}

#[allow(unsafe_code)]
fn peak(meters: &[IAudioMeterInformation]) -> f32 {
	meters
		.iter()
		.filter_map(|meter| {
			// SAFETY: GetPeakValue only reads a scalar from this thread's live COM object.
			unsafe { meter.GetPeakValue() }
				.ok()
				.filter(|x| x.is_finite())
		})
		.fold(0.0_f32, f32::max)
		.min(1.0)
}

/// Run only on a dedicated Tokio blocking worker while the music theme is
/// visible. None means stopped, empty bytes mean playing without artwork.
/// Session/thumbnail queries are separate from the inexpensive meter samples.
pub fn monitor_music(
	mut running: impl FnMut() -> bool,
	mut cover: impl FnMut(Option<Vec<u8>>),
	mut level: impl FnMut(f32),
) {
	let (Some(_apartment), Ok(runtime)) =
		(Apartment::enter(), tokio::runtime::Handle::try_current())
	else {
		cover(None);
		level(0.);
		return;
	};
	let mut previous: Option<Song> = None;
	let mut retry_art = false;
	let mut active = Vec::new();
	let mut next = Instant::now();
	let mut renew_meters = next;
	let mut heard_audio = false;
	while running() {
		if Instant::now() >= next {
			let current = runtime.block_on(async {
				tokio::time::timeout(Duration::from_secs(2), song())
					.await
					.ok()
					.flatten()
			});
			if !running() {
				break;
			}
			match current {
				Some((id, props)) => {
					let changed = previous.as_ref() != Some(&id);
					if changed || retry_art {
						let art = runtime.block_on(async {
							tokio::time::timeout(Duration::from_secs(1), artwork(&props))
								.await
								.ok()
								.flatten()
						});
						if !running() {
							break;
						}
						// Allow one delayed artwork refresh when SMTC publishes
						// the song before its thumbnail. Never reload per frame.
						retry_art = changed && art.is_none();
						if changed || art.is_some() {
							cover(Some(art.unwrap_or_default()));
						}
					}
					// Reuse live session controls. Refresh after silence so a device
					// switch (e.g. connecting a headset) is picked up promptly.
					if changed || !heard_audio || Instant::now() >= renew_meters {
						active = meters(id.fast);
						renew_meters = Instant::now() + Duration::from_secs(15);
					}
					heard_audio = false;
					previous = Some(id);
				}
				None => {
					if previous.take().is_some() {
						cover(None);
						level(0.);
					}
					active.clear();
					retry_art = false;
				}
			}
			next = Instant::now() + Duration::from_secs(2);
		}
		if previous.is_some() {
			let value = peak(&active);
			heard_audio |= value > 0.0;
			level(value);
		}
		std::thread::sleep(Duration::from_millis(if active.is_empty() {
			200
		} else {
			60
		}));
	}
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

	#[test]
	fn meter_rejects_other_apps_and_mismatched_player() {
		assert!(matches_player(true, r"C:\Apps\Spotifast.exe"));
		assert!(matches_player(false, r"C:\Apps\Spotify.exe"));
		assert!(!matches_player(true, r"C:\Apps\Spotify.exe"));
		assert!(!matches_player(false, r"C:\Apps\Spotifast.exe"));
		assert!(!matches_player(false, "firefox.exe"));
		assert_eq!(peak(&[]), 0.0);
	}
	#[test]
	fn rejects_empty_and_oversize_artwork_before_allocation() {
		assert_eq!(image_size(0), None);
		assert_eq!(image_size(125), Some(125));
		assert_eq!(image_size(MAX_ART), Some(MAX_ART as u32));
		assert_eq!(image_size(MAX_ART + 1), None);
		assert_eq!(image_size(u64::MAX), None);
	}
}
