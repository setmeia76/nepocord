//! Window-local device indicator. Never enters account presence or the gateway.
use eframe::egui;
use model::studio::BatteryReading;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

#[derive(Default)]
pub(super) struct Monitor {
	pending: Option<oneshot::Receiver<Option<Vec<BatteryReading>>>>,
	next: Option<Instant>,
}

impl Monitor {
	pub(super) fn poll(
		&mut self,
		runtime: &tokio::runtime::Runtime,
		ctx: &egui::Context,
		view: &mut ui::MessagingUi,
		visible: bool,
	) {
		if !visible || !view.studio.battery_indicator {
			self.pending = None;
			self.next = None;
			view.battery_levels.clear();
			return;
		}
		if let Some(rx) = self.pending.as_mut() {
			let result = match rx.try_recv() {
				Ok(data) => data,
				Err(oneshot::error::TryRecvError::Empty) => return,
				Err(_) => None,
			};
			self.pending = None;
			// The helper only records changes and a 20-minute heartbeat.
			let delay = if result.is_some() { 30 } else { 60 };
			self.next = Some(Instant::now() + Duration::from_secs(delay));
			let levels = result.unwrap_or_default();
			if view.battery_levels != levels {
				view.battery_levels = levels;
				ctx.request_repaint();
			}
		}
		if let Some(left) = self
			.next
			.and_then(|t| t.checked_duration_since(Instant::now()))
		{
			ctx.request_repaint_after(left);
			return;
		}
		let (tx, rx) = oneshot::channel();
		self.pending = Some(rx);
		let ctx = ctx.clone();
		runtime.spawn_blocking(move || {
			if !tx.is_closed() && tx.send(platform::wireless_battery::current()).is_ok() {
				ctx.request_repaint();
			}
		});
	}
}
