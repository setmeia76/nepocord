//! Share an ordinary image on demand. No clipboard read, profile update, upload or texture cache.
use crate::design;
use resvg::tiny_skia::{
	Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, Rect,
	SpreadMode, Stroke, Transform,
};
use skrifa::{
	FontRef, MetadataProvider,
	instance::{LocationRef, Size},
	outline::{DrawSettings, OutlinePen},
};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 360;

pub(crate) fn controls(
	ui: &mut egui::Ui,
	state: &client_core::State,
	style: model::studio::ProfileLook,
) {
	let Some(user) = state.user.as_ref() else {
		return;
	};
	let id = ui.scope_id().with(("card-copy", state.generation, style));
	let now = ui.input(|i| i.time);
	if design::button(ui, "Copiar cartão", design::ButtonKind::Outline).clicked() {
		let name = state
			.own_profile
			.data
			.as_ref()
			.filter(|p| p.user.id == user.id)
			.and_then(|p| p.global_name.as_deref())
			.filter(|name| !name.trim().is_empty())
			.unwrap_or(&user.name);
		let image = render(name, style);
		ui.data_mut(|d| d.insert_temp(id, (now + 3., image.is_some())));
		if let Some(image) = image {
			ui.ctx().copy_image(image);
		}
	}
	let hint = if let Some((until, ok)) = ui.data(|d| d.get_temp::<(f64, bool)>(id))
		&& until > now
	{
		ui.ctx()
			.request_repaint_after(std::time::Duration::from_secs_f64(until - now));
		if ok {
			"Cartão copiado. Cole com Ctrl+V na conversa e confira antes de enviar."
		} else {
			"Não foi possível desenhar o cartão com este nome."
		}
	} else {
		"Cria uma imagem com seu nome de exibição. Cole com Ctrl+V onde puder enviar anexos."
	};
	design::hint(ui, hint);
}

// Accumulate outlines without a second font atlas. The final transform inverts the font Y axis.
#[derive(Default)]
struct Pen {
	path: PathBuilder,
	x: f32,
}

impl OutlinePen for Pen {
	fn move_to(&mut self, x: f32, y: f32) {
		self.path.move_to(self.x + x, y);
	}
	fn line_to(&mut self, x: f32, y: f32) {
		self.path.line_to(self.x + x, y);
	}
	fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
		self.path.quad_to(self.x + a, b, self.x + x, y);
	}
	fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
		self.path
			.cubic_to(self.x + a, b, self.x + c, d, self.x + x, y);
	}
	fn close(&mut self) {
		self.path.close();
	}
}

fn lettering(canvas: &mut Pixmap, text: &str, size: f32, x: f32, y: f32) -> Option<()> {
	let face = FontRef::new(include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")).ok()?;
	let location = LocationRef::default();
	let size = Size::new(size);
	let outlines = face.outline_glyphs();
	let map = face.charmap();
	let metrics = face.glyph_metrics(size, location);
	let mut pen = Pen::default();
	for ch in text.trim().chars().filter(|c| !c.is_control()).take(64) {
		let Some(id) = map.map(ch) else { continue };
		if !ch.is_whitespace() {
			outlines
				.get(id)?
				.draw(DrawSettings::unhinted(size, location), &mut pen)
				.ok()?;
		}
		pen.x += metrics.advance_width(id)?;
	}
	let path = pen.path.finish()?;
	let scale = (510. / path.bounds().width().max(1.)).min(1.);
	let baseline = y + (path.bounds().top() + path.bounds().bottom()) * 0.5 * scale;
	let at = Transform::from_row(
		scale,
		0.,
		0.,
		-scale,
		x - path.bounds().left() * scale,
		baseline,
	);
	canvas.fill_path(&path, &paint(0xffffff, 255), FillRule::Winding, at, None);
	Some(())
}

fn color(rgb: u32, a: u8) -> Color {
	Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a)
}

fn paint(rgb: u32, a: u8) -> Paint<'static> {
	let mut ink = Paint::default();
	ink.set_color(color(rgb, a));
	ink
}

fn star(x: f32, y: f32, r: f32) -> Option<Path> {
	let d = r * 0.16;
	let mut p = PathBuilder::new();
	p.move_to(x, y - r);
	p.cubic_to(x + d, y - d, x + d, y - d, x + r, y);
	p.cubic_to(x + d, y + d, x + d, y + d, x, y + r);
	p.cubic_to(x - d, y + d, x - d, y + d, x - r, y);
	p.cubic_to(x - d, y - d, x - d, y - d, x, y - r);
	p.close();
	p.finish()
}

fn render(name: &str, style: model::studio::ProfileLook) -> Option<egui::ColorImage> {
	let (first, last) = (style.first, style.last);
	let base = ((first >> 2) & 0x3f3f3f) | 0x100e20;
	let mut canvas = Pixmap::new(WIDTH, HEIGHT)?;
	let background = Paint {
		shader: LinearGradient::new(
			Point::from_xy(0., 300.),
			Point::from_xy(960., 60.),
			vec![
				GradientStop::new(0., color(0x0b0e26, 255)),
				GradientStop::new(0.43, color(base, 255)),
				GradientStop::new(0.78, color(first, 255)),
				GradientStop::new(1., color(last, 255)),
			],
			SpreadMode::Pad,
			Transform::identity(),
		)?,
		..Default::default()
	};
	canvas.fill_rect(
		Rect::from_xywh(0., 0., WIDTH as f32, HEIGHT as f32)?,
		&background,
		Transform::identity(),
		None,
	);
	let white = paint(0xffffff, 255);
	let fill = |canvas: &mut Pixmap, path: Path, ink: &Paint<'_>| {
		canvas.fill_path(&path, ink, FillRule::Winding, Transform::identity(), None);
	};
	// Orbital curves and a four-point star, with ample space for the name on the left.
	for (w, h, angle, alpha) in [
		(460., 145., -38., 140),
		(562., 236., -38., 80),
		(344., 282., 46., 80),
	] {
		let oval = Rect::from_xywh(765. - w * 0.5, 180. - h * 0.5, w, h)?;
		canvas.stroke_path(
			&PathBuilder::from_oval(oval)?,
			&paint(0xffffff, alpha),
			&Stroke {
				width: 1.8,
				..Default::default()
			},
			Transform::from_rotate_at(angle, 765., 180.),
			None,
		);
	}
	fill(&mut canvas, star(765., 180., 110.)?, &white);
	fill(&mut canvas, star(765., 180., 38.)?, &paint(base, 255));
	for (x, y, r) in [
		(656., 114., 18.),
		(870., 239., 26.),
		(828., 58., 9.),
		(923., 180., 8.),
		(588., 255., 10.),
		(685., 307., 6.),
	] {
		fill(&mut canvas, star(x, y, r)?, &white);
	}
	for x in [64., 89.] {
		fill(
			&mut canvas,
			PathBuilder::from_oval(Rect::from_xywh(x, 56., 21., 30.)?)?,
			&white,
		);
		fill(
			&mut canvas,
			PathBuilder::from_circle(x + 12., 70., 6.)?,
			&paint(base, 255),
		);
	}
	lettering(&mut canvas, "Nepocord", 29., 124., 71.)?;
	lettering(&mut canvas, name, 83., 64., 195.)?;
	canvas.fill_rect(
		Rect::from_xywh(64., 286., 84., 5.)?,
		&paint(last, 255),
		Transform::identity(),
		None,
	);
	Some(egui::ColorImage::from_rgba_premultiplied(
		[WIDTH as usize, HEIGHT as usize],
		canvas.data(),
	))
}

#[cfg(test)]
mod tests {
	#[test]
	fn card_uses_only_display_text_and_selected_palette() {
		let render = |text: &str, personal_style| {
			super::render(
				text,
				model::studio::Preferences {
					personal_style,
					..Default::default()
				}
				.profile_look()
				.unwrap(),
			)
		};
		let art = render("Lúcia", 1).unwrap();
		assert_eq!(art.resolution(), [960, 360]);
		assert!(art.pixels().iter().all(|p| p.a() == 255));
		assert_ne!(art, render("Lúcia", 2).unwrap());
		assert_ne!(art, render("Lua", 1).unwrap());
		assert!(render(&"M".repeat(256), 3).is_some());
		assert!(render("  \n", 1).is_none());
	}
}
