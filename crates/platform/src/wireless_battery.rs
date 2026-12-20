//! Local, read-only integration with cngksy/wireless-battery (history and last-readings formats).
//! Its history is sparse (up to 20 minutes between identical readings).
//! Do not show file names: they can contain hardware identifiers.
use model::studio::BatteryReading;
use std::{io::Read, path::Path, time::SystemTime};

const MAX_BYTES: u64 = 64 * 1024;
const MAX_AGE_MS: u64 = 30 * 60_000;

fn reading(bytes: &[u8], now: u64) -> Option<BatteryReading> {
	let rows: serde_json::Value = serde_json::from_slice(bytes).ok()?;
	let row = rows.as_array()?.last()?;
	let age = now.checked_sub(row.get("t")?.as_u64()?)?;
	let percent = row.get("c")?.as_u64()?;
	if age > MAX_AGE_MS || percent > 100 {
		return None;
	}
	let charging = row
		.get("ch")
		.is_some_and(|v| v.as_bool() == Some(true) || v.as_u64() == Some(1));
	Some(BatteryReading {
		name: String::new(),
		percent: percent as u8,
		charging,
		minutes: (age / 60_000) as u8,
	})
}

fn ordinary(meta: &std::fs::Metadata) -> bool {
	#[cfg(windows)]
	{
		use std::os::windows::fs::MetadataExt;
		// Skip junctions, cloud placeholders and other reparse points.
		if meta.file_attributes() & 0x400 != 0 {
			return false;
		}
	}
	!meta.is_symlink()
}

// Map already enumerated file names to the display names in remembered.rs.
// Device keys never become paths, UI strings or persistent Nepocord state.
fn device_names(app: &Path) -> Vec<(String, String)> {
	let path = app.join("last-readings.json");
	if !path
		.symlink_metadata()
		.is_ok_and(|m| m.is_file() && ordinary(&m) && m.len() <= MAX_BYTES)
	{
		return vec![];
	}
	let mut bytes = Vec::new();
	let Ok(file) = std::fs::File::open(path) else {
		return vec![];
	};
	if file.take(MAX_BYTES + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > MAX_BYTES {
		return vec![];
	}
	let Ok(rows) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) else {
		return vec![];
	};
	rows.iter()
		.take(128)
		.filter_map(|row| {
			let key = row.get("key")?.as_str()?;
			if key.is_empty() || key.len() > 512 {
				return None;
			}
			let stem = key
				.chars()
				.map(|c| {
					if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
						c
					} else {
						'_'
					}
				})
				.collect();
			let name: String = row
				.get("name")?
				.as_str()?
				.chars()
				.filter(|c| {
					!c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
				})
				.take(48)
				.collect();
			Some((stem, name.trim().to_owned()))
		})
		.collect()
}

fn load(root: &Path, now: u64) -> Vec<BatteryReading> {
	let app = root.join("Wireless Battery");
	let history = app.join("history");
	for directory in [&app, &history] {
		if !directory
			.symlink_metadata()
			.is_ok_and(|m| m.is_dir() && ordinary(&m))
		{
			return vec![];
		}
	}
	let Ok(files) = std::fs::read_dir(history) else {
		return vec![];
	};
	let mut paths: Vec<_> = files
		.take(64)
		.flatten()
		.map(|file| file.path())
		.filter(|p| p.extension().is_some_and(|s| s == "json"))
		.filter(|p| {
			p.symlink_metadata()
				.is_ok_and(|m| m.is_file() && ordinary(&m) && m.len() <= MAX_BYTES)
		})
		.collect();
	let names = device_names(&app);
	let position = |path: &Path| {
		path.file_stem()
			.and_then(|s| s.to_str())
			.and_then(|stem| names.iter().position(|(key, _)| key == stem))
	};
	paths.sort_unstable();
	paths.sort_by_key(|path| position(path).unwrap_or(usize::MAX));
	let mut bytes = Vec::new();
	paths
		.iter()
		.take(32)
		.filter_map(|path| {
			bytes.clear();
			std::fs::File::open(path)
				.ok()?
				.take(MAX_BYTES + 1)
				.read_to_end(&mut bytes)
				.ok()?;
			if bytes.len() as u64 > MAX_BYTES {
				return None;
			}
			let mut item = reading(&bytes, now)?;
			if let Some(index) = position(path) {
				item.name.clone_from(&names[index].1);
			}
			Some(item)
		})
		.take(6)
		.collect()
}

/// None means the application is closed. An empty list means no recent reading.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn current() -> Option<Vec<BatteryReading>> {
	use windows::{Win32::UI::WindowsAndMessaging::FindWindowW, core::w};
	// Match the controller by class, as the helper's own second-instance
	// check does. A caption change or an in-progress repaint must not hide it.
	// SAFETY: static NUL-terminated class name. No window messages are sent.
	unsafe { FindWindowW(w!("WirelessBatteryController"), None) }.ok()?;
	let now = SystemTime::now()
		.duration_since(SystemTime::UNIX_EPOCH)
		.ok()?
		.as_millis() as u64;
	Some(std::env::var_os("LOCALAPPDATA").map_or_else(Vec::new, |p| load(Path::new(&p), now)))
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn rejects_stale_future_invalid_or_incomplete_readings() {
		let valid = br#"[{"t":1,"c":14,"ch":1},{"t":500,"c":0,"ch":false}]"#;
		let sample = reading(valid, 500 + 20 * 60_000).unwrap();
		assert_eq!(
			(sample.percent, sample.minutes, sample.charging),
			(0, 20, false)
		);
		assert!(reading(valid, 500 + MAX_AGE_MS + 1).is_none());
		assert!(reading(valid, 499).is_none());
		for bad in [
			"[]",
			"[",
			"[{}]",
			r#"[{"t":1,"c":-1}]"#,
			r#"[{"t":1,"c":101}]"#,
		] {
			assert!(reading(bad.as_bytes(), 5).is_none());
		}
	}
	#[test]
	fn matches_display_names_without_inserting_keys_or_paths_into_the_ui() {
		let root = tempfile::tempdir().unwrap();
		let app = root.path().join("Wireless Battery");
		let dir = app.join("history");
		std::fs::create_dir_all(&dir).unwrap();
		let sample = r#"[{"t":1000,"c":68,"ch":1}]"#;
		std::fs::write(dir.join("bt_12_34.json"), sample).unwrap();
		std::fs::write(dir.join("another_secret.json"), sample).unwrap();
		std::fs::write(
			app.join("last-readings.json"),
			r#"[{"key":"bt:12:34","name":"  Head\nset\u202e "},{"key":"../other","name":"ignored"}]"#,
		)
		.unwrap();
		let devices = load(root.path(), 1000);
		assert_eq!(devices.len(), 2);
		assert_eq!(devices[0].name, "Headset");
		assert_eq!(devices[1].name, "");
	}
	#[test]
	fn history_is_bounded_and_never_modified() {
		let root = tempfile::tempdir().unwrap();
		let dir = root.path().join("Wireless Battery").join("history");
		std::fs::create_dir_all(&dir).unwrap();
		let entry = r#"[{"t":1000,"c":68,"ch":1}]"#;
		std::fs::write(dir.join("a.tmp"), entry).unwrap();
		std::fs::write(
			dir.join("large.json"),
			format!("{entry}{}", " ".repeat(MAX_BYTES as usize)),
		)
		.unwrap();
		assert!(load(root.path(), 1000).is_empty());
		for i in 0..9 {
			std::fs::write(dir.join(format!("bt_{i}.json")), entry).unwrap();
		}
		let levels = load(root.path(), 1000);
		assert_eq!(levels.len(), 6);
		assert!(levels.iter().all(|x| x.percent == 68 && x.charging));
		assert_eq!(
			std::fs::read_to_string(dir.join("bt_0.json")).unwrap(),
			entry
		);
	}
}
