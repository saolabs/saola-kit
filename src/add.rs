//! `saola:add <target…>`: install the libraries a delivery target needs, so a project starts with `saola-kit` alone.
//!
//! Targets: `web` (SSR + static SPA), `electron` and `native` (both build on `web`). The plan is data ([`plan`]): each step is
//! one `cargo` or `npm` command with the reason for it, skipped when the project already has the dependency. `--dry-run`
//! prints the plan without running anything.
use laravel::console::{Console, command};
use std::path::Path;
use std::process::Command;

const GIT_NATIVE: &str = "https://github.com/saolabs/saola-native";

/// What a target is for, shown by `saola:add` with no argument.
const TARGETS: &[(&str, &str)] = &[
    ("web", "Pages in a browser: server-rendered, and a static SPA built with sao-dist"),
    ("electron", "A desktop app in Electron around the same build (needs only Node); includes web"),
    ("native", "A desktop or mobile app in Tauri with keychain-backed login (iOS/Android need their SDKs); includes web"),
];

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
        if matches!(*known, "electron" | "native") && !wanted.contains(&"web") {
            wanted.push("web");
        }
        if !wanted.contains(known) {
            wanted.push(known);
        }
    }
    Ok(wanted)
}

/// The steps for the resolved targets, in order, `web` first.
pub fn plan(targets: &[&str]) -> Vec<Step> {
    let mut steps = Vec::new();
    for target in targets {
        match *target {
            "web" => {
                steps.push(Step::new(".", "npm", &["init", "-y"], "package.json for the client toolchain").skip_if_in("package.json", "\"name\""));
                steps.push(
                    Step::new(".", "npm", &["pkg", "set", "type=module"], "the client and sao-dist are ES modules").skip_if_in("package.json", "\"type\": \"module\""),
                );
                steps.push(
                    Step::new(".", "cargo", &["add", "saola-kit", "--features", "page"], "pages: SaolaPage, views and SSR")
                        .skip_if_in("Cargo.toml", "\"page\""),
                );
                steps.push(
                    Step::new(".", "cargo", &["install", "saola-compiler"], "rust-saoc: compiles .sao to client JS and server templates")
                        .skip_if_binary("rust-saoc"),
                );
                steps.push(
                    Step::new(".", "npm", &["install", "@saolabs/client"], "the browser runtime")
                        .skip_if_in("package.json", "\"@saolabs/client\""),
                );
                steps.push(
                    Step::new(".", "npm", &["install", "-D", "@saolabs/builder", "vite@^7"], "sao-dist and the Vite build (Vite 7 is the tested major)")
                        .skip_if_in("package.json", "\"@saolabs/builder\""),
                );
            }
            "electron" => steps.push(
                Step::new(
                    ".",
                    "npm",
                    &["install", "-D", "electron", "electron-builder", "@saolabs/electron@github:saolabs/saola-electron"],
                    "Electron shell: app:// origin, safeStorage token vault, packaging",
                )
                .skip_if_in("package.json", "\"@saolabs/electron\""),
            ),
            "native" => {
                steps.push(
                    Step::new(".", "npm", &["install", "-D", "@tauri-apps/cli"], "Tauri CLI to build desktop and mobile apps")
                        .skip_if_in("package.json", "\"@tauri-apps/cli\""),
                );
                steps.push(
                    Step::new("build/app", "cargo", &["add", "saola-native", "--git", GIT_NATIVE], "Tauri plugin: OS keychain / Android Keystore for tokens")
                        .skip_if_in("Cargo.toml", "saola-native"),
                );
            }
            _ => {}
        }
    }
    steps
}

/// Things to check by hand that no command here can install.
pub fn prerequisites(targets: &[&str]) -> Vec<&'static str> {
    let mut notes = Vec::new();
    if targets.contains(&"native") {
        notes.push("native: desktop needs only Rust + the system webview; iOS needs Xcode; Android needs JDK 17, the Android SDK and NDK");
        notes.push("native: build/app is the Tauri project (`npx tauri init`); saola-native is added there once it exists");
    }
    if targets.contains(&"electron") {
        notes.push("electron: serve the sao-dist output from app://saola and allow that origin in the API's CORS (see @saolabs/builder docs/STANDALONE_DIST.md)");
    }
    notes
}

fn already_done(root: &Path, step: &Step) -> bool {
    if let Some(name) = step.binary
        && Command::new(name).arg("--help").output().is_ok()
    {
        return true;
    }
    match &step.present {
        Some((file, needle)) => std::fs::read_to_string(root.join(step.dir).join(file)).is_ok_and(|text| text.contains(needle.as_str())),
        None => false,
    }
}

/// Install the libraries a delivery target needs (`web`, `electron`, `native`); with no target, list them.
#[command("saola:add")]
async fn add(
    /// Targets to add: web, electron, native.
    targets: Vec<String>,
    /// Show the commands without running them.
    #[arg(long)]
    dry_run: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    if targets.is_empty() {
        for (name, what) in TARGETS {
            console.line(format!("  {name:<9} {what}"));
        }
        console.line("Usage: saola:add <target…> [--dry-run]");
        return Ok(());
    }
    let wanted = resolve(&targets).map_err(laravel::Error::msg)?;
    let root = Path::new(".");
    if !root.join("Cargo.toml").is_file() {
        return Err(laravel::Error::msg("Run saola:add in the application directory containing Cargo.toml"));
    }
    let mut failed = Vec::new();
    for step in plan(&wanted) {
        if already_done(root, &step) {
            console.line(format!("  ✓ already there: {}", step.command_line()));
            continue;
        }
        console.step(format!("{}  — {}", step.command_line(), step.why));
        if dry_run {
            continue;
        }
        let dir = root.join(step.dir);
        if !dir.is_dir() {
            console.warn(format!("  skipped: {} does not exist yet", step.dir));
            continue;
        }
        match Command::new(step.program).args(&step.args).current_dir(&dir).status() {
            Ok(status) if status.success() => {}
            Ok(status) => failed.push(format!("{} ({status})", step.command_line())),
            Err(error) => failed.push(format!("{} ({error})", step.command_line())),
        }
    }
    for note in prerequisites(&wanted) {
        console.note("Before you build", note);
    }
    if failed.is_empty() {
        console.success(if dry_run { "Plan only; nothing was run." } else { "Libraries installed." });
        Ok(())
    } else {
        Err(laravel::Error::msg(format!("these steps failed, fix and rerun saola:add:\n  {}", failed.join("\n  "))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(steps: &[Step]) -> Vec<String> {
        steps.iter().map(Step::command_line).collect()
    }

    #[test]
    fn electron_and_native_include_web_once() {
        assert_eq!(resolve(&["native".into(), "electron".into()]).unwrap(), ["web", "native", "electron"]);
        assert_eq!(resolve(&["web".into(), "web".into()]).unwrap(), ["web"]);
        assert!(resolve(&["mobile".into()]).unwrap_err().contains("known: web, electron, native"));
    }

    #[test]
    fn web_installs_the_client_toolchain_and_the_compiler() {
        let lines = cmd(&plan(&["web"]));
        assert!(lines.iter().any(|l| l == "cargo add saola-kit --features page"));
        assert!(lines.iter().any(|l| l == "cargo install saola-compiler"));
        assert!(lines.iter().any(|l| l == "npm install @saolabs/client"));
        assert!(lines.iter().any(|l| l == "npm install -D @saolabs/builder vite@^7"));
    }

    #[test]
    fn electron_installs_the_scoped_package_and_skips_it_when_present() {
        let steps = plan(&["electron"]);
        let step = steps.iter().find(|s| s.args.iter().any(|a| a.starts_with("@saolabs/electron"))).unwrap();
        assert!(step.command_line().contains("@saolabs/electron@github:saolabs/saola-electron"));
        let dir = std::env::temp_dir().join(format!("saola-add-el-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("package.json"), r#"{"devDependencies":{"@saolabs/electron":"1"}}"#).unwrap();
        assert!(already_done(&dir, step));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn native_works_inside_the_tauri_project() {
        let steps = plan(&["native"]);
        assert!(steps.iter().any(|s| s.dir == "build/app" && s.args.first().map(String::as_str) == Some("add")));
        assert!(prerequisites(&["native"]).iter().any(|n| n.contains("Android")));
    }

    #[test]
    fn steps_already_satisfied_are_skipped() {
        let dir = std::env::temp_dir().join(format!("saola-add-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("package.json"), r#"{"name":"x","dependencies":{"@saolabs/client":"1"}}"#).unwrap();
        let steps = plan(&["web"]);
        let client = steps.iter().find(|s| s.args.contains(&"@saolabs/client".to_string())).unwrap();
        let builder = steps.iter().find(|s| s.args.contains(&"@saolabs/builder".to_string())).unwrap();
        assert!(already_done(&dir, client));
        assert!(!already_done(&dir, builder));
        std::fs::remove_dir_all(dir).ok();
    }
}
