//! Per-user x64 MSI via native WiX 3 or cross-builds with wixl and msibuild.
use super::run_tool;
use std::{fs, path::Path};

fn escaped(text: &str) -> String {
	text.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
		.replace('"', "&quot;")
}

// WiX cannot automatically assign component IDs to files with HKCU key paths.
// Use a namespaced UUIDv8 from the install-relative path, never the staging PID.
fn component_guid(relative: &Path) -> String {
	use sha2::{Digest, Sha256};
	let mut digest = Sha256::new()
		.chain_update(b"app.nepocord.rust/msi/files/")
		.chain_update(relative.to_string_lossy().replace('\\', "/").to_lowercase())
		.finalize();
	digest[6] = (digest[6] & 0x0f) | 0x80;
	digest[8] = (digest[8] & 0x3f) | 0x80;
	let h = format!("{digest:X}");
	format!(
		"{}-{}-{}-{}-{}",
		&h[..8],
		&h[8..12],
		&h[12..16],
		&h[16..20],
		&h[20..32]
	)
}

fn tree(
	root: &Path,
	dir: &Path,
	next: &mut usize,
	refs: &mut String,
	folders: &mut String,
) -> Result<String, String> {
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
			let nested = tree(root, &path, next, refs, folders)?;
			folders.push_str(&format!(
				r#"<RemoveFolder Id="Empty{id}" Directory="D{id}" On="uninstall"/>"#
			));
			result.push_str(&format!(
				r#"<Directory Id="D{id}" Name="{name}">{nested}</Directory>"#
			));
		} else if kind.is_file() {
			let source = escaped(path.to_str().ok_or("Invalid source")?);
			if cfg!(windows) {
				let guid = component_guid(path.strip_prefix(root).map_err(|e| e.to_string())?);
				result.push_str(&format!(r#"<Component Id="C{id}" Guid="{guid}" Win64="yes"><File Id="F{id}" Name="{name}" Source="{source}"/><RegistryValue Root="HKCU" Key="Software\Nepocord\Rust\Files" Name="{guid}" Value="1" Type="integer" KeyPath="yes"/></Component>"#));
			} else {
				result.push_str(&format!(r#"<Component Id="C{id}" Guid="*" Win64="yes"><File Id="F{id}" Name="{name}" Source="{source}" KeyPath="yes"/></Component>"#));
			}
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
	let mut folders = String::new();
	let payload = tree(root, root, &mut 0, &mut refs, &mut folders)?;
	// MSI RemoveFolder applies only to empty directories, never user files.
	folders.push_str(r#"<RemoveFolder Id="EmptyApp" Directory="INSTALLDIR" On="uninstall"/><RemoveFolder Id="EmptyPrograms" Directory="LocalPrograms" On="uninstall"/>"#);
	let xml = include_str!("../../../packaging/windows/installer.wxs")
		.replace("@VERSION@", version)
		.replace("@EMPTY_FOLDERS@", if cfg!(windows) { &folders } else { "" })
		.replace(
			"@SHORTCUT_PROPERTY@",
			if cfg!(windows) {
				r#"<ShortcutProperty Key="System.AppUserModel.ID" Value="app.nepocord.rust"/>"#
			} else {
				""
			},
		)
		.replace("@PAYLOAD@", &payload)
		.replace("@COMPONENTS@", &refs);
	let source = root.join("payload.wxs");
	let idt = root.join("MsiShortcutProperty.idt");
	fs::write(&source, xml).map_err(|e| e.to_string())?;
	fs::create_dir_all("dist-installer").map_err(|e| e.to_string())?;
	let output = format!("dist-installer/Nepocord-Rust-{version}-Windows-x64.msi");
	if cfg!(windows) {
		let obj = root.join("payload.wixobj");
		let obj = obj.to_str().ok_or("Invalid WiX object path")?;
		run_tool(
			"candle.exe",
			&[
				"-nologo",
				"-arch",
				"x64",
				"-out",
				obj,
				source.to_str().ok_or("Invalid MSI source")?,
			],
		)?;
		run_tool("light.exe", &["-nologo", "-spdb", "-out", &output, obj])?;
		println!("MSI created: {output}");
		return Ok(());
	}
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
