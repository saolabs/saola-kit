//! `saola:add <target…>`: install the libraries a delivery target needs, so a project starts with `saola-kit` alone.
//!
//! Targets: `web` (SSR + static SPA); `electron`, `native` (Tauri desktop) and, on top of native, `ios` and `android` (Tauri mobile).
//! All but `web` build on `web`. Platform projects live in `platforms/<name>/` (see `.agents/saola/project-layout.md`). The plan is data ([`plan`]): each step is
//! one `cargo` or `npm` command with the reason for it, skipped when the project already has the dependency. `--dry-run`
//! prints the plan without running anything.
use laravel::console::{Console, command};
use std::path::Path;
use std::process::Command;

use crate::config_cmd::{ensure_config_file, ensure_server_views, resolve_target_shorthand, write_json_file};
use crate::platform::{command_for, electron_main_source, electron_package_json, relative_path, scaffold_target, sync_tauri_config};


fn configured_native(cfg: &serde_json::Value) -> Result<Vec<crate::config_cmd::ResolvedTarget>, String> {
    let targets = crate::config_cmd::resolve_all_apps(cfg)?;
    if targets.iter().any(|t| t.engine == "tauri") {
        return Ok(Vec::new());
    }
    Ok(targets.into_iter().filter(|t| matches!(t.engine.as_str(), "native" | "swiftui" | "compose")).collect())
}

/// What a target is for, shown by `saola:add` with no argument.
const TARGETS: &[(&str, &str)] = &[
    ("web", "Pages in a browser: server-rendered, and a static SPA built with saola dist"),
    ("electron", "A desktop app in Electron (platforms/electron) around the same build; needs only Node; includes web"),
    ("native", "Configured native platforms (preset native), otherwise Tauri; includes web"),
    ("ios", "SwiftUI or Tauri for iOS (needs Xcode); includes native"),
    ("android", "Compose or Tauri for Android (needs JDK 17, Android SDK and NDK); includes native"),
];

/// Tauri project: `tauri init` puts the Rust crate in `src-tauri/`.
const TAURI_DIR: &str = "platforms/tauri";
const TAURI_CRATE: &str = "platforms/tauri/src-tauri";
/// The built site each shell loads. A shell talks to the API across origins (absolute `apiUrl`, Bearer), so it has its own dist,
/// built from `sao.dist.<shell>.json` with `outDir` `build/<shell>`; `saola dist` writes it to `<outDir>/<context>`.
const TAURI_DIST: &str = "build/tauri/web";

/// The `dev` script of the Laravel for Rust skeleton, and the same with the process that compiles `.sao` views on save.
const SKELETON_DEV: &str = r#"concurrently --kill-others --names server,queue,vite --prefix-colors blue,green,magenta "npm run dev:server" "npm run dev:queue" "npm run dev:vite""#;
const SAO_DEV: &str = r#"concurrently --kill-others --names server,queue,sao,vite --prefix-colors blue,green,yellow,magenta "npm run dev:server" "npm run dev:queue" "npm run dev:sao" "npm run dev:vite""#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Directory to run in, relative to the project root.
    pub dir: &'static str,
    pub program: &'static str,
    pub args: Vec<String>,
    pub why: &'static str,
    /// Skip when `file` (relative to `dir`) already contains `needle`.
    pub present: Option<(&'static str, String)>,
    /// Skip when this executable is already on PATH.
    pub binary: Option<&'static str>,
}

impl Step {
    fn new(dir: &'static str, program: &'static str, args: &[&str], why: &'static str) -> Self {
        Self { dir, program, args: args.iter().map(|a| a.to_string()).collect(), why, present: None, binary: None }
    }
    fn skip_if_in(mut self, file: &'static str, needle: &str) -> Self {
        self.present = Some((file, needle.to_owned()));
        self
    }
    fn skip_if_binary(mut self, name: &'static str) -> Self {
        self.binary = Some(name);
        self
    }
    pub fn command_line(&self) -> String {
        let at = if self.dir == "." { String::new() } else { format!("(in {}) ", self.dir) };
        format!("{at}{} {}", self.program, self.args.join(" "))
    }
}

/// Targets the user can ask for, with their implied `web`. Unknown names are an error, not ignored.
pub fn resolve(requested: &[String]) -> Result<Vec<&'static str>, String> {
    let mut wanted: Vec<&'static str> = Vec::new();
    for name in requested {
        let Some((known, _)) = TARGETS.iter().find(|(t, _)| t == name) else {
            let names: Vec<&str> = TARGETS.iter().map(|(t, _)| *t).collect();
            return Err(format!("unknown target `{name}` (known: {})", names.join(", ")));
        };
        if *known != "web" && !wanted.contains(&"web") {
            wanted.push("web");
        }
        if matches!(*known, "ios" | "android") && !wanted.contains(&"native") {
            wanted.push("native");
        }
        if !wanted.contains(known) {
            wanted.push(known);
        }
    }
    Ok(wanted)
}

/// The steps for the resolved targets, in order, `web` first.
pub fn plan(targets: &[&str], app: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    for target in targets {
        match *target {
            "web" => {
                steps.push(Step::new(".", "npm", &["init", "-y"], "package.json for the client toolchain").skip_if_in("package.json", "\"name\""));
                steps.push(
                    Step::new(".", "npm", &["pkg", "set", "type=module"], "the client and saola dist are ES modules").skip_if_in("package.json", "\"type\": \"module\""),
                );
                steps.push(
                    Step::new(".", "cargo", &["add", "saola-kit", "--features", "page"], "pages: SaolaPage, views and SSR")
                        .skip_if_in("Cargo.toml", "\"page\""),
                );
                steps.push(
                    Step::new(".", "cargo", &["install", "saola-compiler"], "the `saola` command and rust-saoc, which compiles .sao to client JS and server templates")
                        .skip_if_binary("rust-saoc"),
                );
                steps.push(
                    Step::new(".", "npm", &["install", "@saolabs/client"], "the browser runtime")
                        .skip_if_in("package.json", "\"@saolabs/client\""),
                );
                steps.push(
                    Step::new(".", "npm", &["install", "-D", "@saolabs/builder@^2.1.0"], "what `saola` runs for compile, check, web and dist builds")
                        .skip_if_in("package.json", "\"@saolabs/builder\""),
                );
                for (script, command, why) in [
                    ("build:sao", "saola compile", "compiles the views in `serverViews`"),
                    ("dev:sao", "saola compile --watch", "compiles them again on every save"),
                ] {
                    steps.push(
                        Step::new(".", "npm", &["pkg", "set", &format!("scripts.{script}={command}")], why)
                            .skip_if_in("package.json", &format!("\"{script}\":")),
                    );
                }
                // A project that already pins Vite (the Laravel for Rust skeleton overrides it) keeps its own.
                steps.push(
                    Step::new(".", "npm", &["install", "-D", "vite@^7"], "Vite, for the dist build")
                        .skip_if_in("package.json", "\"vite\":"),
                );
            }
            "electron" => steps.push(
                Step::new("platforms/electron", "npm", &["install"], "Electron, electron-builder and @saolabs/electron for the shell project")
                    .skip_if_in("node_modules/.package-lock.json", "node_modules/@saolabs/electron"),
            ),
            "native" => {
                steps.push(
                    Step::new(".", "npm", &["install", "-D", "@tauri-apps/cli"], "Tauri CLI to build desktop and mobile apps")
                        .skip_if_in("package.json", "\"@tauri-apps/cli\""),
                );
                steps.push(
                    Step::new(".", "npm", &["pkg", "set", "scripts.tauri=tauri"], "the Xcode build phase runs `npm run tauri`")
                        .skip_if_in("package.json", "\"tauri\": \"tauri\""),
                );
                steps.push(
                    Step::new(
                        TAURI_DIR,
                        "npx",
                        &["tauri", "init", "--ci", "-d", ".", "-A", app, "-W", app, "-D", &format!("../../../{TAURI_DIST}"), "--before-dev-command", "", "--before-build-command", ""],
                        "the Tauri project (src-tauri/) that wraps the built site",
                    )
                    .skip_if_in("src-tauri/tauri.conf.json", ""),
                );
                steps.push(
                    Step::new(TAURI_CRATE, "cargo", &["add", "saola-tauri@0.2", "--ignore-rust-version"], "Tauri side of the client: OS keychain / Android Keystore for tokens, links and sign-in in the browser (tauri init pins rust-version 1.92, saola-tauri needs 1.99)")
                        .skip_if_in("Cargo.toml", "saola-tauri"),
                );
            }
            "ios" => steps.push(
                Step::new(TAURI_DIR, "npx", &["tauri", "ios", "init", "--ci"], "Xcode project under src-tauri/gen/apple")
                    .skip_if_in("src-tauri/gen/apple/ExportOptions.plist", ""),
            ),
            "android" => steps.push(
                Step::new(TAURI_DIR, "npx", &["tauri", "android", "init", "--ci"], "Gradle project under src-tauri/gen/android")
                    .skip_if_in("src-tauri/gen/android/gradlew", ""),
            ),
            _ => {}
        }
    }
    steps
}

/// Adds the `sao` process to `npm run dev`. Only the skeleton's own script is changed; for one the project wrote, the error says
/// what to add to it.
fn dev_step(package_json: &str) -> Result<Option<Step>, &'static str> {
    let package: serde_json::Value = serde_json::from_str(package_json).unwrap_or_default();
    match package["scripts"]["dev"].as_str() {
        Some(SKELETON_DEV) => {
            Ok(Some(Step::new(".", "npm", &["pkg", "set", &format!("scripts.dev={SAO_DEV}")], "`npm run dev` compiles .sao views on save")))
        }
        Some(own) if own.contains("dev:sao") || own.contains("saola compile") => Ok(None),
        _ => Err("web: `npm run dev:sao` compiles .sao views on save; run it next to the server, or add it to your own `dev` script"),
    }
}

/// Adds `/storage/saola` (exports and registries every compile and build writes) to `.gitignore`. False when it is there already.
fn ignore_storage(root: &Path, dry_run: bool) -> std::io::Result<bool> {
    let path = root.join(".gitignore");
    let current = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if current.lines().any(|line| line.trim().trim_matches('/') == "storage/saola") {
        return Ok(false);
    }
    if !dry_run {
        let gap = if current.is_empty() || current.ends_with('\n') { "" } else { "\n" };
        std::fs::write(path, format!("{current}{gap}/storage/saola\n"))?;
    }
    Ok(true)
}

/// Things to check by hand that no command here can install.
pub fn prerequisites(targets: &[&str]) -> Vec<&'static str> {
    let mut notes = Vec::new();
    if targets.contains(&"native") {
        notes.push("native: set `identifier` in platforms/tauri/src-tauri/tauri.conf.json to the app identifier from the design; it is permanent (changing it after release signs every user out)");
        notes.push("native: platforms/tauri/src-tauri/src/lib.rs must start from saola_tauri::browser(tauri::Builder::default()) and register saola_tauri::{secure_get, secure_set, secure_delete, open_url, sign_in}; saola:add does it unless the file already has its own invoke_handler");
        notes.push("native: desktop and mobile default to Tauri; initialize `sao.config.json` with `saola config:init` (or `saola app:add`), build the dist with `saola dist --app main:desktop --mode app`, then `tauri build` in platforms/tauri");
    }
    if targets.contains(&"ios") {
        notes.push("ios: needs Xcode; build with `npm run tauri -- ios build` or `ios dev`");
    }
    if targets.contains(&"android") {
        notes.push("android: needs JDK 17, the Android SDK and NDK (JAVA_HOME, ANDROID_HOME, NDK_HOME); build with `npm run tauri -- android build`");
    }
    if targets.contains(&"electron") {
        notes.push("electron: serve the saola dist output from app://saola and allow that origin in the API's CORS (see @saolabs/builder docs/STANDALONE_DIST.md); build the shell's dist into build/electron (saola dist with outDir build/electron), then `npm run start` or `npm run dist` in platforms/electron");
    }
    notes
}

fn already_done(root: &Path, step: &Step) -> bool {
    if let Some(name) = step.binary {
        // an outdated `rust-saoc` on PATH would pass a plain "is it there" check and fail at build time
        let ready = if name == "rust-saoc" {
            // a source checkout is built, not installed: the build says how when it is missing
            // and one from before 0.0.23 came without the `saola` command, which the npm scripts below call
            let has_saola = || Command::new("saola").arg("--help").output().is_ok();
            (crate::platform::find_compiler(root).is_some() && has_saola()) || crate::platform::compiler_source(root).is_some()
        } else {
            Command::new(name).arg("--help").output().is_ok()
        };
        if ready {
            return true;
        }
    }
    match &step.present {
        Some((file, needle)) => std::fs::read_to_string(root.join(step.dir).join(file)).is_ok_and(|text| text.contains(needle.as_str())),
        None => false,
    }
}

/// `lib.rs` from `tauri init` with `saola-tauri` registered (keychain, browser); `None` if it already has its own
/// `invoke_handler` or no builder to attach to (then it is the project's to edit).
fn register_saola_tauri(lib_rs: &str) -> Option<String> {
    const BUILDER: &str = "tauri::Builder::default()";
    if lib_rs.contains("invoke_handler") || !lib_rs.contains(BUILDER) {
        return None;
    }
    Some(lib_rs.replacen(
        BUILDER,
        "saola_tauri::browser(tauri::Builder::default())\n    .invoke_handler(tauri::generate_handler![saola_tauri::secure_get, saola_tauri::secure_set, saola_tauri::secure_delete, saola_tauri::open_url, saola_tauri::sign_in])",
        1,
    ))
}

/// The package name from `Cargo.toml`, used as the Tauri app and window name.
fn app_name(root: &Path) -> String {
    let text = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    text.lines()
        .find_map(|l| l.trim().strip_prefix("name").and_then(|r| r.trim_start().strip_prefix('=')).map(|v| v.trim().trim_matches('"').to_owned()))
        .unwrap_or_else(|| "app".into())
}

/// Install the libraries and platform projects a delivery target needs (`web`, `electron`, `native`, `ios`, `android`); with no target, list them.
#[command("saola:add")]
async fn add(
    /// Targets to add: web, electron, native, ios, android.
    targets: Vec<String>,
    /// Show the commands without running them.
    #[arg(long)]
    dry_run: bool,
    /// Optional native engine override for ios/android (tauri, swiftui, compose).
    #[arg(long)]
    engine: Option<String>,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    if targets.is_empty() {
        for (name, what) in TARGETS {
            console.line(format!("  {name:<9} {what}"));
        }
        console.line("Usage: saola add <target…> [--engine swiftui|compose|tauri] [--dry-run]");
        return Ok(());
    }
    let requested = resolve(&targets).map_err(laravel::Error::msg)?;
    let root = Path::new(".");
    if !root.join("Cargo.toml").is_file() {
        return Err(laravel::Error::msg("Run `saola add` in the application directory containing Cargo.toml"));
    }

    let (mut cfg, created_cfg) = if dry_run && !root.join(&config).exists() {
        (serde_json::json!({}), false)
    } else {
        ensure_config_file(root, &config)?
    };
    if created_cfg {
        console.step(format!("Created `{config}` (default preset)."));
    }

    let target_engine = |name: &str| -> Option<String> {
        if let Some(e) = &engine
            && matches!(name, "ios" | "android")
        {
            return Some(e.clone());
        }
        resolve_target_shorthand(&cfg, name).ok().map(|t| t.engine)
    };
    let ios_native = targets.iter().any(|t| t == "ios") && target_engine("ios").as_deref() == Some("swiftui");
    let android_native = targets.iter().any(|t| t == "android") && target_engine("android").as_deref() == Some("compose");

    let platforms = if engine.is_none() && targets.iter().any(|t| t == "native") && cfg.get("apps").is_some() {
        configured_native(&cfg).map_err(laravel::Error::msg)?
    } else {
        Vec::new()
    };
    let mut wanted: Vec<&'static str> = Vec::new();
    for step_target in requested {
        if step_target == "native"
            && (!platforms.is_empty() || !targets.iter().any(|t| t == "native"))
            && (!targets.iter().any(|t| t == "ios") || ios_native)
            && (!targets.iter().any(|t| t == "android") || android_native)
        {
            continue;
        }
        if (step_target == "ios" && ios_native) || (step_target == "android" && android_native) {
            continue;
        }
        wanted.push(step_target);
    }

    let mut failed = Vec::new();
    // the shell's package.json must exist before `npm install` runs in it
    if wanted.contains(&"electron") {
        let desktop = resolve_target_shorthand(&cfg, "desktop").ok();
        let configured = desktop.as_ref().filter(|t| t.engine == "electron");
        let plat = configured.map_or("platforms/electron", |t| t.platform_dir.trim_end_matches('/')).to_owned();
        let dist = configured.map_or_else(|| "build/electron/web".to_owned(), |t| format!("{}/{}", t.out_dir, t.context));
        let dist_rel = relative_path(Path::new(&plat), Path::new(&dist));
        let out_rel = relative_path(Path::new(&plat), Path::new("build/electron-installers"));
        let name = desktop.as_ref().map_or_else(|| app_name(root), |t| t.name.clone());
        let id = desktop.as_ref().map_or_else(|| "com.example.app".to_owned(), |t| t.id.clone());
        for (file, content) in [
            ("main.mjs", electron_main_source(&dist_rel)),
            ("package.json", electron_package_json(&name, &id, &dist_rel, &out_rel)),
            (".gitignore", "node_modules/\n".to_owned()),
        ] {
            let rel = format!("{plat}/{file}");
            let path = root.join(&rel);
            if path.exists() {
                console.line(format!("  ✓ already there: {rel}"));
            } else if dry_run {
                console.step(format!("write {rel}  — Electron shell project"));
            } else if let Err(e) = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, content)) {
                failed.push(format!("write {rel} ({e})"));
            }
        }
    }
    let mut steps = plan(&wanted, &app_name(root));
    let mut notes = prerequisites(&wanted);
    if wanted.contains(&"web") {
        // without `contexts` the project wrote `serverViews` by hand, or this is a dry run that has no config yet
        if cfg.get("contexts").is_some() && ensure_server_views(&mut cfg).map_err(laravel::Error::msg)? {
            console.step(format!("add serverViews to {config}  — what `saola compile` reads and writes"));
            if !dry_run {
                write_json_file(&config, &cfg)?;
            }
        }
        if ignore_storage(root, dry_run)? {
            console.step("add /storage/saola to .gitignore  — written by every compile and build");
        }
        match dev_step(&std::fs::read_to_string(root.join("package.json")).unwrap_or_default()) {
            Ok(step) => steps.extend(step),
            Err(note) => notes.push(note),
        }
    }
    for step in steps {
        if already_done(root, &step) {
            console.line(format!("  ✓ already there: {}", step.command_line()));
            continue;
        }
        console.step(format!("{}  — {}", step.command_line(), step.why));
        if dry_run {
            continue;
        }
        let dir = root.join(step.dir);
        if step.dir.starts_with("platforms/") {
            std::fs::create_dir_all(&dir).map_err(|e| laravel::Error::msg(e.to_string()))?;
        }
        if !dir.is_dir() {
            console.warn(format!("  skipped: {} does not exist yet", step.dir));
            continue;
        }
        match command_for(step.program).args(&step.args).current_dir(&dir).status() {
            Ok(status) if status.success() => {}
            Ok(status) => failed.push(format!("{} ({status})", step.command_line())),
            Err(error) => failed.push(format!("{} ({error})", step.command_line())),
        }
    }

    if wanted.contains(&"native") && !dry_run {
        let lib = root.join(TAURI_CRATE).join("src/lib.rs");
        if let Some(source) = std::fs::read_to_string(&lib).ok().and_then(|s| register_saola_tauri(&s)) {
            match std::fs::write(&lib, source) {
                Ok(()) => console.step(format!("Registered saola-tauri in {TAURI_CRATE}/src/lib.rs")),
                Err(e) => failed.push(format!("write {TAURI_CRATE}/src/lib.rs ({e})")),
            }
        }
    }

    if wanted.contains(&"native")
        && !dry_run
        && let Ok(desktop_target) = resolve_target_shorthand(&cfg, "desktop")
    {
        let _ = sync_tauri_config(root, &desktop_target, true);
    }

    let mut seen = std::collections::BTreeSet::new();
    for target in platforms {
        if !seen.insert((target.engine.clone(), target.platform_dir.clone())) {
            continue;
        }
        match scaffold_target(root, &cfg, &target, false, dry_run) {
            Ok(report) => {
                for path in report.created {
                    console.line(format!("  + {path}"));
                }
                for note in report.notes {
                    console.note("Note", note);
                }
            }
            Err(e) => failed.push(format!("scaffold {}:{} ({e})", target.app, target.target)),
        }
    }

    for (name, is_native) in [("ios", ios_native), ("android", android_native)] {
        if !is_native {
            continue;
        }
        if let Ok(mut resolved) = resolve_target_shorthand(&cfg, name) {
            if let Some(eng) = &engine
                && *eng != resolved.engine
            {
                // thư mục mặc định đi theo engine; `platformDir` người dùng khai riêng thì giữ
                let folder = |e: &str| match e {
                    "swiftui" => Some("apple"),
                    "compose" => Some("android"),
                    "tauri" => Some("tauri"),
                    "electron" => Some("electron"),
                    "native" => Some("desktop-native"),
                    _ => None,
                };
                if let (Some(old), Some(new)) = (folder(&resolved.engine), folder(eng))
                    && let Some(base) = resolved.platform_dir.strip_suffix(old)
                    && resolved.out_dir == format!("{}/generated", resolved.platform_dir)
                {
                    resolved.platform_dir = format!("{base}{new}");
                    resolved.out_dir = format!("{}/generated", resolved.platform_dir);
                }
                resolved.engine = eng.clone();
            }
            if !seen.insert((resolved.engine.clone(), resolved.platform_dir.clone())) {
                continue;
            }
            match scaffold_target(root, &cfg, &resolved, false, dry_run) {
                Ok(report) => {
                    for f in &report.created {
                        console.line(format!("  + {f}"));
                    }
                    for f in &report.existing {
                        console.line(format!("  ✓ exists: {f}"));
                    }
                    for n in &report.notes {
                        console.note("Note", n);
                    }
                }
                Err(e) => failed.push(format!("scaffold {name} ({e})")),
            }
        }
    }

    for note in notes {
        console.note("Before you build", note);
    }
    if failed.is_empty() {
        console.success(if dry_run { "Plan only; nothing was run." } else { "Libraries installed." });
        Ok(())
    } else {
        Err(laravel::Error::msg(format!("these steps failed, fix and rerun `saola add`:\n  {}", failed.join("\n  "))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(steps: &[Step]) -> Vec<String> {
        steps.iter().map(Step::command_line).collect()
    }

    #[test]
    fn native_install_respects_configured_engines() {
        for (preset, count) in [("default", 0), ("native", 5)] {
            let cfg = crate::config_cmd::init_config(serde_json::json!({}), preset, None, None, None, false).unwrap();
            assert_eq!(configured_native(&cfg).unwrap().len(), count);
        }
    }

    #[test]
    fn electron_and_native_include_web_once() {
        assert_eq!(resolve(&["native".into(), "electron".into()]).unwrap(), ["web", "native", "electron"]);
        assert_eq!(resolve(&["android".into()]).unwrap(), ["web", "native", "android"]);
        assert_eq!(resolve(&["web".into(), "web".into()]).unwrap(), ["web"]);
        assert!(resolve(&["mobile".into()]).unwrap_err().contains("known: web, electron, native, ios, android"));
    }

    #[test]
    fn web_installs_the_client_toolchain_and_the_compiler() {
        let lines = cmd(&plan(&["web"], "demo"));
        assert!(lines.iter().any(|l| l == "cargo add saola-kit --features page"));
        assert!(lines.iter().any(|l| l == "cargo install saola-compiler"));
        assert!(lines.iter().any(|l| l == "npm install @saolabs/client"));
        assert!(lines.iter().any(|l| l == "npm install -D @saolabs/builder@^2.1.0"));
        assert!(lines.iter().any(|l| l == "npm install -D vite@^7"));
    }

    #[test]
    fn dev_compiles_views_only_in_the_script_of_the_skeleton() {
        let package = |dev: &str| serde_json::json!({ "scripts": { "dev": dev } }).to_string();
        let step = dev_step(&package(SKELETON_DEV)).unwrap().unwrap();
        assert_eq!(step.args, ["pkg".to_owned(), "set".to_owned(), format!("scripts.dev={SAO_DEV}")]);
        assert!(dev_step(&package(SAO_DEV)).unwrap().is_none());
        assert!(dev_step(&package(&format!("{SKELETON_DEV} \"npm run mail\""))).is_err());
        assert!(dev_step("{}").is_err() && dev_step("").is_err());
    }

    #[test]
    fn scripts_of_the_project_are_kept() {
        let dir = std::env::temp_dir().join(format!("saola-add-scripts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("package.json"), r#"{"scripts":{"build:sao":"mine"}}"#).unwrap();
        let steps = plan(&["web"], "demo");
        let set = |value: &str| steps.iter().find(|s| s.args.last().is_some_and(|a| a == value)).unwrap();
        assert!(already_done(&dir, set("scripts.build:sao=saola compile")));
        assert!(!already_done(&dir, set("scripts.dev:sao=saola compile --watch")));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn storage_is_ignored_once() {
        let dir = std::env::temp_dir().join(format!("saola-add-ignore-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(".gitignore");
        std::fs::write(&file, "/target").unwrap();
        assert!(ignore_storage(&dir, true).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "/target");
        assert!(ignore_storage(&dir, false).unwrap());
        assert!(!ignore_storage(&dir, false).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "/target\n/storage/saola\n");
        std::fs::write(&file, "storage/saola/\n").unwrap();
        assert!(!ignore_storage(&dir, false).unwrap());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn electron_installs_inside_its_own_project() {
        let steps = plan(&["electron"], "demo");
        assert!(steps.iter().any(|s| s.dir == "platforms/electron" && s.command_line().ends_with("npm install")));
    }

    #[test]
    fn native_builds_the_tauri_project_under_platforms() {
        let steps = plan(&["native"], "demo");
        let init = steps.iter().find(|s| s.args.first().map(String::as_str) == Some("tauri") && s.args.get(1).map(String::as_str) == Some("init")).unwrap();
        assert_eq!(init.dir, "platforms/tauri");
        assert!(init.args.windows(2).any(|w| w == ["-A", "demo"]));
        assert!(steps.iter().any(|s| s.dir == "platforms/tauri/src-tauri" && s.args.first().map(String::as_str) == Some("add") && s.args.contains(&"--ignore-rust-version".to_string())));
        assert!(steps.iter().all(|s| s.dir != "build/app"));
        assert!(prerequisites(&["native"]).iter().any(|n| n.contains("identifier")));
    }

    #[test]
    fn mobile_targets_init_the_tauri_mobile_projects() {
        let lines = cmd(&plan(&["ios", "android"], "demo"));
        assert!(lines.iter().any(|l| l.ends_with("npx tauri ios init --ci")));
        assert!(lines.iter().any(|l| l.ends_with("npx tauri android init --ci")));
        assert!(prerequisites(&["android"]).iter().any(|n| n.contains("NDK")));
    }

    #[test]
    fn saola_tauri_is_registered_once() {
        let fresh = "pub fn run() {\n  tauri::Builder::default()\n    .setup(|_| Ok(()))\n}\n";
        let patched = register_saola_tauri(fresh).unwrap();
        assert!(patched.contains("  saola_tauri::browser(tauri::Builder::default())\n") && patched.contains("saola_tauri::sign_in]") && patched.contains(".setup("));
        assert!(register_saola_tauri(&patched).is_none());
    }

    #[test]
    fn app_name_comes_from_cargo_toml() {
        let dir = std::env::temp_dir().join(format!("saola-add-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"my-app\"\nversion = \"0.1.0\"\n").unwrap();
        assert_eq!(app_name(&dir), "my-app");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn steps_already_satisfied_are_skipped() {
        let dir = std::env::temp_dir().join(format!("saola-add-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("package.json"), r#"{"name":"x","dependencies":{"@saolabs/client":"1"}}"#).unwrap();
        let steps = plan(&["web"], "demo");
        let client = steps.iter().find(|s| s.args.contains(&"@saolabs/client".to_string())).unwrap();
        let builder = steps.iter().find(|s| s.args.contains(&"@saolabs/builder@^2.1.0".to_string())).unwrap();
        assert!(already_done(&dir, client));
        assert!(!already_done(&dir, builder));
        std::fs::remove_dir_all(dir).ok();
    }
}
