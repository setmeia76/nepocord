//! Device-local shortcuts for whole servers. Keep Discord folder order and visibility intact.
use crate::{
	MessagingUi, design,
	i18n::translate,
	icons::{self, Icon},
	notifications::RAIL_TILE,
};
use client_core::{Command, State};
use model::{ChannelPreferences, Id, PreferenceEdit};

fn preset(slot: u8) -> Option<design::Variant> {
	design::Variant::ALL
		.into_iter()
		.find(|v| *v as u8 + 1 == slot)
}

impl MessagingUi {
	/// Resolve before the backdrop. The global editor always operates on the global
	/// palette, and a custom extension theme takes precedence over local presets.
	pub fn sync_guild_theme(&self, ctx: &egui::Context, state: &State) {
		let active =
			if state.user.is_none() || self.settings.open || self.extensions.active_theme.is_some()
			{
				None
			} else {
				let guild = if self.navigation_channel != state.selected {
					state
						.selected
						.and_then(|id| state.channel(id))
						.and_then(|c| c.guild)
				} else {
					self.guild
				};
				guild
					.filter(|id| state.guild(*id).is_some())
					.and_then(|id| self.channel_preferences.guild_theme(id))
					.and_then(preset)
			};
		if design::set_guild_variant(active) {
			design::apply(ctx);
			ctx.request_repaint();
		}
	}

	fn guild_theme_picker(&mut self, ui: &mut egui::Ui, id: Id) {
		let Some(mut slot) = self.channel_preferences.guild_theme(id) else {
			return;
		};
		let default = translate("forum-settings-show-default");
		ui.horizontal(|ui| {
			ui.label(translate("settings-appearance-settings-theme"));
			design::Select::from_id_salt(("favorite-theme", id))
				.width(162.)
				.selected_text(
					preset(slot).map_or_else(|| default.clone(), |v| v.label().to_owned()),
				)
				.show_ui(ui, |ui| {
					ui.selectable_value(&mut slot, 0, default.as_str());
					for variant in design::Variant::ALL {
						ui.selectable_value(&mut slot, variant as u8 + 1, variant.label());
					}
				});
		});
		if self.channel_preferences.set_guild_theme(id, slot) {
			self.channel_preferences_changed = true;
			ui.ctx().request_repaint();
		}
	}

	fn toggle_favorite_guild(&mut self, state: &State, id: Id) {
		if !self.shortcuts_available(state)
			|| (state.guild(id).is_none() && self.channel_preferences.guild_theme(id).is_none())
		{
			return;
		}
		if self.channel_preferences.toggle_guild(id) == PreferenceEdit::Changed {
			self.channel_preferences_changed = true;
		}
	}

	pub(super) fn favorite_guild_item(&mut self, ui: &mut egui::Ui, state: &State, id: Id) {
		let ids = &self.channel_preferences.favorite_guilds;
		let on = self.channel_preferences.guild_theme(id).is_some();
		let full = !on && ids.len() >= ChannelPreferences::MAX_GUILDS;
		let (icon, label) = if on {
			(Icon::StarFill, "channel-menu-context-remove-from-favorites")
		} else {
			(Icon::Star, "channel-menu-context-add-to-favorites")
		};
		let response = ui
			.add_enabled_ui(!full && self.shortcuts_available(state), |ui| {
				crate::server_menu::menu_row(ui, icon, label, design::palette(ui).text)
			})
			.inner
			.on_hover_text(translate(
				"channel-menu-context-favorites-are-saved-on-this-device",
			));
		if full {
			response.on_disabled_hover_text(format!(
				"{0} · {1}/{1}",
				translate("nepo-favorite-servers"),
				ChannelPreferences::MAX_GUILDS
			));
		} else if response.clicked() {
			self.toggle_favorite_guild(state, id);
			ui.close();
		}
	}

	pub(super) fn favorite_guild_button(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		commands: &mut Vec<Command>,
	) {
		let colors = design::palette(ui);
		let title = translate("nepo-favorite-servers");
		let (rect, response) =
			ui.allocate_exact_size(egui::Vec2::splat(RAIL_TILE), egui::Sense::click());
		let hover = response.hovered() || response.has_focus();
		ui.painter().rect_filled(
			rect,
			12,
			if hover {
				colors.selected
			} else {
				colors.raised
			},
		);
		let empty = self.channel_preferences.favorite_guilds.is_empty();
		icons::paint(
			ui.painter(),
			if empty { Icon::Star } else { Icon::StarFill },
			rect.shrink(9.),
			colors.accent,
		);
		response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
		design::rail_name(&response, &title);
		if response.clicked() {
			self.favorite_guild_query.clear();
		}
		egui::Popup::from_toggle_button_response(&response)
			.align(egui::RectAlign::RIGHT_START)
			.gap(10.)
			.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
			.frame(
				egui::Frame::popup(ui.style())
					.fill(colors.raised.to_opaque())
					.inner_margin(12)
					.corner_radius(12),
			)
			.show(|ui| {
				ui.set_width(308.);
				ui.vertical(|ui| {
					let count = self.channel_preferences.favorite_guilds.len();
					ui.label(
						design::semibold(
							ui,
							format!("{title}   {count}/{}", ChannelPreferences::MAX_GUILDS),
							16.,
						)
						.color(colors.text_strong),
					);
					if let Some(id) = self.guild.filter(|id| state.guild(*id).is_some()) {
						if let Some(guild) = state.guild(id) {
							ui.add(
								egui::Label::new(design::medium(ui, &guild.name, 14.)).truncate(),
							);
						}
						self.favorite_guild_item(ui, state, id);
						self.guild_theme_picker(ui, id);
						ui.separator();
					}
					if count == 0 {
						ui.label(translate("nepo-favorite-help"));
						return;
					}
					ui.add(
						egui::TextEdit::singleline(&mut self.favorite_guild_query)
							.char_limit(64)
							.hint_text(translate("search"))
							.desired_width(f32::INFINITY),
					);
					let query = self.favorite_guild_query.trim().to_lowercase();
					let mut edit = None;
					egui::ScrollArea::vertical()
						.max_height((ui.ctx().content_rect().height() - 230.).clamp(80., 380.))
						.show(ui, |ui| {
							for (i, &(id, _)) in
								self.channel_preferences.favorite_guilds.iter().enumerate()
							{
								let guild = state.guild(id);
								let available = guild.is_some();
								let name = guild.map(|g| g.name.clone()).unwrap_or_else(|| {
									format!(
										"{} · {id}",
										translate("slash-commands-argument-unavailable")
									)
								});
								if !name.to_lowercase().contains(&query) {
									continue;
								}
								let (unread, mentions) = self.rail_cache.guild_badge(id);
								ui.push_id(id, |ui| {
									ui.horizontal(|ui| {
										ui.spacing_mut().item_spacing.x = 3.;
										let text = if mentions > 0 {
											format!("({mentions}) {name}")
										} else {
											name.clone()
										};
										let label = egui::RichText::new(text).color(if unread {
											colors.accent
										} else {
											colors.text
										});
										let open = ui
											.add_enabled_ui(available, |ui| {
												ui.add_sized(
													[194., 32.],
													egui::Button::new(label)
														.selected(self.guild == Some(id))
														.truncate(),
												)
											})
											.inner
											.on_hover_text(name);
										if open.clicked() {
											self.guild = Some(id);
											if let Some(cmd) = state.select_guild(id) {
												commands.push(cmd);
											}
											ui.close();
										}
										for (down, enabled, icon, key) in [
											(
												false,
												i > 0,
												Icon::ArrowUp,
												"guild-folders-server-folders-move-up",
											),
											(
												true,
												i + 1 < count,
												Icon::ArrowDown,
												"guild-folders-server-folders-move-down",
											),
										] {
											if ui
												.add_enabled_ui(enabled, |ui| {
													icons::button(ui, icon, 28., key)
												})
												.inner
												.clicked()
											{
												edit = Some((id, Some(down)));
											}
										}
										if icons::button(
											ui,
											Icon::StarFill,
											28.,
											"channel-menu-context-remove-from-favorites",
										)
										.clicked()
										{
											edit = Some((id, None));
										}
									})
								});
							}
						});
					match edit {
						Some((id, Some(down))) => {
							self.channel_preferences_changed |=
								self.channel_preferences.move_guild(id, down)
						}
						Some((id, None)) => self.toggle_favorite_guild(state, id),
						None => {}
					}
				});
			});
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn starter_theme_is_importable() {
		let theme = extensions::parse_package(include_bytes!(
			"../../../examples/temas/equinocio.serein-extension"
		))
		.unwrap();
		assert!(theme.theme.is_some());
		assert_eq!(theme.manifest.kind, extensions::ExtensionKind::Theme);
	}

	#[test]
	fn server_theme_restores_global_on_home_settings_and_signout() {
		let mut state = test_support::demo_state();
		let mut view = MessagingUi::default();
		let ctx = egui::Context::default();
		let global = design::variant();
		let id = state.guilds[0].id;
		view.navigation_channel = state.selected;
		view.toggle_favorite_guild(&state, id);
		for v in design::Variant::ALL {
			assert_eq!(preset(v as u8 + 1), Some(v));
		}
		view.channel_preferences
			.set_guild_theme(id, design::Variant::Aurora as u8 + 1);
		view.guild = Some(id);
		view.sync_guild_theme(&ctx, &state);
		assert_eq!(design::variant(), design::Variant::Aurora);
		view.open_settings();
		view.sync_guild_theme(&ctx, &state);
		assert_eq!(design::variant(), global);
		view.close_settings();
		view.guild = None;
		view.sync_guild_theme(&ctx, &state);
		assert_eq!(design::variant(), global);
		view.guild = Some(id);
		state.user = None;
		view.sync_guild_theme(&ctx, &state);
		assert_eq!(design::variant(), global);
	}

	#[test]
	fn local_stars_require_loaded_preferences_and_keep_folder_order() {
		let mut state = test_support::demo_state();
		let mut view = MessagingUi::default();
		let id = state.guilds[0].id;
		let folders = state.guild_folders.clone();
		state.demo = false;
		view.toggle_favorite_guild(&state, id);
		assert!(!view.channel_preferences_changed);
		view.restore_channel_preferences(Default::default());
		view.toggle_favorite_guild(&state, id);
		assert!(view.channel_preferences_changed);
		assert_eq!(view.channel_preferences.favorite_guilds, [(id, 0)]);
		assert_eq!(state.guild_folders, folders);
		view.toggle_favorite_guild(&state, id);
		assert!(view.channel_preferences.favorite_guilds.is_empty());
	}
}
