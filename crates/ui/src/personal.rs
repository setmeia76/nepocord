//! Account-local controls for the activated Windows account.
use crate::{MessagingUi, design};
use client_core::State;

fn row(ui: &mut egui::Ui, selected: &mut u8, options: &[(u8, &str)]) {
	ui.horizontal_wrapped(|ui| {
		ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
		for &(id, label) in options {
			let kind = if *selected == id {
				design::ButtonKind::Primary
			} else {
				design::ButtonKind::Outline
			};
			if design::button(ui, label, kind).clicked() {
				*selected = id;
				ui.ctx().request_repaint();
			}
		}
	});
}

impl MessagingUi {
	pub(crate) fn personal_style(&self, state: &State) -> u8 {
		if state.personal_owner() && !self.studio.high_contrast {
			self.studio.personal_style
		} else {
			0
		}
	}
	pub(crate) fn personal_look(&self, state: &State) -> Option<model::studio::ProfileLook> {
		if self.personal_style(state) == 0 {
			return None;
		}
		self.studio.profile_look()
	}
	pub fn personal_media(&self, state: &State) -> bool {
		self.studio.personal_media && state.personal_owner()
	}
	/// Apply the same transformations to the caption as to normal messages,
	/// without modifying the artwork URLs or the recoverable draft.
	pub(crate) fn prepare_media_caption(&mut self, raw: &str, limit: usize) -> Option<String> {
		let (mut text, skipped, emptied) = self.outgoing_transform(raw, false);
		if self.interface_tweak_on(extensions::InterfaceTweak::CleanOutgoingLinks)
			&& let Some(cleaned) = crate::clean_links::clean(&text)
		{
			text = cleaned;
		}
		if skipped {
			self.toasts.push(
				design::Level::Warning,
				crate::i18n::translate("composer-replacements-too-large"),
			);
		}
		if emptied || !model::message_options::valid(&text, limit, true) {
			self.toasts.push(
				design::Level::Error,
				if emptied {
					crate::i18n::translate("composer-replacements-removed-all-text")
				} else {
					crate::i18n::translate_args(
						"composer-rewrite-too-long",
						&[("limit", &limit.to_string())],
					)
				},
			);
			return None;
		}
		Some(text)
	}
	pub(crate) fn personal_controls(&mut self, ui: &mut egui::Ui, state: &State) {
		if !state.personal_owner() {
			return;
		}
		design::group(ui, "Nepocord ADM  ·  Fake Nitro", |ui| {
			design::switch(
				ui,
				"Emojis e figurinhas como mídia",
				Some(
					"Mostra os itens compatíveis no seletor e nas sugestões de emoji. Ao enviar, seus amigos recebem imagens ou GIFs. Emojis nativos continuam iguais.",
				),
				&mut self.studio.personal_media,
			);
			if self.studio.personal_media {
				design::card_divider(ui);
				design::label(ui, "Tamanho máximo do emoji");
				row(
					ui,
					&mut self.studio.personal_size,
					&[(48, "48 px"), (80, "80 px"), (128, "128 px")],
				);
				ui.add_space(8.);
				design::switch(
					ui,
					"Enviar texto como legenda",
					Some(
						"As imagens ficam abaixo do texto. Com esta opção desligada, o texto misturado com mídia mantém os links.",
					),
					&mut self.studio.personal_captions,
				);
				design::hint(
					ui,
					"Até 10 imagens por mensagem, conforme as permissões do canal. Onde apenas links são permitidos, a prévia depende do Discord.",
				);
			}
			design::card_divider(ui);
			design::label(ui, "Visual do meu perfil");
			row(
				ui,
				&mut self.studio.personal_style,
				&[
					(0, "Original"),
					(1, "Orquídea"),
					(2, "Oceano"),
					(3, "Solar"),
					(4, "Lima"),
					(5, "Violeta"),
					(6, "Prata"),
					(7, "Personalizado"),
				],
			);
			design::hint(
				ui,
				"Escolha a cor do nome e do banner. O visual é local até você compartilhar. O alto contraste pausa o efeito. A assinatura e as permissões da conta continuam as mesmas.",
			);
			if self.studio.personal_style == 7 {
				ui.horizontal_wrapped(|ui| {
					for (color, label) in self
						.studio
						.personal_colors
						.iter_mut()
						.zip(["Início", "Fim"])
					{
						let [_, r, g, b] = color.to_be_bytes();
						let mut rgb = [r, g, b];
						ui.label(label);
						if ui
							.color_edit_button_srgb(&mut rgb)
							.on_hover_text(label)
							.changed()
						{
							*color = u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]);
						}
					}
				});
			}
			if self.studio.personal_style != 0 {
				design::switch(
					ui,
					"Selo decorativo",
					Some("Aparece no banner quando o perfil não tem selo Nitro oficial."),
					&mut self.studio.personal_badge,
				);
				if let Some(look) = self.studio.profile_look() {
					let (rect, _) = ui.allocate_exact_size(
						egui::vec2(ui.available_width(), 34.),
						egui::Sense::hover(),
					);
					let colors = [look.first, look.last].map(|c| {
						let [_, r, g, b] = c.to_be_bytes();
						egui::Color32::from_rgb(r, g, b)
					});
					crate::avatars::Avatars::banner_gradient(ui, rect, 8, colors);
					ui.add_space(8.);
					crate::personal_card::controls(ui, state, look);
				}
			}
			self.share_controls(ui, state, true);
		});
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use client_core::{Command, auth::AuthState};
	use model::{Id, ImageShare};

	#[test]
	fn captions_clean_only_when_enabled_and_refuse_overflow() {
		let mut view = MessagingUi::default();
		let text = "Veja https://example.com/?q=abc&utm_source=origem";
		assert_eq!(view.prepare_media_caption(text, 2000).unwrap(), text);
		view.set_interface_tweaks([extensions::InterfaceTweak::CleanOutgoingLinks].into());
		assert_eq!(
			view.prepare_media_caption(text, 2000).unwrap(),
			"Veja https://example.com/?q=abc"
		);
		assert!(view.prepare_media_caption("texto longo", 3).is_none());
		assert_eq!(view.prepare_media_caption("", 2000).unwrap(), "");
	}
	#[test]
	fn unactivated_account_cannot_enable_controls_via_settings() {
		let mut state = test_support::demo_state();
		state.auth = AuthState::Authenticated;
		state.demo = false;
		state.user.as_mut().unwrap().id = Id(42);
		let mut view = MessagingUi::default();
		view.studio.personal_style = 2;
		view.studio.personal_media = true;
		assert!(!view.personal_media(&state));
		assert_eq!(view.personal_style(&state), 0);
	}

	#[test]
	#[ignore = "requires a separately provisioned Windows account"]
	fn private_controls_and_caption_send_are_bound_to_the_authenticated_user() {
		let owner = std::env::var("NEPOCORD_TEST_OWNER")
			.unwrap()
			.parse::<u64>()
			.unwrap();
		let mut state = test_support::demo_state();
		let channel = Id(22);
		state.selected = Some(channel);
		state.gateway_connected = true;
		state.auth = AuthState::Authenticated;
		let mut view = MessagingUi::default();
		state.user.as_mut().unwrap().id = Id(owner);
		assert_eq!(view.personal_style(&state), 0);
		state.demo = false;
		assert!(state.personal_owner() && view.personal_media(&state));
		assert_eq!(view.personal_style(&state), 1);
		view.studio.high_contrast = true;
		assert_eq!(view.personal_style(&state), 0);
		view.studio.high_contrast = false;
		let art = ImageShare::Emoji {
			id: Id(9002),
			animated: true,
		};
		let draft = format!("Boa partida! {}", art.markdown("serein_party").unwrap());
		state.drafts.insert(channel, draft.clone());
		let mut commands = Vec::new();
		view.submit_composer(&mut state, &egui::Context::default(), &mut commands);
		assert!(commands.is_empty());
		let crate::ImageShareRequest {
			channel: dest,
			assets: images,
			draft: raw,
			personal,
			..
		} = view
			.image_share_requested
			.take()
			.expect("staged attachment");
		assert_eq!((dest, images), (channel, vec![art]));
		assert_eq!(raw, draft);
		let options = personal.unwrap();
		state.user.as_mut().unwrap().id = Id(owner + 1);
		assert!(!view.personal_media(&state));
		assert_eq!(view.personal_style(&state), 0);
		assert!(
			state
				.prepare_personal_images(&["emoji.gif"], &raw, &options)
				.is_none()
		);
		state.user.as_mut().unwrap().id = Id(owner);
		state.guilds[0].emojis.as_mut().unwrap()[1].available = false;
		assert!(
			state
				.prepare_personal_images(&["emoji.gif"], &raw, &options)
				.is_none()
		);
		state.guilds[0].emojis.as_mut().unwrap()[1].available = true;
		state.drafts.insert(channel, "Outra mensagem".into());
		let cmd = state
			.prepare_personal_images(&["emoji.gif"], &raw, &options)
			.unwrap();
		assert!(matches!(cmd,Command::Send{content,sticker:None,..} if content=="Boa partida!"));
		assert_eq!(state.drafts[&channel], "Outra mensagem");
		assert_eq!(
			state.pending.last().unwrap().draft_content.as_deref(),
			Some(draft.as_str())
		);
	}
}
