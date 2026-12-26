//! A small set of thumbnails for the native game window. Reuse the account's
//! avatar worker and its validation and disk cache, even with the chat hidden.
use crate::avatars::AvatarWorker;
use client_core::{
	State,
	voice_overlay::{MAX_ROWS, Roster, avatar_key},
};
use eframe::egui;
use std::{
	collections::BTreeMap,
	sync::Arc,
	time::{Duration, Instant},
};

const SIDE: usize = 40;
type Pixels = Arc<[u8]>;

struct Thumbnail {
	pixels: Option<Pixels>,
	retry: Instant,
}

#[derive(Default)]
pub(crate) struct Art {
	entries: BTreeMap<String, Thumbnail>,
	scope: Option<(u64, model::Id)>,
}

fn thumbnail(image: &egui::ColorImage) -> Option<Pixels> {
	let [w, h] = image.resolution();
	if w == 0 || h == 0 || w.checked_mul(h)? != image.pixels().len() {
		return None;
	}
	let side = w.min(h);
	let mut dest = vec![0u8; SIDE * SIDE * 4];
	for y in 0..SIDE {
		for x in 0..SIDE {
			let at = |v: usize| ((v * 2 + 1) * side / (2 * SIDE)).min(side - 1);
			let i = ((h - side) / 2 + at(y)) * w + (w - side) / 2 + at(x);
			let offset = (y * SIDE + x) * 4;
			dest[offset..offset + 4].copy_from_slice(&image.pixels()[i].to_srgba_unmultiplied());
		}
	}
	Some(dest.into())
}
impl Art {
	pub(crate) fn accept(&mut self, key: &str, frame: Option<&egui::ColorImage>) -> bool {
		let Some(entry) = self.entries.get_mut(key) else {
			return false;
		};
		if entry.pixels.is_some() {
			return false;
		}
		entry.pixels = frame.and_then(thumbnail);
		entry.pixels.is_some()
	}
	pub(crate) fn decorate(
		&mut self,
		state: &State,
		roster: &mut Roster,
		prefs: &model::studio::Preferences,
		worker: Option<&AvatarWorker>,
		now: Instant,
	) {
		let scope = state
			.voice
			.active
			.as_ref()
			.map(|call| (state.generation, call.channel));
		if self.scope != scope {
			self.entries.clear();
			self.scope = scope;
		}
		let keys: Vec<_> = roster
			.rows
			.iter()
			.take(MAX_ROWS)
			.map(|r| avatar_key(state, r.user))
			.collect();
		self.entries
			.retain(|key, _| keys.iter().flatten().any(|k| k == key));
		for (row, key) in roster.rows.iter_mut().zip(keys) {
			if row.speaking {
				let look = state.speech_look(row.user, prefs);
				row.effect = look.effect;
				row.style = look.style;
			}
			let Some(key) = key else {
				continue;
			};
			let entry = self.entries.entry(key.clone()).or_insert(Thumbnail {
				pixels: None,
				retry: now,
			});
			if entry.pixels.is_none()
				&& now >= entry.retry
				&& let Some(worker) = worker
			{
				let requested =
					worker.has_inflight(&key) || worker.request_with_animation(key, false);
				entry.retry = now + Duration::from_secs(if requested { 30 } else { 3 });
			}
			row.avatar = entry.pixels.clone();
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn thumbnail_crops_center_and_keeps_rgba() {
		let mut image = egui::ColorImage::filled([3, 1], egui::Color32::BLUE);
		image[(1, 0)] = egui::Color32::RED;
		let pixels = thumbnail(&image).unwrap();
		assert_eq!(pixels.len(), 6400);
		assert!(pixels.chunks_exact(4).all(|rgba| rgba == [255, 0, 0, 255]));
		assert!(thumbnail(&egui::ColorImage::filled([0, 0], egui::Color32::BLUE)).is_none());
	}
}
