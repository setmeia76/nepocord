//! Per-user x64 MSI for cross-builds. All paths originate in the staging directory.
use super::run_tool;
use std::{fs, path::Path};

fn escaped(text: &str) -> String {
	text.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
		.replace('"', "&quot;")
}

fn tree(dir: &Path, next: &mut usize, refs: &mut String) -> Result<String, String> {
	let mut entries = fs::read_dir(dir)
		.map_err(|e| e.to_string())?
		.collect::<Result<Vec<_>, _>>()
		.map_err(|e| e.to_string())?;
	entries.sort_by_key(|e| e.file_name());
	let mut result = String::new();
	for entry in entries {
		*next += 1;
		let id = *next;
		let path = entry.path();
		let name = escaped(entry.file_name().to_str().ok_or("Invalid file name")?);
		let kind = entry.file_type().map_err(|e| e.to_string())?;
		if kind.is_dir() {
			let nested = tree(&path, next, refs)?;
			result.push_str(&format!(
				r#"<Directory Id="D{id}" Name="{name}">{nested}</Directory>"#
			));
		} else if kind.is_file() {
			let source = escaped(path.to_str().ok_or("Invalid source")?);
			result.push_str(&format!(r#"<Component Id="C{id}" Guid="*" Win64="yes"><File Id="F{id}" Name="{name}" Source="{source}" KeyPath="yes"/></Component>"#));
			refs.push_str(&format!(r#"<ComponentRef Id="C{id}"/>"#));
		} else {
			return Err("Unexpected link in MSI staging directory".into());
		}
	}
	Ok(result)
}

pub(super) fn build(root: &Path) -> Result<(), String> {
	let version = env!("CARGO_PKG_VERSION");
	let mut refs = String::new();
	let payload = tree(root, &mut 0, &mut refs)?;
	let xml = include_str!("../../../packaging/windows/installer.wxs")
		.replace("@VERSION@", version)
		.replace("@PAYLOAD@", &payload)
		.replace("@COMPONENTS@", &refs);
	let source = root.join("payload.wxs");
	let idt = root.join("MsiShortcutProperty.idt");
	fs::write(&source, xml).map_err(|e| e.to_string())?;
	// Windows shell notifications route by AppUserModelID, matching the Rust client.
	fs::write(
		&idt,
		concat!(
			"MsiShortcutProperty\tShortcut_\tPropertyKey\tPropVariantValue\r\n",
			"s72\ts72\ts255\ts255\r\n",
			"MsiShortcutProperty\tMsiShortcutProperty\r\n",
			"AppID\tStartNepocord\tSystem.AppUserModel.ID\tapp.nepocord.rust\r\n",
		),
	)
	.map_err(|e| e.to_string())?;
	fs::create_dir_all("dist-installer").map_err(|e| e.to_string())?;
	let output = format!("dist-installer/Nepocord-Rust-{version}-Windows-x64.msi");
	run_tool(
		"wixl",
		&[
			"-a",
			"x64",
			"-o",
			&output,
			source.to_str().ok_or("Invalid MSI source")?,
		],
	)?;
	run_tool(
		"msibuild",
		&[&output, "-i", idt.to_str().ok_or("Invalid shortcut table")?],
	)?;
	// wixl defaults to en-US in summary information even for a pt-BR product.
	run_tool(
		"msibuild",
		&[
			&output,
			"-s",
			"Nepocord Rust Edition",
			"Nepocord contributors",
			"x64;1046",
		],
	)?;
	println!("MSI created: {output}");
	Ok(())
}
