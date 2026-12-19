//! Local studio samples. Decode, resample and persist off the UI and device threads.
use eframe::egui;
use model::studio::{self, LocalClip, MAX_AUDIO, SLOTS};
use std::{
	fs,
	io::{self, Read, Write},
	path::{Path, PathBuf},
	sync::{Arc, mpsc},
};

const INVALID: &str = "clip-invalid";
const IO: &str = "clip-error";
const LIMIT: usize = 4 * 1024 * 1024;
const RATE: usize = 48000;

#[derive(Default)]
pub(super) struct Library {
	loaded: bool,
	pending: Option<mpsc::Receiver<Option<&'static str>>>,
}

impl Library {
	pub(super) fn poll(
		&mut self,
		runtime: &tokio::runtime::Runtime,
		window: &Arc<winit::window::Window>,
		ctx: &egui::Context,
		ui: &mut ui::MessagingUi,
	) {
		if let Some(rx) = &self.pending {
			ui.sound_result = match rx.try_recv() {
				Ok(status) => status,
				Err(mpsc::TryRecvError::Empty) => return,
				Err(_) => Some(IO),
			};
			self.pending = None;
			ui.sound_busy = false;
		}
		let action = if self.loaded {
			let Some(action) = ui.sound_action.take() else {
				return;
			};
			Some(action)
		} else {
			self.loaded = true;
			None
		};
		let _guard = runtime.enter();
		let select = matches!(action, Some((_, false)))
			.then(|| platform::save::sound_source(window.clone()));
		let ctx = ctx.clone();
		let (tx, rx) = mpsc::channel();
		self.pending = Some(rx);
		ui.sound_busy = true;
		ui.sound_result = None;
		runtime.spawn(async move {
			let source = if let Some(pick) = select {
				pick.await
			} else {
				None
			};
			let result = tokio::task::spawn_blocking(move || {
				let dir = local_store::data_dir().map_err(|_| IO)?.join("sounds");
				match action {
					None => {
						load(&dir);
						Ok(None)
					}
					Some((slot, true)) => {
						remove(&dir, slot)?;
						Ok(Some("clip-removed"))
					}
					Some((slot, false)) => {
						if let Some(file) = source {
							let clip = decode(&file)?;
							save(&dir, slot, &clip)?;
							studio::set_audio(slot, Some(clip));
							Ok(Some("clip-ok"))
						} else {
							Ok(None)
						}
					}
				}
			})
			.await
			.unwrap_or(Err(IO))
			.unwrap_or_else(Some);
			let _ = tx.send(result);
			ctx.request_repaint();
		});
	}
}

fn path(dir: &Path, slot: usize) -> PathBuf {
	dir.join(format!("slot-{slot}.pcm"))
}

fn read(file: &Path, max: usize) -> Result<Vec<u8>, &'static str> {
	let meta = file.symlink_metadata().map_err(|_| IO)?;
	if !meta.is_file() || meta.len() > max as u64 {
		return Err(INVALID);
	}
	let mut data = Vec::new();
	fs::File::open(file)
		.and_then(|f| f.take(max as u64 + 1).read_to_end(&mut data))
		.map_err(|_| IO)?;
	if data.is_empty() || data.len() > max {
		return Err(INVALID);
	}
	Ok(data)
}

fn unpack(data: &[u8]) -> Option<LocalClip> {
	let (&size, body) = data.split_first()?;
	let (label, samples) = body.split_at_checked(size.into())?;
	let name = std::str::from_utf8(label).ok()?;
	if name.trim().is_empty()
		|| name.chars().count() > 30
		|| name.chars().any(char::is_control)
		|| samples.is_empty()
		|| samples.len() > 2 * MAX_AUDIO
		|| samples.len() % 2 != 0
	{
		return None;
	}
	Some(LocalClip {
		name: name.into(),
		pcm: samples
			.chunks_exact(2)
			.map(|p| i16::from_le_bytes([p[0], p[1]]))
			.collect(),
	})
}
fn load(dir: &Path) {
	for slot in 0..SLOTS {
		if let Ok(bytes) = read(&path(dir, slot), 2 * MAX_AUDIO + 121)
			&& let Some(clip) = unpack(&bytes)
		{
			studio::set_audio(slot, Some(clip));
		}
	}
}

fn remove(dir: &Path, slot: usize) -> Result<(), &'static str> {
	match fs::remove_file(path(dir, slot)) {
		Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(IO),
		_ => studio::set_audio(slot, None),
	}
	Ok(())
}

fn save(dir: &Path, slot: usize, clip: &LocalClip) -> Result<(), &'static str> {
	fs::create_dir_all(dir).map_err(|_| IO)?;
	let temp = dir.join(format!(".{:016x}.tmp", getrandom::u64().map_err(|_| IO)?));
	let mut file = fs::File::create_new(&temp).map_err(|_| IO)?;
	let mut data = vec![clip.name.len() as u8];
	data.extend_from_slice(clip.name.as_bytes());
	data.extend(clip.pcm.iter().flat_map(|s| s.to_le_bytes()));
	let result = file.write_all(&data).and_then(|_| file.sync_all());
	drop(file);
	result
		.and_then(|_| fs::rename(&temp, path(dir, slot)))
		.map_err(|_| {
			let _ = fs::remove_file(temp);
			IO
		})
}

fn decode(file: &Path) -> Result<LocalClip, &'static str> {
	let bytes = read(file, LIMIT)?;
	let mut mono = Vec::new();
	let mut rate = 0;
	super::audio::decode_stream(
		Box::new(io::Cursor::new(bytes)),
		&|| true,
		&mut |samples, channels, hz, _| {
			if rate != 0 && rate != hz as usize {
				return Err(INVALID);
			}
			rate = hz as usize;
			if !(8000..=96000).contains(&rate)
				|| !(1..=2).contains(&channels)
				|| samples.len() % channels != 0
				|| mono.len() + samples.len() / channels > 4 * rate
				|| samples.iter().any(|v| !v.is_finite())
			{
				return Err(INVALID);
			}
			mono.extend(
				samples
					.chunks_exact(channels)
					.map(|frame| frame.iter().sum::<f32>() / channels as f32),
			);
			Ok(())
		},
	)
	.map_err(|_| INVALID)?;
	let pcm = resample(&mono, rate)?;
	let label: String = file
		.file_stem()
		.unwrap_or_default()
		.to_string_lossy()
		.chars()
		.filter(|ch| !ch.is_control())
		.take(30)
		.collect();
	let name = if label.trim().is_empty() {
		"Audio".into()
	} else {
		label
	};
	Ok(LocalClip { name, pcm })
}

fn resample(mono: &[f32], rate: usize) -> Result<Box<[i16]>, &'static str> {
	if !(8000..=96000).contains(&rate) || mono.len() > rate * 4 || mono.len() < 2 {
		return Err(INVALID);
	}
	let count = mono.len() * RATE / rate;
	Ok((0..count)
		.map(|i| {
			let n = i * rate / RATE;
			let frac = (i * rate % RATE) as f32 / RATE as f32;
			let next = mono[(n + 1).min(mono.len() - 1)];
			let fade = i.min(count - i - 1).min(144) as f32 / 144.;
			((mono[n] + (next - mono[n]) * frac).clamp(-1., 1.) * fade * 32767.) as i16
		})
		.collect())
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn duration_and_edges() {
		let data = resample(&vec![0.5; 32000], 8000).unwrap();
		assert_eq!(data.len(), MAX_AUDIO);
		assert_eq!((data[0], data[1000], data[MAX_AUDIO - 1]), (0, 16383, 0));
		assert!(resample(&vec![0.; 32001], 8000).is_err());
		assert!(resample(&[], 0).is_err());
	}
	#[test]
	fn validates_persisted_pcm() {
		assert!(unpack(&[2, b'a']).is_none());
		assert!(unpack(&[1, b'a', 0]).is_none());
		assert!(unpack(&[1, b'\n', 0, 0]).is_none());
		let clip = unpack(&[1, b'a', 0, 128]).unwrap();
		assert_eq!(clip.name, "a");
		assert_eq!(clip.sample(0), -1.);
	}
}
