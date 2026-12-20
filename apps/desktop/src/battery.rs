//! Window-local device indicator. Never enters account presence or the gateway.
use eframe::egui;
use model::studio::BatteryReading;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Monitor {
	pending: Option<oneshot::Receiver<Option<Vec<BatteryReading>>>>,
	next: Option<Instant>,
	last_success: Option<Instant>,
	retrying: bool,
}

impl Monitor {
	// A theme switch can temporarily occlude the window. Keep the last valid
	// strip until the next sample, without scheduling work while hidden.
	fn resume(&mut self, now: Instant, levels: &mut Vec<BatteryReading>) {
		if let Some(sample) = self.last_success
			&& (levels.is_empty() || now.duration_since(sample) > SAMPLE_INTERVAL + RETRY * 2)
		{
			// Either the view was recreated or the window was hidden long enough
			// for its cached sample to expire. Don't wait for the old timer.
			self.last_success = None;
			self.next = None;
			self.retrying = false;
			levels.clear();
		}
	}

	fn accept(
		&mut self,
		now: Instant,
		levels: &mut Vec<BatteryReading>,
		result: Option<Vec<BatteryReading>>,
	) -> bool {
		// Never drop a recent reading on a single missed controller lookup or
		// a transient file error. A second failure clears the strip normally.
		if !self.retrying && !levels.is_empty() && result.as_ref().is_none_or(Vec::is_empty) {
			self.retrying = true;
			self.next = Some(now + RETRY);
			return false;
		}
		self.retrying = false;
		let delay = if result.is_some() {
			SAMPLE_INTERVAL
		} else {
			Duration::from_secs(60)
		};
		self.next = Some(now + delay);
		let fresh = result.unwrap_or_default();
		self.last_success = (!fresh.is_empty()).then_some(now);
		if *levels == fresh {
			return false;
		}
		*levels = fresh;
		true
	}

	pub(super) fn poll(
		&mut self,
		runtime: &tokio::runtime::Runtime,
		ctx: &egui::Context,
		view: &mut ui::MessagingUi,
		visible: bool,
	) {
		if !view.studio.battery_indicator {
			*self = Self::default();
			view.battery_levels.clear();
			return;
		}
		if !visible {
			self.pending = None;
			if self.last_success.is_none() {
				// A helper launched while minimized should be found on restore.
				self.next = None;
			}
			return;
		}
		let now = Instant::now();
		self.resume(now, &mut view.battery_levels);
		if let Some(rx) = self.pending.as_mut() {
			let result = match rx.try_recv() {
				Ok(data) => data,
				Err(oneshot::error::TryRecvError::Empty) => return,
				Err(_) => None,
			};
			self.pending = None;
			if self.accept(now, &mut view.battery_levels, result) {
				ctx.request_repaint();
			}
		}
		if let Some(left) = self.next.and_then(|t| t.checked_duration_since(now)) {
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

#[cfg(test)]
mod tests {
	use super::*;

	fn sample() -> Vec<BatteryReading> {
		vec![BatteryReading {
			name: "Mouse".into(),
			percent: 42,
			charging: false,
			minutes: 2,
		}]
	}

	#[test]
	fn short_occlusion_preserves_levels_but_stale_or_recreated_views_refresh() {
		let mut monitor = Monitor::default();
		let mut levels = vec![];
		let now = Instant::now();
		assert!(monitor.accept(now, &mut levels, Some(sample())));
		monitor.resume(now + RETRY, &mut levels);
		assert_eq!(levels, sample());
		assert_eq!(monitor.next, Some(now + SAMPLE_INTERVAL));
		levels.clear();
		monitor.resume(now + RETRY, &mut levels);
		assert!(monitor.next.is_none());
		assert!(monitor.accept(now + RETRY, &mut levels, Some(sample())));
		monitor.resume(now + SAMPLE_INTERVAL * 3, &mut levels);
		assert!(levels.is_empty() && monitor.next.is_none());
	}

	#[test]
	fn hiding_suspends_work_without_resetting_the_strip_and_opt_out_clears_it() {
		let runtime = tokio::runtime::Builder::new_current_thread()
			.build()
			.unwrap();
		let ctx = egui::Context::default();
		let mut view = ui::MessagingUi::default();
		let mut monitor = Monitor::default();
		monitor.accept(Instant::now(), &mut view.battery_levels, Some(sample()));
		monitor.poll(&runtime, &ctx, &mut view, false);
		assert!(monitor.pending.is_none());
		monitor.poll(&runtime, &ctx, &mut view, true);
		assert_eq!(view.battery_levels, sample());
		assert!(monitor.pending.is_none());
		view.studio.battery_indicator = false;
		monitor.poll(&runtime, &ctx, &mut view, true);
		assert!(view.battery_levels.is_empty() && monitor.next.is_none());
	}

	#[test]
	fn temporary_failure_rechecks_once_without_flickering() {
		let mut monitor = Monitor::default();
		let mut levels = vec![];
		let now = Instant::now();
		monitor.accept(now, &mut levels, Some(sample()));
		let due = now + SAMPLE_INTERVAL;
		assert!(!monitor.accept(due, &mut levels, Some(vec![])));
		assert_eq!(monitor.next, Some(due + RETRY));
		assert_eq!(levels, sample());
		assert!(!monitor.accept(due + RETRY, &mut levels, Some(sample())));
		let due = due + RETRY + SAMPLE_INTERVAL;
		assert!(!monitor.accept(due, &mut levels, None));
		assert!(monitor.accept(due + RETRY, &mut levels, None));
		assert!(levels.is_empty());
	}
}
