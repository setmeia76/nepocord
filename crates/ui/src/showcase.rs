//! Personal choices stay local until the user explicitly publishes a status.
use crate::{MessagingUi, design};
use client_core::{State, auth::AuthState, showcase::without_tag};
use model::{OwnPresence, PresenceStatus, studio::SpeechEffect as Fx};

fn fits(status: &str) -> bool {
	status.encode_utf16().count() <= 128
		&& OwnPresence {
			custom_status: status.to_owned(),
			..Default::default()
		}
		.valid()
}

impl MessagingUi {
	pub(crate) fn speech_controls(&mut self, ui: &mut egui::Ui, state: &State) {
		design::group(ui, "Efeitos ao falar", |ui| {
			design::label(ui, "Meu efeito na chamada e no overlay");
			ui.horizontal_wrapped(|ui| {
				ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
				for (effect, name) in [
					(Fx::Off, "Sem efeito"),
					(Fx::Fire, "Fogo"),
					(Fx::Electric, "Raios"),
					(Fx::Orbit, "Órbita"),
					(Fx::Hearts, "Corações"),
				] {
					let kind = if self.studio.speech_effect == effect {
						design::ButtonKind::Primary
					} else {
						design::ButtonKind::Outline
					};
					if design::button(ui, name, kind).clicked() {
						self.studio.speech_effect = effect;
					}
				}
			});
			if let Some(user) = state.user.as_ref() {
				ui.add_space(6.);
				ui.horizontal(|ui| {
					let avatar = self.avatars.show_quiet(ui, user, 38., state.demo);
					let enabled = self.studio.show_speech_effects
						&& !self.studio.high_contrast
						&& !self.studio.reduce_motion;
					let effect = if enabled {
						self.studio.speech_effect
					} else {
						Fx::Off
					};
					if effect == Fx::Off {
						ui.painter().circle_stroke(
							avatar.rect.center(),
							18.,
							egui::Stroke::new(2., design::palette(ui).positive),
						);
					} else {
						speak_art(ui, avatar.rect, effect, self.studio.economy);
					}
					ui.add_space(5.);
					design::label(ui, "Prévia ao falar");
				});
				ui.add_space(6.);
			}
			design::hint(
				ui,
				"O efeito aparece ao falar. Você pode compartilhá-lo mesmo com o overlay desligado no seu PC.",
			);
			design::card_divider(ui);
			design::switch(
				ui,
				"Mostrar efeitos de fala",
				Some("Desligue para ver apenas um aro em quem está falando, inclusive você."),
				&mut self.studio.show_speech_effects,
			);
			design::switch(
				ui,
				"Mostrar visuais de perfil compartilhados",
				Some("Exibe cores e selos decorativos de outros usuários do Nepocord."),
				&mut self.studio.show_shared_profiles,
			);
			if self.studio.reduce_motion || self.studio.high_contrast {
				design::hint(
					ui,
					"A redução de movimento e o alto contraste pausam as animações do overlay.",
				);
			}
			self.share_controls(ui, state, false);
		});
		ui.add_space(24.);
	}

	pub(crate) fn share_controls(
		&mut self,
		ui: &mut egui::Ui,
		state: &State,
		include_profile: bool,
	) {
		let old = &self.own_presence.custom_status;
		let base = without_tag(old).to_owned();
		let marked = base != *old;
		let profile = if include_profile && state.personal_owner() {
			self.studio.profile_look()
		} else {
			None
		};
		let next = state.showcase_preview(old, self.studio.speech_effect, profile);
		let chosen = next != base;
		if !chosen && !marked {
			return;
		}
		design::card_divider(ui);
		design::label(ui, "Compartilhar pelo status");
		design::hint(
			ui,
			"O marcador fica visível no Discord, inclusive no app oficial. Quem receber seu status no Nepocord compatível poderá ver o efeito. Editar ou expirar o status encerra o compartilhamento.",
		);
		if !include_profile && state.personal_owner() {
			design::hint(
				ui,
				"Esta opção publica só a fala. Para incluir o perfil, use Nepocord ADM em Bater papo.",
			);
		}
		let connected =
			state.gateway_connected && state.auth == AuthState::Authenticated && !state.demo;
		let visible = self.own_presence.status != PresenceStatus::Invisible;
		let valid = fits(&next);
		let changed = next != *old;
		if chosen {
			ui.label(egui::RichText::new(&next).monospace());
		}
		if connected && !self.own_presence_status.is_empty() {
			design::hint(ui, self.own_presence_status);
		}
		if !connected {
			design::hint(ui, "Conecte-se ao Discord para alterar o status.");
		} else if !visible {
			design::hint(ui, "No modo invisível, seu visual fica oculto.");
		} else if !valid {
			design::hint(
				ui,
				"O status com o marcador passa do limite. Encurte o texto do seu status para compartilhar.",
			);
		} else if !changed && chosen {
			design::hint(ui, "Este marcador já está no seu status.");
		}
		ui.horizontal_wrapped(|ui| {
			if chosen
				&& ui
					.add_enabled_ui(connected && valid && changed && visible, |ui| {
						design::button(
							ui,
							if profile.is_some() {
								"Compartilhar visual"
							} else {
								"Compartilhar efeito"
							},
							design::ButtonKind::Primary,
						)
					})
					.inner
					.clicked()
			{
				self.apply_showcase_status(next);
			}
			if marked
				&& ui
					.add_enabled_ui(connected && fits(&base), |ui| {
						design::button(ui, "Remover do status", design::ButtonKind::Outline)
					})
					.inner
					.clicked()
			{
				self.apply_showcase_status(base);
			}
		});
	}
}

// A few small primitives around the rim of an already visible avatar. The
// overlay has its own native renderer so there is no texture upload here.
pub(super) fn speak_art(ui: &egui::Ui, rect: egui::Rect, effect: Fx, economy: bool) {
	use egui::{Color32 as C, Shape, Stroke, vec2};
	use std::f32::consts::TAU;
	if effect == Fx::Off || !ui.is_rect_visible(rect) {
		return;
	}
	let center = rect.center();
	let radius = rect.width().min(rect.height()) * 0.5;
	let s = (radius * 0.16).clamp(2., 6.);
	let step = if economy { 100 } else { 70 };
	ui.ctx()
		.request_repaint_after(std::time::Duration::from_millis(step));
	let t = ui.input(|i| (i.time % 60.) as f32);
	let phase = (t * 1000. / step as f32).floor() * step as f32 * 0.001;
	let p = ui.painter();
	let radial = |a: f32, r: f32| center + vec2(a.cos(), a.sin()) * r;
	let tint = match effect {
		Fx::Fire => C::from_rgb(255, 129, 55),
		Fx::Electric => C::from_rgb(112, 188, 255),
		Fx::Orbit => C::from_rgb(171, 128, 255),
		Fx::Hearts => C::from_rgb(255, 111, 168),
		Fx::Off => return,
	};
	p.circle_stroke(center, radius - 0.7, Stroke::new(1.7, tint));
	match effect {
		Fx::Fire => {
			for n in 0..9 {
				let a = TAU * (0.56 + 0.048 * n as f32);
				let h = (phase * 10. + n as f32 * 1.9).sin();
				let base = radial(a, radius - 0.5);
				let peak = radial(a + 0.02 * h, radius + s * (1.6 + 0.8 * h));
				p.add(Shape::convex_polygon(
					vec![
						radial(a - 0.14, radius - 1.),
						peak,
						radial(a + 0.14, radius - 1.),
					],
					tint,
					Stroke::NONE,
				));
				p.circle_filled(base, s * 0.46, C::from_rgb(255, 226, 111));
			}
		}
		Fx::Electric => {
			for n in 0..2 {
				let a = n as f32 * TAU * 0.5 + phase * 1.6;
				let points = (0..=8)
					.map(|k| {
						let zig = if k % 2 == 0 {
							0.
						} else {
							1.4 + 0.55 * (k as f32 + phase * 17.).sin()
						};
						radial(a + k as f32 * 0.17, radius + zig * s)
					})
					.collect::<Vec<_>>();
				p.add(Shape::line(
					points.clone(),
					Stroke::new(2.6, C::from_rgb(81, 103, 255)),
				));
				p.add(Shape::line(
					points,
					Stroke::new(1.1, C::from_rgb(218, 253, 255)),
				));
			}
		}
		Fx::Orbit => {
			for n in 0..3 {
				for k in (0..7).rev() {
					let a = phase * 2.6 + n as f32 * TAU / 3. - k as f32 * 0.09;
					p.circle_filled(
						radial(a, radius + s * 0.64),
						s * (0.83 - 0.1 * k as f32),
						if k == 0 { C::WHITE } else { tint },
					);
				}
			}
		}
		Fx::Hearts => {
			for n in 0..3 {
				let a = n as f32 * TAU / 3. - phase * 0.96;
				let r = s * (0.66 + 0.16 * (phase * 7. + n as f32).sin());
				let mid = radial(a, radius + r);
				for dx in [-0.6, 0.6] {
					p.circle_filled(mid + vec2(dx, -0.4) * r, r * 0.79, tint);
				}
				p.add(Shape::convex_polygon(
					vec![
						mid + vec2(-1.29, 0.) * r,
						mid + vec2(1.29, 0.) * r,
						mid + vec2(0., 1.48) * r,
					],
					tint,
					Stroke::NONE,
				));
			}
		}
		Fx::Off => {}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn preserves_existing_status_and_deadline() {
		let mut view = MessagingUi::default();
		let tag = "Em jogo [Nepo:Fogo]";
		view.own_presence.custom_status = "Em jogo".to_owned();
		view.own_presence.expires_at_ms = Some(123);
		view.own_presence_expires = Some(123);
		view.apply_showcase_status(tag.to_owned());
		assert!(view.own_presence_changed);
		view.apply_showcase_status(without_tag(tag).to_owned());
		assert_eq!(&view.own_presence.custom_status, "Em jogo");
		assert_eq!(view.own_presence.expires_at_ms, Some(123));
		view.apply_showcase_status(String::new());
		assert_eq!(view.own_presence.expires_at_ms, None);
		assert_eq!(view.own_presence_expires, None);
	}
	#[test]
	fn no_truncation_on_status_overflow() {
		assert!(fits(&"🌙".repeat(64)));
		assert!(!fits(&format!("{} [Nepo:Fogo]", "🌙".repeat(60))));
		assert!(!fits(&"a".repeat(129)));
	}
}
