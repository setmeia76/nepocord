//! Sidebar readout. Never draw it in a profile, popover or activity list.
use crate::{MessagingUi, design};
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use model::studio::BatteryReading;

// Community themes can use transparent hover fills or supply a text
// color that disappears against their own battery tile.
fn readable(surface: Color32, ink: Color32, minimum: f32) -> Color32 {
	let bg = design::luminance(surface) + 0.05;
	let fg = design::luminance(surface.blend(ink)) + 0.05;
	if bg.max(fg) >= minimum * bg.min(fg) {
		ink
	} else if 1.05 / bg >= bg / 0.05 {
		Color32::WHITE
	} else {
		Color32::BLACK
	}
}

fn cells(width: f32, count: usize) -> usize {
	if width >= 370. {
		count.min(3)
	} else {
		count.min(2)
	}
}

impl MessagingUi {
	pub(super) fn battery_strip(&self, ui: &mut egui::Ui) {
		if !self.studio.battery_indicator || self.battery_levels.is_empty() {
			return;
		}
		let levels = &self.battery_levels;
		let cols = cells(ui.available_width(), levels.len());
		let width = (ui.available_width() - (cols - 1) as f32 * 4.) / cols as f32;
		for (row, chunk) in levels.chunks(cols).enumerate() {
			ui.horizontal(|ui| {
				ui.spacing_mut().item_spacing.x = 4.;
				for (col, reading) in chunk.iter().enumerate() {
					self.battery_cell(ui, width, row * cols + col + 1, reading);
				}
			});
		}
	}

	fn battery_cell(&self, ui: &mut egui::Ui, width: f32, number: usize, r: &BatteryReading) {
		let colors = design::palette(ui);
		let (rect, response) =
			ui.allocate_exact_size(vec2(width, 28.), Sense::focusable_noninteractive());
		let p = ui.painter().with_clip_rect(rect);
		let name = if r.name.is_empty() {
			format!("{} {number}", self.language.text("local-device"))
		} else {
			r.name.clone()
		};
		let charging = r.charging && r.percent < 100;
		let age = if r.minutes == 0 {
			self.language.text("local-now")
		} else {
			crate::i18n::translate_args("local-minutes", &[("count", &r.minutes.to_string())])
		};
		let mut description = format!("Wireless Battery · {name} · {}%", r.percent);
		if charging {
			description.push_str(" · ");
			description.push_str(&self.language.text("local-charge"));
		}
		description.push_str(" · ");
		description.push_str(&age);
		response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &description));
		let active = response.has_focus() || response.hovered();
		let mut surface = colors.raised.to_opaque();
		if active {
			surface = surface.blend(colors.hover);
		}
		let text = readable(surface, colors.text, 4.5);
		let strong = readable(surface, colors.text_strong, 4.5);
		let outline = readable(surface, colors.muted, 3.);
		p.rect_filled(rect, 7, surface);
		if response.has_focus() {
			p.rect_stroke(
				rect,
				7,
				Stroke::new(1.5, readable(surface, colors.accent, 3.)),
				StrokeKind::Inside,
			);
		}
		let tint = if charging || r.percent > 20 {
			colors.positive
		} else {
			colors.danger
		};
		let body = Rect::from_center_size(pos2(rect.left() + 16., rect.center().y), vec2(16., 10.));
		p.rect_stroke(body, 2, Stroke::new(1., outline), StrokeKind::Inside);
		p.rect_filled(
			Rect::from_center_size(body.right_center() + vec2(1., 0.), vec2(2., 4.)),
			1,
			outline,
		);
		let mut level = body.shrink(2.);
		level.set_width(level.width() * f32::from(r.percent) / 100.);
		p.rect_filled(level, 1, readable(surface, tint, 3.));
		if charging {
			let c = body.center();
			p.add(egui::Shape::line(
				vec![
					c + vec2(1., -6.),
					c + vec2(-2., 0.),
					c + vec2(2., 0.),
					c + vec2(-1., 6.),
				],
				Stroke::new(2., strong),
			));
		}
		let percent = p.text(
			rect.right_center() - vec2(7., 0.),
			Align2::RIGHT_CENTER,
			format!("{}%", r.percent),
			FontId::new(13., design::semibold_family(ui.ctx())),
			strong,
		);
		let left = rect.left() + 31.;
		let mut job = egui::text::LayoutJob::simple_singleline(
			name,
			FontId::new(12., design::medium_family(ui.ctx())),
			text,
		);
		job.wrap =
			egui::text::TextWrapping::truncate_at_width((percent.left() - left - 4.).max(1.));
		let label = p.layout_job(job);
		p.galley(
			pos2(left, rect.center().y - label.size().y / 2.),
			label,
			text,
		);
		if response.has_focus() {
			egui::Tooltip::for_widget(&response).show(|ui| {
				ui.label(description);
			});
		} else {
			response.on_hover_text(description);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn custom_theme_changes_cannot_hide_the_charge_label() {
		for surface in [Color32::BLACK, Color32::WHITE, Color32::from_gray(117)] {
			for ink in [surface, Color32::TRANSPARENT, Color32::from_white_alpha(32)] {
				let label = surface.blend(readable(surface, ink, 4.5));
				let a = design::luminance(label) + 0.05;
				let b = design::luminance(surface) + 0.05;
				assert!(a.max(b) >= 4.5 * a.min(b));
			}
		}
	}

	#[test]
	fn sidebar_is_independent_of_profile_and_never_pushes_past_its_width() {
		let ctx = egui::Context::default();
		let mut view = MessagingUi::default();
		let run = |view: &MessagingUi, width: f32| {
			let mut height = 0.;
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 500.))),
					..Default::default()
				},
				|ui| {
					let top = ui.cursor().top();
					view.battery_strip(ui);
					height = ui.cursor().top() - top;
					assert!(ui.min_rect().width() <= width + 0.5);
				},
			);
			output.drop_without_applying_deltas();
			height
		};
		assert_eq!(run(&view, 238.), 0.);
		view.studio.local_apps = false;
		view.battery_levels = vec![
			BatteryReading {
				name: "Mouse sem fio com um nome muito comprido".into(),
				percent: 100,
				charging: false,
				minutes: 12
			};
			6
		];
		assert!((84.0..110.0).contains(&run(&view, 238.)));
		assert!((56.0..76.0).contains(&run(&view, 390.)));
		view.studio.battery_indicator = false;
		assert_eq!(run(&view, 238.), 0.);
	}
}
