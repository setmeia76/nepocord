//! Package the original Twemoji pixels in independently decodable, 64 KiB pages.
//! Keep the upstream atlas and its stable cell indices as the single source of truth.
use std::{env, fs, path::PathBuf};

fn main() {
	const ATLAS: &str = "../../assets/twemoji/atlas.png";
	println!("cargo:rerun-if-changed={ATLAS}");
	let pixels = image::open(ATLAS)
		.expect("bundled Twemoji atlas")
		.into_rgba8();
	assert_eq!(pixels.width(), 2048);
	assert_eq!(pixels.height() % 32, 0);
	let mut pages = Vec::new();
	let mut offsets = vec![0usize];
	for y in (0..pixels.height()).step_by(32) {
		for x in (0..pixels.width()).step_by(512) {
			let page = image::imageops::crop_imm(&pixels, x, y, 512, 32).to_image();
			image::ImageEncoder::write_image(
				image::codecs::png::PngEncoder::new(&mut pages),
				&page,
				512,
				32,
				image::ExtendedColorType::Rgba8,
			)
			.expect("encode Twemoji page");
			offsets.push(pages.len());
		}
	}
	let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
	fs::write(out.join("twemoji.bin"), pages).unwrap();
	fs::write(out.join("twemoji_offsets.rs"), format!("&{offsets:?}")).unwrap();
}
