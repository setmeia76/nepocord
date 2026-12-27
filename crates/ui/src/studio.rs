//! Studio controls live beside the settings they affect.
use crate::{MessagingUi, design, i18n::translate as tr};
use model::{
	notification_preferences::Sound,
	studio::{
		Filter, Motion, OVERLAY_OPACITY, OVERLAY_SCALE, OverlayCorner, Pad, Preferences, Quality,
		SoundPack,
	},
};

pub(super) fn choices<T: Copy + PartialEq>(
	ui: &mut egui::Ui,
	selected: &mut T,
	options: &[(T, &str)],
) {
	ui.horizontal_wrapped(|ui| {
		ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
		for &(value, key) in options {
			if design::button(
				ui,
				&tr(key),
				if *selected == value {
					design::ButtonKind::Primary
				} else {
					design::ButtonKind::Outline
				},
			)
			.clicked()
			{
				*selected = value;
				ui.ctx().request_repaint();
			}
		}
	});
}

// Only the small previews are decoded on the settings page. The desktop owns
// the full-size texture and decodes it asynchronously after a selection.
const GALLERY: [(Motion, &str, &[u8]); 3] = [
	(
		Motion::Sakura,
		"studio-sakura",
		include_bytes!("../../../assets/ambience/sakura-thumb.jpg"),
	),
	(
		Motion::NightTrain,
		"studio-night-train",
		include_bytes!("../../../assets/ambience/rain-thumb.jpg"),
	),
	(
		Motion::SolarEclipse,
		"studio-solar-eclipse",
		include_bytes!("../../../assets/ambience/eclipse-thumb.jpg"),
	),
];

fn gallery(ui: &mut egui::Ui, selected: &mut Motion) {
	use egui::{
		ColorImage, CornerRadius, Role, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions,
		WidgetInfo, vec2,
	};
	let palette = design::palette(ui);
	let available = ui.available_width();
	let cols = if available >= 446. {
		3.
	} else if available >= 288. {
		2.
	} else {
		1.
	};
	let width = ((available - 10. * (cols - 1.)) / cols).clamp(1., 250.);
	ui.horizontal_wrapped(|ui| {
		ui.spacing_mut().item_spacing = vec2(10., 10.);
		for (mode, key, bytes) in GALLERY {
			let label = tr(key);
			let active = *selected == mode;
			let (rect, response) =
				ui.allocate_exact_size(vec2(width, width * 0.48 + 32.), Sense::click());
			response.widget_info(|| {
				WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), active, &label)
			});
			if response.clicked() {
				*selected = mode;
				ui.ctx().request_repaint();
			}
			if !ui.is_rect_visible(rect) {
				continue;
			}
			let id = egui::Id::unique(("studio-thumb", key));
			let texture = ui
				.ctx()
				.data(|d| d.get_temp::<TextureHandle>(id))
				.unwrap_or_else(|| {
					let pixels =
						image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
							.expect("bundled theme preview")
							.into_rgb8();
					let image = ColorImage::from_rgb(
						[pixels.width() as usize, pixels.height() as usize],
						&pixels,
					);
					let handle = ui.ctx().load_texture(key, image, TextureOptions::LINEAR);
					ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
					handle
				});
			let focus = response.hovered() || response.has_focus();
			let (bg, ink) = if active {
				(palette.accent, palette.accent_text)
			} else {
				(
					if focus { palette.hover } else { palette.raised },
					palette.text,
				)
			};
			let p = ui.painter();
			p.rect_filled(rect, 9, bg);
			let mut cover = rect;
			cover.max.y -= 32.;
			egui::Image::new(&texture)
				.uv(crate::avatars::cover_uv(
					texture.resolution_vec2(),
					cover.size(),
				))
				.corner_radius(CornerRadius {
					nw: 9,
					ne: 9,
					sw: 0,
					se: 0,
				})
				.paint_at(ui, cover);
			let text = if active {
				format!("✓  {label}")
			} else {
				label.to_string()
			};
			p.with_clip_rect(rect.intersect(ui.clip_rect())).text(
				rect.center_bottom() - vec2(0., 16.),
				egui::Align2::CENTER_CENTER,
				text,
				egui::FontId::proportional(13.),
				ink,
			);
			p.rect_stroke(
				rect,
				9,
				if active || focus {
					Stroke::new(2., palette.accent)
				} else {
					Stroke::new(1., palette.border)
				},
				StrokeKind::Inside,
			);
			response
				.on_hover_cursor(egui::CursorIcon::PointingHand)
				.on_hover_text(label);
		}
	});
	ui.add_space(10.);
}

pub(super) fn quality_controls(ui: &mut egui::Ui, p: &mut Preferences) {
	design::label(ui, "studio-quality");
	let mut q = p.quality();
	choices(
		ui,
		&mut q,
		&[
			(Quality::Economy, "studio-eco"),
			(Quality::Balanced, "studio-balanced"),
			(Quality::Ultra, "studio-ultra"),
		],
	);
	if q != p.quality() {
		p.set_quality(q);
	}
	design::hint(ui, "studio-quality-help");
}

fn pulse_controls(ui: &mut egui::Ui, p: &mut Preferences) {
	design::card_divider(ui);
	design::label(ui, "pulse-source");
	design::switch(
		ui,
		"pulse-system",
		Some("pulse-system-help"),
		&mut p.pulse_system_audio,
	);
	design::hint(
		ui,
		if p.motion == Motion::Pulse333 {
			"studio-pulse333-help"
		} else {
			"studio-pulse-help"
		},
	);
	if !p.pulse_enabled() || p.reduce_motion || p.high_contrast || p.intensity == 0 {
		design::hint(ui, "pulse-idle");
	} else if !p.local_apps && !p.pulse_system_audio {
		design::hint(ui, "pulse-detect");
	} else if crate::design::music_spectrum_active() {
		design::hint(ui, "pulse-active");
	} else if !p.pulse_system_audio {
		design::hint(ui, "pulse-fallback");
	} else {
		design::hint(ui, "pulse-wait");
	}
	design::card_divider(ui);
	design::label(ui, "pulse-layers");
	for (key, value) in [
		("pulse-background", &mut p.pulse_background),
		("pulse-cover", &mut p.pulse_cover),
		("pulse-ripples", &mut p.pulse_ripples),
		("pulse-waves", &mut p.pulse_waves),
		("pulse-particles", &mut p.pulse_particles),
		("pulse-equalizer", &mut p.pulse_equalizer),
	] {
		design::switch(ui, key, None, value);
	}
}
impl MessagingUi {
	fn import_buttons(&mut self, ui: &mut egui::Ui, slot: usize) {
		let clip = model::studio::audio(slot);
		ui.push_id(("import-cue", slot), |ui| {
			ui.add_enabled_ui(!self.sound_busy, |ui| {
				ui.horizontal_wrapped(|ui| {
					if design::button(
						ui,
						&tr(if clip.is_some() {
							"clip-change"
						} else {
							"clip-add"
						}),
						design::ButtonKind::Outline,
					)
					.clicked()
					{
						self.sound_action = Some((slot, false));
						ui.ctx().request_repaint();
					}
					if let Some(c) = &clip {
						if design::button(ui, &tr("clip-delete"), design::ButtonKind::Outline)
							.clicked()
						{
							self.sound_action = Some((slot, true));
							ui.ctx().request_repaint();
						}
						ui.label(format!("{} · {:.1} s", c.name, c.pcm.len() as f32 / 48000.));
					}
				})
			});
		});
		design::hint(ui, "clip-help");
		if let Some(msg) = self.sound_result {
			design::hint(ui, msg);
		}
	}
	pub(super) fn overlay_controls(&mut self, ui: &mut egui::Ui) {
		design::group(ui, "game-overlay-section", |ui| {
			let p = &mut self.studio;
			design::switch(
				ui,
				"game-overlay-enable",
				Some("game-overlay-help"),
				&mut p.game_overlay,
			);
			if !p.game_overlay {
				return;
			}
			design::card_divider(ui);
			design::label(ui, "game-overlay-position");
			choices(
				ui,
				&mut p.overlay_corner,
				&[
					(OverlayCorner::TopLeft, "game-overlay-top-left"),
					(OverlayCorner::TopRight, "game-overlay-top-right"),
					(OverlayCorner::BottomLeft, "game-overlay-bottom-left"),
					(OverlayCorner::BottomRight, "game-overlay-bottom-right"),
				],
			);
			ui.add_space(8.);
			design::slider_row(
				ui,
				"game-overlay-scale",
				None,
				&mut p.overlay_scale,
				OVERLAY_SCALE,
				"%",
			);
			design::slider_row(
				ui,
				"game-overlay-opacity",
				None,
				&mut p.overlay_opacity,
				OVERLAY_OPACITY,
				"%",
			);
			design::switch(
				ui,
				"game-overlay-speakers",
				None,
				&mut p.overlay_speakers_only,
			);
			design::hint(ui, "game-overlay-compatibility");
		});
	}

	pub(super) fn motion_controls(&mut self, ui: &mut egui::Ui) {
		design::group(ui, "studio-motion", |ui| {
			let p = &mut self.studio;
			if p.reduce_motion || p.high_contrast {
				design::hint(ui, "nepo-paused");
			}
			gallery(ui, &mut p.motion);
			choices(
				ui,
				&mut p.motion,
				&[
					(Motion::Off, "studio-static"),
					(Motion::Signalis, "studio-signalis"),
					(Motion::Giorno, "studio-giorno"),
					(Motion::Meimei, "studio-meimei"),
					(Motion::Pulse, "studio-pulse"),
					(Motion::Pulse333, "studio-pulse333"),
					(Motion::MoonTide, "studio-moon-tide"),
					(Motion::PolarSky, "studio-polar-sky"),
					(Motion::NeonHorizon, "studio-neon-horizon"),
					(Motion::Dio, "studio-dio"),
				],
			);
			if p.motion != Motion::Off {
				design::slider_row(ui, "studio-intensity", None, &mut p.intensity, 0..=100, "%");
				if !p.motion.is_clip() {
					design::slider_row(ui, "studio-cycle", None, &mut p.period, 4..=60, " s");
				}
				quality_controls(ui, p);
			}
			if p.motion.is_pulse() {
				pulse_controls(ui, p);
			}
			if p.motion == Motion::Dio {
				design::switch(ui, "dio-random", Some("dio-odds"), &mut p.time_stop);
				design::slider_row(ui, "dio-duration", None, &mut p.stop_seconds, 1..=15, " s");
				let frozen = crate::ambience::frozen();
				if ui
					.add_enabled_ui(
						!p.reduce_motion && !p.high_contrast && p.intensity > 0,
						|ui| {
							design::button(
								ui,
								&tr(if frozen { "dio-resume" } else { "dio-preview" }),
								design::ButtonKind::Outline,
							)
						},
					)
					.inner
					.clicked()
				{
					crate::ambience::toggle_preview(ui.ctx());
				}
			}
			design::hint(ui, "studio-motion-help");
		});
	}

	pub(super) fn filter_controls(&mut self, ui: &mut egui::Ui) {
		let p = &mut self.studio;
		choices(
			ui,
			&mut p.filter,
			&[
				(Filter::Clean, "studio-clean"),
				(Filter::Robot, "studio-robot"),
				(Filter::Radio, "studio-radio"),
				(Filter::Tremolo, "studio-tremolo"),
				(Filter::Crystal, "studio-crystal"),
				(Filter::LoFi, "studio-lofi"),
				(Filter::Chipmunk, "studio-chipmunk"),
				(Filter::Giant, "studio-giant"),
				(Filter::Duck, "studio-duck"),
				(Filter::Alien, "studio-alien"),
				(Filter::Ghost, "studio-ghost"),
				(Filter::Jelly, "studio-jelly"),
			],
		);
		if p.filter != Filter::Clean {
			let tip = match p.filter {
				Filter::Chipmunk => Some("studio-chipmunk-help"),
				Filter::Giant => Some("studio-giant-help"),
				Filter::Duck => Some("studio-duck-help"),
				Filter::Alien => Some("studio-alien-help"),
				Filter::Ghost => Some("studio-ghost-help"),
				Filter::Jelly => Some("studio-jelly-help"),
				_ => None,
			};
			if let Some(key) = tip {
				design::hint(ui, key);
			}
			design::slider_row(ui, "studio-mix", None, &mut p.mix, 0..=100, "%");
			design::hint(ui, "studio-filter-help");
		}
	}

	pub(super) fn call_sound_controls(&mut self, ui: &mut egui::Ui) {
		design::group(ui, "studio-alerts", |ui| {
			choices(
				ui,
				&mut self.studio.pack,
				&[
					(SoundPack::Original, "studio-original"),
					(SoundPack::Glass, "studio-glass"),
					(SoundPack::Arcade, "studio-arcade"),
					(SoundPack::Soft, "studio-soft"),
				],
			);
			design::hint(ui, "studio-alerts-help");
			ui.horizontal_wrapped(|ui| {
				for (sound, key) in [
					(Sound::UserJoin, "studio-join"),
					(Sound::UserLeave, "studio-leave"),
					(Sound::Mute, "studio-mute"),
					(Sound::IncomingRing, "studio-ring"),
				] {
					if design::button(ui, &tr(key), design::ButtonKind::Outline).clicked() {
						self.notification_preview = Some(sound);
						ui.ctx().request_repaint();
					}
				}
			});
			let target = ui.make_persistent_id("local-sound-event");
			let mut event = ui.data(|d| d.get_temp::<usize>(target)).unwrap_or(4);
			egui::ComboBox::from_id_salt("which-cue")
				.selected_text(tr([
					"studio-join",
					"studio-leave",
					"studio-mute",
					"studio-ring",
				][event - 4]))
				.show_ui(ui, |ui| {
					for (i, k) in ["studio-join", "studio-leave", "studio-mute", "studio-ring"]
						.iter()
						.enumerate()
					{
						ui.selectable_value(&mut event, i + 4, tr(k));
					}
				});
			ui.data_mut(|d| d.insert_temp(target, event));
			self.import_buttons(ui, event);
			if !self.notification_sound_status.is_empty() {
				design::hint(ui, self.notification_sound_status);
			}
		});
	}

	pub(super) fn soundboard(&mut self, ui: &mut egui::Ui) {
		let selected = ui.make_persistent_id("nepocord-soundboard");
		let mut pad = ui
			.data(|d| d.get_temp::<Pad>(selected))
			.unwrap_or(Pad::Chime);
		choices(
			ui,
			&mut pad,
			&[
				(Pad::Chime, "studio-chime"),
				(Pad::Level, "studio-level"),
				(Pad::Bounce, "studio-bounce"),
				(Pad::Drum, "studio-drum"),
				(Pad::Question, "studio-question"),
				(Pad::Spark, "studio-spark"),
			],
		);
		let mut free = None;
		if let Some(slot) = pad.slot()
			&& model::studio::audio(slot).is_none()
		{
			pad = Pad::Chime;
		}
		ui.horizontal_wrapped(|ui| {
			for (i, button) in Pad::IMPORTED.into_iter().enumerate() {
				if let Some(clip) = model::studio::audio(i) {
					ui.push_id(i, |ui| {
						let label: String = clip.name.chars().take(20).collect();
						if design::button(
							ui,
							&label,
							if pad == button {
								design::ButtonKind::Primary
							} else {
								design::ButtonKind::Outline
							},
						)
						.on_hover_text(&clip.name)
						.clicked()
						{
							pad = button;
						}
					});
				} else {
					free.get_or_insert(i);
				}
			}
		});
		if let Some(index) = pad.slot().or(free) {
			self.import_buttons(ui, index);
		}
		if pad.slot().is_some()
			&& let Some(index) = free
			&& ui
				.add_enabled(!self.sound_busy, egui::Button::new(tr("clip-add")))
				.clicked()
		{
			self.sound_action = Some((index, false));
			ui.ctx().request_repaint();
		}
		ui.data_mut(|d| d.insert_temp(selected, pad));
		design::slider_row(
			ui,
			"studio-pad-volume",
			None,
			&mut self.studio.pad_volume,
			0..=100,
			"%",
		);
		let enabled = self.studio.pad_volume != 0;
		ui.horizontal_wrapped(|ui| {
			if ui
				.add_enabled_ui(enabled, |ui| {
					design::button(ui, &tr("studio-listen"), design::ButtonKind::Outline)
				})
				.inner
				.clicked()
			{
				self.pad_preview = Some(pad);
				ui.ctx().request_repaint();
			}
			if ui
				.add_enabled_ui(enabled && self.pad_available.is_some(), |ui| {
					design::button(ui, &tr("studio-send"), design::ButtonKind::Primary)
				})
				.inner
				.clicked()
			{
				self.pad_send = self.pad_available.map(|channel| (channel, pad));
				ui.ctx().request_repaint();
			}
		});
		design::hint(ui, "studio-pad-help");
	}

	/// Always go through the normal package consent and permission checks.
	pub(super) fn presence_controls(
		&mut self,
		ui: &mut egui::Ui,
		state: &client_core::State,
	) -> bool {
		let id = "custom-rpc";
		let enabled = self.extensions.panel_action_declared(id, "open");
		let active = self.rpc_summary.as_deref();
		let mut manage = false;
		design::group(ui, "studio-presence", |ui| {
			let name = active.unwrap_or("Custom Rich Presence");
			ui.label(design::semibold(ui, name, 16.));
			design::hint(
				ui,
				if !self.share_game_activity {
					"studio-private"
				} else if active.is_some() {
					"studio-requested"
				} else {
					"studio-presence-help"
				},
			);
			ui.horizontal_wrapped(|ui| {
				if enabled {
					if design::button(ui, &tr("studio-edit"), design::ButtonKind::Primary).clicked()
					{
						self.extensions.select_themes(false);
						self.extensions.open_settings(ui.ctx(), state, id);
						manage = true;
					}
					if active.is_some()
						&& design::button(ui, &tr("studio-stop"), design::ButtonKind::Outline)
							.clicked()
					{
						self.extensions
							.invoke_panel(ui.ctx(), state, id.into(), "stop".into());
					}
				} else if design::button(ui, &tr("studio-enable"), design::ButtonKind::Primary)
					.clicked()
				{
					self.extensions.select_themes(false);
					self.extensions.open_details(id);
					manage = true;
				}
			});
			design::hint(ui, "studio-presence-id");
		});
		manage
	}
}

// Discord hosts the embedded runtime. Keep the chooser native and pass only an official
// public activity URL to the OS. No tokens, referrer, user IDs or one-time invites.
const ACTIVITIES: [(&str, u64); 6] = [
	("Watch Together", 880218394199220334),
	("Chess in the Park", 832012774040141894),
	("Blazing 8s", 832025144389533716),
	("Putt Party", 945737671223947305),
	("Sketch Heads", 902271654783242291),
	("Bobble League", 947957217959759964),
];

fn activity_url(id: u64) -> String {
	format!("https://discord.com/activities/{id}")
}

pub(super) fn activities(ui: &mut egui::Ui, state: &client_core::State) {
	use crate::icons::{self, Icon};
	design::hint(ui, "studio-activities-help");
	for &(name, id) in &ACTIVITIES {
		ui.push_id(id, |ui| {
			ui.horizontal(|ui| {
				let color = design::palette(ui).accent;
				icons::inline(
					ui,
					if name == "Watch Together" {
						Icon::YouTube
					} else {
						Icon::GameController
					},
					20.,
					color,
				);
				if ui
					.add_sized([ui.available_width() - 38., 34.], egui::Button::new(name))
					.on_hover_text(tr("studio-open"))
					.clicked()
				{
					ui.ctx().open_url(egui::OpenUrl::new_tab(activity_url(id)));
				}
				if icons::button(ui, Icon::Copy, 28., &tr("studio-copy")).clicked() {
					ui.ctx().copy_text(activity_url(id));
				}
			})
		});
	}
	if let Some(call) = &state.voice.active
		&& !state.demo
	{
		ui.separator();
		let guild = call.guild.map_or_else(|| "@me".into(), |id| id.to_string());
		if design::full_width_button(ui, "studio-channel", design::ButtonKind::Outline).clicked() {
			ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
				"https://discord.com/channels/{guild}/{}",
				call.channel
			)));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn activity_links_are_public_and_unique() {
		let mut seen = std::collections::BTreeSet::new();
		for (_, id) in ACTIVITIES {
			let link = activity_url(id);
			let parsed = url::Url::parse(&link).unwrap();
			assert_eq!(parsed.origin().ascii_serialization(), "https://discord.com");
			assert_eq!(parsed.path(), format!("/activities/{id}"));
			assert!(parsed.query().is_none() && seen.insert(id));
		}
	}
	#[test]
	fn signout_discards_live_controls_but_preserves_device_choices() {
		let mut view = MessagingUi::default();
		view.studio.motion = Motion::Meimei;
		view.pad_available = Some(model::Id(10));
		view.pad_send = Some((model::Id(10), Pad::Spark));
		view.rpc_summary = Some("example".into());
		view.clear();
		assert_eq!(view.studio.motion, Motion::Meimei);
		assert!(
			view.pad_available.is_none() && view.pad_send.is_none() && view.rpc_summary.is_none()
		);
	}

	fn click_label(
		ctx: &egui::Context,
		width: f32,
		label: &str,
		mut draw: impl FnMut(&mut egui::Ui),
	) -> Vec<egui::OutputCommand> {
		let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 650.));
		let mut frame = |events| {
			ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(area),
					events,
					..Default::default()
				},
				|ui| draw(ui),
			)
		};
		let output = frame(vec![]);
		let bounds = output
			.shapes
			.iter()
			.find_map(|shape| match &shape.shape {
				egui::Shape::Text(text) if text.galley.job.text == label => {
					Some(text.galley.rect.translate(text.pos.to_vec2()))
				}
				_ => None,
			})
			.unwrap_or_else(|| panic!("absent label {label}"));
		output.drop_without_applying_deltas();
		assert!(
			area.contains_rect(bounds),
			"{label}: {bounds:?} outside {area:?}"
		);
		let pos = bounds.center();
		let mut commands = vec![];
		for pressed in [true, false] {
			let mut output = frame(vec![
				egui::Event::PointerMoved(pos),
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				},
			]);
			commands.append(&mut output.platform_output.commands);
			output.drop_without_applying_deltas();
		}
		commands
	}

	#[test]
	fn illustrated_gallery_selects_the_right_preview_on_narrow_and_wide_windows() {
		for width in [282., 360., 708.] {
			let ctx = egui::Context::default();
			design::apply(&ctx);
			let mut selected = Motion::Off;
			for (mode, label, _) in GALLERY {
				click_label(&ctx, width, &tr(label), |ui| gallery(ui, &mut selected));
				assert_eq!(selected, mode);
			}
		}
	}

	#[test]
	fn speech_and_quality_choices_never_publish_or_enable_system_capture() {
		let ctx = egui::Context::default();
		design::apply(&ctx);
		let mut view = MessagingUi::default();
		let state = test_support::demo_state();
		view.studio.speech_effect = model::studio::SpeechEffect::Fire;
		click_label(&ctx, 360., &tr("speech-pixel"), |ui| {
			view.speech_controls(ui, &state)
		});
		assert_eq!(view.studio.speech_style, model::studio::SpeechStyle::Pixel);
		click_label(&ctx, 360., &tr("studio-ultra"), |ui| {
			quality_controls(ui, &mut view.studio)
		});
		assert_eq!(view.studio.quality(), Quality::Ultra);
		assert!(!view.studio.pulse_system_audio);
		assert!(!view.own_presence_changed);
	}

	#[test]
	fn game_overlay_controls_do_not_enable_activity_sharing() {
		for width in [302., 708.] {
			let ctx = egui::Context::default();
			design::apply(&ctx);
			let mut view = MessagingUi::default();
			view.share_game_activity = false;
			assert!(!view.studio.game_overlay);
			click_label(&ctx, width, &tr("game-overlay-enable"), |ui| {
				view.overlay_controls(ui)
			});
			assert!(view.studio.game_overlay);
			click_label(&ctx, width, &tr("game-overlay-bottom-right"), |ui| {
				view.overlay_controls(ui)
			});
			assert_eq!(view.studio.overlay_corner, OverlayCorner::BottomRight);
			click_label(&ctx, width, &tr("game-overlay-speakers"), |ui| {
				view.overlay_controls(ui)
			});
			assert!(view.studio.overlay_speakers_only);
			assert!(!view.share_game_activity);
		}
	}

	#[test]
	fn preview_and_send_are_separate_even_in_a_call_popup() {
		for width in [282., 708.] {
			let ctx = egui::Context::default();
			design::apply(&ctx);
			let mut view = MessagingUi::default();
			let channel = model::Id(34);
			click_label(&ctx, width, &tr("studio-send"), |ui| view.soundboard(ui));
			assert_eq!(view.pad_send, None);
			view.pad_available = Some(channel);
			click_label(&ctx, width, &tr("studio-spark"), |ui| view.soundboard(ui));
			click_label(&ctx, width, &tr("studio-listen"), |ui| view.soundboard(ui));
			assert_eq!(view.pad_preview.take(), Some(Pad::Spark));
			assert_eq!(view.pad_send, None);
			click_label(&ctx, width, &tr("studio-send"), |ui| view.soundboard(ui));
			assert_eq!(view.pad_send.take(), Some((channel, Pad::Spark)));
			assert_eq!(view.pad_preview, None);
			view.studio.pad_volume = 0;
			click_label(&ctx, width, &tr("studio-send"), |ui| view.soundboard(ui));
			assert_eq!(view.pad_send, None);
		}
	}

	#[test]
	fn clicking_an_activity_only_requests_the_public_url() {
		let state = test_support::chat_demo_state();
		let ctx = egui::Context::default();
		design::apply(&ctx);
		for (name, id) in ACTIVITIES {
			let commands = click_label(&ctx, 302., name, |ui| activities(ui, &state));
			assert!(
				matches!(&commands[..], [egui::OutputCommand::OpenUrl(link)] if link.url == activity_url(id))
			);
		}
	}
}
