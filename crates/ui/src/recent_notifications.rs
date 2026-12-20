//! The Home tile owns this popup in both rail layouts. Rendering it never
//! selects a conversation, requests history or changes read markers.
use crate::{MessagingUi, design, i18n::translate, icons, local_time};
use client_core::{Command, State, notifications::RecentNotification};
use egui::{Align2, FontId, Sense, pos2, vec2};

impl MessagingUi {
	pub(super) fn recent_menu(
		&mut self,
		response: &egui::Response,
		state: &mut State,
		commands: &mut Vec<Command>,
	) {
		let ctx = &response.ctx;
		if response.has_focus()
			&& ctx.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10))
		{
			egui::Popup::open_id(ctx, egui::Popup::default_response_id(response));
		}
		let mut open = None;
		egui::Popup::context_menu(response)
			.anchor(response.rect)
			.align(egui::RectAlign::RIGHT_START)
			.gap(10.)
			.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
			.show(|ui| {
				let colors = design::palette(ui);
				let screen = ctx.content_rect();
				ui.set_width((screen.width() - 86.).clamp(170., 344.));
				ui.spacing_mut().item_spacing.y = 4.;
				ui.horizontal(|ui| {
					ui.add_space(6.);
					let (rect, _) = ui.allocate_exact_size(vec2(18., 18.), Sense::hover());
					icons::paint(ui.painter(), icons::Icon::Inbox, rect, colors.accent);
					ui.label(
						design::semibold(ui, translate("recent-inbox-title"), 15.)
							.color(colors.text_strong),
					);
				});
				ui.separator();
				let rows = state.recent_notifications();
				if rows.is_empty() {
					ui.add_space(5.);
					ui.label(
						design::medium(ui, translate("recent-inbox-empty"), 13.)
							.color(colors.muted),
					);
					ui.add_space(5.);
				} else {
					egui::ScrollArea::vertical()
						.id_salt(("recent-inbox", state.generation))
						.max_height((screen.height() - 158.).clamp(64., 382.))
						.auto_shrink([false, true])
						.show(ui, |ui| {
							for row in rows {
								if entry(ui, state, &row).clicked() {
									open = Some((row.channel.guild, row.channel.id, row.message));
									ui.close();
								}
							}
						});
				}
				ui.separator();
				self.server_menu.all_read_item(ui, state);
			});
		if let Some((guild, channel, message)) = open {
			match state.open_chat_link(guild, channel, message) {
				Ok(command) => {
					self.guild = guild;
					self.search.close();
					commands.extend(command);
				}
				Err(reason) => state.status = reason,
			}
		}
	}
}

fn entry(ui: &mut egui::Ui, state: &State, row: &RecentNotification<'_>) -> egui::Response {
	let colors = design::palette(ui);
	let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 64.));
	// Keep a pressed row associated with its message if a new ping arrives.
	let response = ui.interact(
		rect,
		ui.scope_id()
			.with((state.generation, row.channel.id, row.message)),
		Sense::click(),
	);
	if !ui.is_rect_visible(rect) {
		return response;
	}
	let channel = row.channel;
	let is_dm = channel.guild.is_none();
	let kind = translate(if is_dm {
		"direct-messages"
	} else {
		"recent-inbox-mentions"
	});
	let source = if let Some(guild) = channel.guild.and_then(|id| state.guild(id)) {
		format!("#{} · {}", channel.name, guild.name)
	} else if channel.kind == 3 {
		format!("{kind} · {}", state.conversation_name(channel))
	} else {
		kind.clone()
	};
	let (name, body, time) = if let Some(id) = row.message {
		let ts = (id.0 >> 22) as i64 / 1_000 + 1_420_070_400;
		let time = local_time::discord_timestamp(ts, b't').unwrap_or_default();
		let body = if row.preview.is_empty() {
			translate("recent-inbox-message")
		} else {
			row.preview.to_owned()
		};
		(row.sender, body, time)
	} else {
		let label = if is_dm {
			translate("recent-inbox-unread")
		} else {
			kind
		};
		(
			state.conversation_name(channel),
			format!("{label} · {}", row.unread),
			String::new(),
		)
	};
	let unread = if row.unread > 0 {
		translate("recent-inbox-unread")
	} else {
		String::new()
	};
	response.widget_info(|| {
		egui::WidgetInfo::labeled(
			egui::Role::Button,
			true,
			format!("{name} · {source} · {time} · {body} {unread}"),
		)
	});
	let p = ui.painter().with_clip_rect(rect);
	if response.hovered() || response.has_focus() {
		p.rect_filled(rect, 7, colors.hover);
	}
	if response.has_focus() {
		p.rect_stroke(
			rect,
			7,
			egui::Stroke::new(1.5, colors.accent),
			egui::StrokeKind::Inside,
		);
	}
	if row.unread > 0 {
		p.circle_filled(rect.min + vec2(8., 14.), 3., colors.accent);
	}
	let edge = rect.right() - 9.;
	let clock = p.text(
		pos2(edge, rect.top() + 14.),
		Align2::RIGHT_CENTER,
		time,
		FontId::proportional(11.5),
		colors.muted,
	);
	let left = rect.left() + 18.;
	let line = |text: String, top: f32, end: f32, font: FontId, color| {
		let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
		job.wrap = egui::text::TextWrapping::truncate_at_width((end - left).max(1.));
		p.galley(pos2(left, rect.top() + top), p.layout_job(job), color);
	};
	line(
		name.to_owned(),
		5.,
		clock.left() - 6.,
		FontId::new(14., design::semibold_family(ui.ctx())),
		colors.text_strong,
	);
	line(body, 23., edge, FontId::proportional(13.), colors.text);
	line(source, 42., edge, FontId::proportional(12.), colors.muted);
	response
}

#[cfg(test)]
mod tests {
	use super::*;
	use egui::{Event, PointerButton, Pos2, Shape};
	use model::Id;

	fn point(shape: &Shape, text: &str) -> Option<Pos2> {
		match shape {
			Shape::Text(t) if t.galley.job.text == text => {
				Some(t.galley.rect.translate(t.pos.to_vec2()).center())
			}
			Shape::Vec(items) => items.iter().find_map(|s| point(s, text)),
			_ => None,
		}
	}

	#[test]
	fn secondary_click_opens_both_inboxes_and_a_row_targets_the_original_message() {
		for compact in [false, true] {
			let ctx = egui::Context::default();
			let mut state = test_support::demo_state();
			state.auth = client_core::auth::AuthState::Authenticated;
			state.gateway_connected = true;
			let mut view = MessagingUi::default();
			let old = state.selected;
			let mut message = test_support::message(1007, Id(22));
			message.content = "Meet at eight".into();
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::Message(message),
			});
			assert_eq!(state.recent_notifications()[0].message, Some(Id(1007)));
			let frame = |view: &mut MessagingUi, state: &mut State, events: Vec<Event>| {
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800., 620.))),
						focused: true,
						events,
						..Default::default()
					},
					|ui| {
						if compact {
							view.home_button(ui, state, &mut vec![], false)
						} else {
							view.notification_rail(ui, state, &mut vec![])
						}
					},
				);
				let pos = output
					.shapes
					.iter()
					.find_map(|item| point(&item.shape, "Meet at eight"));
				output.drop_without_applying_deltas();
				pos
			};
			let click = |view: &mut MessagingUi, state: &mut State, pos: Pos2, button| {
				frame(view, state, vec![Event::PointerMoved(pos)]);
				for pressed in [true, false] {
					frame(
						view,
						state,
						vec![
							Event::PointerMoved(pos),
							Event::PointerButton {
								pos,
								button,
								pressed,
								modifiers: egui::Modifiers::NONE,
							},
						],
					);
				}
			};
			frame(&mut view, &mut state, vec![]);
			click(
				&mut view,
				&mut state,
				if compact {
					pos2(14., 14.)
				} else {
					pos2(34., 27.)
				},
				PointerButton::Secondary,
			);
			frame(&mut view, &mut state, vec![]);
			let row = frame(&mut view, &mut state, vec![]).expect("notification visible");
			assert_eq!(state.selected, old);
			assert_eq!(state.unread_count(Id(22)), 1);
			click(&mut view, &mut state, row, PointerButton::Primary);
			assert_eq!(state.selected, Some(Id(22)));
			assert_eq!(state.search_target, Some(Id(1007)));
		}
	}
}
