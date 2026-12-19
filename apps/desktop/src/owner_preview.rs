//! Local-only account popup preview. No network sender, persistence or
//! background timer while the popup is closed.
use eframe::egui;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use ui::OwnerPreview;

#[derive(Default)]
pub(super) struct Probe {
	scope: Option<(u64, bool, bool)>,
	pending: Option<oneshot::Receiver<OwnerPreview>>,
	next: Option<Instant>,
}

impl Probe {
	pub(super) fn poll(
		&mut self,
		runtime: &tokio::runtime::Runtime,
		ctx: &egui::Context,
		state: &client_core::State,
		view: &mut ui::MessagingUi,
	) {
		let scope = view
			.preview_scope(state)
			.map(|(generation, game)| (generation, game, view.own_music.is_none()))
			.filter(|&(_, game, music)| game || music)
			.filter(|_| ctx.input(|i| i.focused && i.viewport().minimized != Some(true)));
		if self.scope != scope {
			*self = Self {
				scope,
				..Self::default()
			};
			view.owner_preview = OwnerPreview::default();
			ctx.request_repaint();
		}
		let Some((_, local_game, local_music)) = scope else {
			return;
		};
		if let Some(rx) = self.pending.as_mut() {
			let latest = match rx.try_recv() {
				Ok(result) => result,
				Err(oneshot::error::TryRecvError::Empty) => return,
				Err(_) => OwnerPreview::default(),
			};
			self.pending = None;
			self.next = Some(Instant::now() + Duration::from_secs(4));
			if view.owner_preview != latest {
				view.owner_preview = latest;
				ctx.request_repaint();
			}
		}
		if let Some(left) = self
			.next
			.and_then(|at| at.checked_duration_since(Instant::now()))
		{
			ctx.request_repaint_after(left);
			return;
		}
		let registered = local_game.then(|| view.registered_games.clone());
		let (tx, rx) = oneshot::channel();
		self.pending = Some(rx);
		let ctx = ctx.clone();
		runtime.spawn_blocking(move || {
			let game = registered
				.as_deref()
				.and_then(super::game_activity::local_game);
			let track = local_music
				.then(platform::spotify_session::playing)
				.flatten();
			let _ = tx.send(OwnerPreview { game, track });
			ctx.request_repaint();
		});
	}
}
