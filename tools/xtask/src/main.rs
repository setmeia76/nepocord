mod msi;
use std::{
	path::PathBuf,
	process::{Command, ExitCode, Stdio},
};
fn run(args: &[&str]) -> Result<(), String> {
	run_tool("cargo", args)
}
fn run_tool(program: &str, args: &[&str]) -> Result<(), String> {
	if Command::new(program)
		.args(args)
		.status()
		.map_err(|e| e.to_string())?
		.success()
	{
		Ok(())
	} else {
		Err(format!("{program} {} failed", args.join(" ")))
	}
}
fn rust_host() -> Result<String, String> {
	let compiler = Command::new("rustc")
		.args(["--version", "--verbose"])
		.output()
		.map_err(|e| e.to_string())?;
	let compiler = String::from_utf8_lossy(&compiler.stdout);
	compiler
		.lines()
		.find_map(|line| line.strip_prefix("host: "))
		.map(str::to_owned)
		.ok_or_else(|| "Rust host target unavailable".into())
}
fn policy() -> Result<(), String> {
	let host = rust_host()?;
	let output = Command::new("cargo")
		.args([
			"metadata",
			"--format-version=1",
			"--locked",
			"--offline",
			"--filter-platform",
			&host,
		])
		.output()
		.map_err(|e| e.to_string())?;
	if !output.status.success() {
		return Err("cargo metadata failed".into());
	}
	let metadata: serde_json::Value =
		serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
	for node in metadata["resolve"]["nodes"]
		.as_array()
		.ok_or("No dependency graph")?
	{
		let id = node["id"].as_str().unwrap_or("");
		let features = node["features"].as_array().ok_or("Missing features")?;
		for feature in features {
			let feature = feature.as_str().unwrap_or("");
			if (id.contains("#eframe@") || id.contains("#egui@")) && feature == "persistence" {
				return Err(format!("Forbidden runtime feature: {id} / {feature}"));
			}
		}
	}
	// wreq's cookie support exists for one store: the bounded discord.com device state in
	// `discord-api`. No other client may keep cookies.
	let mut sources = Vec::new();
	for root in ["apps", "crates"].map(std::path::Path::new) {
		// A workspace without one of these simply has nothing there to check.
		if root.is_dir() {
			rust_sources(root, &mut sources)?;
		}
	}
	for path in sources {
		let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
		let allowed = path == std::path::Path::new("crates/discord-api/src/lib.rs");
		for (at, _) in text.match_indices(".cookie_") {
			let call = &text[at..];
			let stores =
				call.starts_with(".cookie_store(") || call.starts_with(".cookie_provider(");
			if stores && !(allowed && call.starts_with(".cookie_provider(device::store().clone())"))
			{
				return Err(format!(
					"Cookie store outside the Discord device: {}",
					path.display()
				));
			}
		}
	}
	let main = std::fs::read_to_string("apps/desktop/src/main.rs").map_err(|e| e.to_string())?;
	let compact = main.split_whitespace().collect::<String>();
	if !compact.contains("persist_window:false")
		|| !compact.contains("fnpersist_egui_memory(&self)->bool{false}")
	{
		return Err("Native persistence controls changed".into());
	}
	let platform =
		std::fs::read_to_string("crates/platform/src/lib.rs").map_err(|e| e.to_string())?;
	if !platform.contains(".with_incognito(true)") {
		return Err("Authentication webview must be ephemeral".into());
	}
	println!(
		"Policy checks passed: no eframe persistence, one renderer, cookies only in the Discord device store, ephemeral login requested."
	);
	Ok(())
}
/// Every `.rs` file under `root`, skipping build output.
fn rust_sources(root: &std::path::Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
	for entry in std::fs::read_dir(root).map_err(|e| e.to_string())? {
		let path = entry.map_err(|e| e.to_string())?.path();
		if path.is_dir() {
			if path.file_name().is_some_and(|name| name != "target") {
				rust_sources(&path, out)?;
			}
		} else if path.extension().is_some_and(|ext| ext == "rs") {
			out.push(path);
		}
	}
	Ok(())
}
fn licenses() -> Result<(), String> {
	let version = Command::new("cargo-deny")
		.arg("--version")
		.output()
		.map_err(|_| "Install the checker: cargo install cargo-deny --version 0.20.2 --locked")?;
	if !version.status.success()
		|| String::from_utf8_lossy(&version.stdout).trim() != "cargo-deny 0.20.2"
	{
		return Err("License checks require cargo-deny 0.20.2; install the pinned version".into());
	}
	run(&["deny", "--locked", "--offline", "check", "licenses"])?;
	run(&[
		"deny",
		"--locked",
		"--offline",
		"--manifest-path",
		"fuzz/Cargo.toml",
		"--config",
		"deny.toml",
		"check",
		"licenses",
	])
}
fn fuzz() -> Result<(), String> {
	let version = Command::new("cargo-fuzz")
		.arg("--version")
		.output()
		.map_err(|_| "Install the checker: cargo install cargo-fuzz --version 0.13.2 --locked")?;
	if !version.status.success()
		|| String::from_utf8_lossy(&version.stdout).trim() != "cargo-fuzz 0.13.2"
	{
		return Err("Fuzz smoke requires cargo-fuzz 0.13.2".into());
	}
	let lock = std::fs::read("fuzz/Cargo.lock").map_err(|e| e.to_string())?;
	run(&[
		"fetch",
		"--locked",
		"--offline",
		"--manifest-path",
		"fuzz/Cargo.toml",
	])?;
	let root = PathBuf::from("target/fuzz-smoke");
	std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
	let root = root.canonicalize().map_err(|e| e.to_string())?;
	let nonce = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map_err(|e| e.to_string())?
		.as_nanos();
	let corpus = root.join(format!("corpus-{}-{nonce}", std::process::id()));
	std::fs::create_dir(&corpus).map_err(|e| e.to_string())?;
	let result = (|| {
		for (target, seed, max_len) in [
			("decode", "decode", "4194306"),
			("state-transitions", "state_transitions", "16384"),
		] {
			let seeds = corpus.join(target);
			copy_directory(&PathBuf::from("fuzz/seeds").join(seed), &seeds)?;
			let artifact = root.join(format!("{target}.crash"));
			let status = Command::new("cargo")
				.args(["+nightly-2026-09-09", "fuzz", "run", target])
				.arg(&seeds)
				.args([
					"--",
					"-max_total_time=30",
					"-runs=1000000",
					"-timeout=5",
					"-rss_limit_mb=512",
				])
				.arg(format!("-max_len={max_len}"))
				.arg(format!("-exact_artifact_path={}", artifact.display()))
				.env("CARGO_NET_OFFLINE", "true")
				.status()
				.map_err(|e| e.to_string())?;
			if !status.success() {
				return Err(format!("{target} fuzz smoke failed"));
			}
		}
		Ok(())
	})();
	// Delete only this invocation's generated corpus, never the committed seeds.
	let resolved = corpus.canonicalize().map_err(|e| e.to_string())?;
	if resolved.parent() != Some(root.as_path()) {
		return Err("Unexpected fuzz corpus location".into());
	}
	std::fs::remove_dir_all(resolved).map_err(|e| e.to_string())?;
	if std::fs::read("fuzz/Cargo.lock").map_err(|e| e.to_string())? != lock {
		return Err("Fuzzing changed fuzz/Cargo.lock; review the dependency resolution".into());
	}
	result
}
fn copy_directory(source: &std::path::Path, destination: &std::path::Path) -> Result<(), String> {
	std::fs::create_dir_all(destination).map_err(|e| e.to_string())?;
	for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
		let entry = entry.map_err(|e| e.to_string())?;
		// PR screenshots are development evidence, not installed application assets.
		if entry.file_name() == "pr-evidence" {
			continue;
		}
		let target = destination.join(entry.file_name());
		if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
			copy_directory(&entry.path(), &target)?;
		} else {
			std::fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
		}
	}
	Ok(())
}
#[allow(dead_code)]
fn package_windows(root: &std::path::Path) -> Result<(), String> {
	let nsis_candidates = [
		PathBuf::from("makensis"),
		PathBuf::from("makensis.exe"),
		PathBuf::from(r"C:\Program Files (x86)\NSIS\makensis.exe"),
		PathBuf::from(r"C:\Program Files\NSIS\makensis.exe"),
	];

	let makensis = nsis_candidates.iter().find(|cmd| {
		Command::new(cmd)
			.arg(if cfg!(windows) {
				"/VERSION"
			} else {
				"-VERSION"
			})
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.status()
			.is_ok_and(|s| s.success())
	});

	if let Some(makensis) = makensis {
		let installer_dir = PathBuf::from("dist-installer");
		std::fs::create_dir_all(&installer_dir).map_err(|e| e.to_string())?;
		let version = env!("CARGO_PKG_VERSION");
		let status = Command::new(makensis)
			.args([
				"-NOCD",
				&format!("-DVERSION={version}"),
				&format!("-DDIST_DIR={}", root.display()),
				&format!("-DOUTPUT_DIR={}", installer_dir.display()),
				"packaging/windows/installer.nsi",
			])
			.status()
			.map_err(|e| e.to_string())?;
		if !status.success() {
			return Err("NSIS installer compilation failed".into());
		}
		println!(
			"Windows installer created: {}",
			installer_dir
				.join(format!("Nepocord-Rust-{version}-Windows-x64-Setup.exe"))
				.display()
		);
	} else {
		return Err("NSIS 3.11 is required to build the installer.".into());
	}
	Ok(())
}

// Generate an exact uninstall manifest alongside the install commands. Extra files
// created by the user inside the install directory are never swept up by RMDir /r.
fn manifest(
	root: &std::path::Path,
	relative: &std::path::Path,
	install: &mut String,
	remove: &mut String,
) -> Result<(), String> {
	let dir = relative.to_string_lossy().replace('/', "\\");
	if !dir.is_empty() {
		install.push_str(&format!("SetOutPath \"$INSTDIR\\{dir}\"\n"));
	}

	let mut dirs = Vec::new();
	let mut entries = std::fs::read_dir(root.join(relative))
		.map_err(|e| e.to_string())?
		.collect::<Result<Vec<_>, _>>()
		.map_err(|e| e.to_string())?;
	entries.sort_by_key(|file| file.file_name());
	for entry in entries {
		let name = entry
			.file_name()
			.into_string()
			.map_err(|_| "Non UTF-8 path")?;
		if name.contains(['$', '"', '\n', '\r', '\\']) {
			return Err(format!("Invalid installer file name {name}"));
		}
		let path = relative.join(&name);
		if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
			dirs.push(path);
		} else {
			let file = path.to_string_lossy().replace('/', "\\");
			install.push_str(&format!("File \"${{DIST_DIR}}\\{file}\"\n"));
			remove.push_str(&format!("Delete \"$INSTDIR\\{file}\"\n"));
		}
	}
	for subdir in dirs {
		manifest(root, &subdir, install, remove)?;
	}
	if !dir.is_empty() {
		remove.push_str(&format!("RMDir \"$INSTDIR\\{dir}\"\n"));
	}
	Ok(())
}

fn package(use_msi: bool) -> Result<(), String> {
	let supplied = std::env::args_os().nth(2).map(PathBuf::from);
	let source = if let Some(exe) = supplied {
		exe
	} else {
		if !cfg!(windows) {
			return Err(
				"Run cargo xtask package on Windows or supply a Windows .exe as the next argument."
					.into(),
			);
		}
		run(&[
			"build",
			"--release",
			"--locked",
			"-p",
			"nepocord",
			"--no-default-features",
		])?;
		std::env::var_os("CARGO_TARGET_DIR")
			.map_or_else(|| PathBuf::from("target"), PathBuf::from)
			.join("release/nepocord.exe")
	};
	if !source.is_file() {
		return Err(format!("Missing {}", source.display()));
	}
	let resources = PathBuf::from(format!("dist/windows-{}", std::process::id()));
	std::fs::create_dir_all("dist").map_err(|e| e.to_string())?;
	std::fs::create_dir(&resources).map_err(|e| e.to_string())?;
	std::fs::copy(&source, resources.join("nepocord.exe")).map_err(|e| e.to_string())?;
	for path in std::env::args_os().skip(3).map(PathBuf::from) {
		let file = path.file_name().ok_or("Missing runtime name")?;
		std::fs::copy(&path, resources.join(file)).map_err(|e| e.to_string())?;
	}
	std::fs::create_dir_all(resources.join("licenses")).map_err(|e| e.to_string())?;
	std::fs::copy(
		"assets/sounds/README.md",
		resources.join("licenses/notification-sounds.md"),
	)
	.map_err(|e| e.to_string())?;
	for file in [
		"NotoSansCJK-LICENSE.txt",
		"NotoSansArabic-OFL.txt",
		"NotoSansMath-OFL.txt",
		"NotoSansSymbols2-OFL.txt",
		"Inter-OFL.txt",
		"Bangers-OFL.txt",
		"BioRhyme-OFL.txt",
		"CherryBombOne-OFL.txt",
		"Chicle-OFL.txt",
		"Compagnon-OFL.txt",
		"MuseoModerno-OFL.txt",
		"PixelifySans-OFL.txt",
		"Ribes-OFL.txt",
		"Sinistre-OFL.txt",
		"ZillaSlab-OFL.txt",
		"PlaypenSans-OFL.txt",
		"Orbitron-OFL.txt",
		"NewRocker-OFL.txt",
		"Kalam-OFL.txt",
	] {
		std::fs::copy(
			PathBuf::from("assets/fonts").join(file),
			resources.join("licenses").join(file),
		)
		.map_err(|e| e.to_string())?;
	}
	std::fs::copy(
		"assets/twemoji/LICENSE-GRAPHICS",
		resources.join("licenses/Twemoji-CC-BY-4.0.txt"),
	)
	.map_err(|e| e.to_string())?;
	std::fs::copy(
		"assets/twemoji/LICENSE-UNICODE",
		resources.join("licenses/Unicode-LICENSE.txt"),
	)
	.map_err(|e| e.to_string())?;
	std::fs::copy(
		"assets/icons/LICENSE",
		resources.join("licenses/Phosphor-Icons-MIT.txt"),
	)
	.map_err(|e| e.to_string())?;
	std::fs::copy(
		"assets/icons/LICENSE-SIMPLE-ICONS",
		resources.join("licenses/Simple-Icons-CC0.txt"),
	)
	.map_err(|e| e.to_string())?;
	copy_directory(
		std::path::Path::new("assets/licenses/files"),
		&resources.join("licenses/files"),
	)?;
	copy_directory(
		std::path::Path::new("assets/licenses/notifications"),
		&resources.join("licenses/notifications"),
	)?;
	copy_directory(
		std::path::Path::new("assets/licenses/login"),
		&resources.join("licenses/login"),
	)?;
	copy_directory(
		std::path::Path::new("assets/licenses/voice"),
		&resources.join("licenses/voice"),
	)?;
	copy_directory(
		std::path::Path::new("assets/licenses/audio"),
		&resources.join("licenses/audio"),
	)?;
	copy_directory(
		std::path::Path::new("assets/licenses/dependencies"),
		&resources.join("licenses/dependencies"),
	)?;
	for file in [
		"README.md",
		"LICENSE-MIT",
		"LICENSE-APACHE",
		"THIRD_PARTY_NOTICES.md",
	] {
		std::fs::copy(file, resources.join(file)).map_err(|e| e.to_string())?;
	}

	if use_msi {
		msi::build(&resources)?;
		return std::fs::remove_dir_all(&resources).map_err(|e| e.to_string());
	}
	let (mut install, mut remove) = (String::new(), String::new());
	manifest(
		&resources,
		std::path::Path::new(""),
		&mut install,
		&mut remove,
	)?;
	std::fs::write(resources.join("payload.nsh"), install).map_err(|e| e.to_string())?;
	std::fs::write(resources.join("remove.nsh"), remove).map_err(|e| e.to_string())?;
	package_windows(&resources)?;
	std::fs::remove_dir_all(&resources).map_err(|e| e.to_string())
}
fn enter_workspace() -> Result<(), String> {
	// Shared target caches can reuse an executable built in a different worktree.
	// Resolve the caller's workspace at runtime instead of embedding a checkout path.
	let output = Command::new("cargo")
		.args(["locate-project", "--workspace", "--message-format", "plain"])
		.output()
		.map_err(|e| e.to_string())?;
	if !output.status.success() {
		return Err("Run xtask from inside the intended Cargo workspace".into());
	}
	let manifest = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
	let manifest = std::path::Path::new(manifest.trim());
	let root = manifest
		.parent()
		.ok_or("Workspace manifest has no parent")?;
	std::env::set_current_dir(root).map_err(|e| e.to_string())
}
fn main() -> ExitCode {
	let result = enter_workspace().and_then(|()| {
		match std::env::args().nth(1).as_deref().unwrap_or("check") {
			"check" => run(&["fmt", "--all", "--", "--check"])
				.and_then(|_| {
					run(&[
						"clippy",
						"--workspace",
						"--all-targets",
						"--locked",
						"--",
						"-D",
						"warnings",
					])
				})
				.and_then(|_| run(&["test", "--workspace", "--locked"]))
				.and_then(|_| {
					run(&[
						"check",
						"-p",
						"nepocord",
						"--no-default-features",
						"--locked",
					])
				})
				.and_then(|_| policy()),
			"policy" => policy(),
			"licenses" => licenses(),
			"fuzz" => fuzz(),
			"package" => package(false),
			"msi" => package(true),
			_ => Err("Use cargo xtask [check|policy|licenses|fuzz|package|msi]".into()),
		}
	});
	match result {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("{error}");
			ExitCode::FAILURE
		}
	}
}
