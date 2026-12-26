//! `saola:install`: a fresh Laravel for Rust app that registered `SaolaServiceProvider::new()` gets a
//! first screen for the web and for every app platform. Existing files are never overwritten.
use laravel::console::{Console, command};
use std::{fs, path::Path};

const PROVIDER: &str = "crate::saola::provider()";
const CONFIGURE: &str = "Application::configure()";
/// Browser pages and native apps write without a CSRF token.
const SAME_ORIGIN: &str = "\n        .with_middleware(|middleware, _| saola_kit::origin::SameOrigin::new().install(middleware))";
const CONTEXTS: [&str; 3] = ["web", "app", "mobile"];

/// Scaffold the contexts, a first page and the HTML shell of a new Saola app.
#[command("saola:install")]
async fn install_app(console: &mut Console) -> laravel::Result<()> {
    if !cfg!(feature = "page") {
        return Err(laravel::Error::msg("Run `cargo add saola-kit --features page` first"));
    }
    for line in install(Path::new(".")).map_err(laravel::Error::msg)? {
        console.line(line);
    }
    console.line("Next:");
    console.line("  cargo run -- saola:config:init --preset split-mobile --name \"My App\" --id com.example.app");
    console.line("  cargo run -- saola:add web native && cargo run -- saola:platform:init");
    console.line("  cargo run -- saola:build web && cargo run -- serve");
    console.line("Sessions live in the database (the skeleton uses Postgres): start it, set DB_* in .env if needed, then `cargo run -- migrate`.");
    Ok(())
}

fn write_new(root: &Path, rel: &str, body: &str, log: &mut Vec<String>) -> Result<(), String> {
    let path = root.join(rel);
    if path.exists() {
        log.push(format!("  = kept {rel}"));
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{rel}: {e}"))?;
    }
    fs::write(&path, body).map_err(|e| format!("{rel}: {e}"))?;
    log.push(format!("  + {rel}"));
    Ok(())
}

/// `src/app.rs` with the bare provider replaced by the app's own; `None` if there is no bare one.
fn use_app_provider(app_rs: &str) -> Option<String> {
    let start = ["saola_kit::SaolaServiceProvider::new()", "SaolaServiceProvider::new()"]
        .into_iter()
        .find_map(|needle| app_rs.find(needle).map(|at| (at, needle.len())))?;
    let (at, len) = start;
    // A provider that is already configured belongs to the project.
    if app_rs[at + len..].trim_start().starts_with('.') {
        return None;
    }
    let mut out = format!("{}{PROVIDER}{}", &app_rs[..at], &app_rs[at + len..]);
    if !out.contains("SameOrigin") {
        out = out.replacen(CONFIGURE, &format!("{CONFIGURE}{SAME_ORIGIN}"), 1);
    }
    let import = "use saola_kit::SaolaServiceProvider;\n";
    if out.replacen(import, "", 1).find("SaolaServiceProvider").is_none() {
        out = out.replacen(import, "", 1);
    }
    Some(out)
}

/// The skeleton's welcome page also answers `/`, which the web context now serves.
fn without_welcome_route(web_rs: &str) -> Option<String> {
    let route = "    route.get(\"/\", welcome::show);\n";
    web_rs.contains(route).then(|| {
        web_rs.replacen(route, "", 1).replacen("use crate::http::handlers::welcome;\n", "", 1)
    })
}

fn install(root: &Path) -> Result<Vec<String>, String> {
    let read = |rel: &str| fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"));
    let write = |rel: &str, body: String| fs::write(root.join(rel), body).map_err(|e| format!("{rel}: {e}"));
    let mut log = Vec::new();

    // Wire first: if the app cannot be wired, nothing is scaffolded.
    let app_rs = read("src/app.rs")?;
    let lib = if root.join("src/lib.rs").is_file() { "src/lib.rs" } else { "src/main.rs" };
    let lib_rs = read(lib)?;
    let wired = app_rs.contains(PROVIDER);
    let new_app = use_app_provider(&app_rs);
    if !wired && new_app.is_none() {
        return Err("src/app.rs has no bare `SaolaServiceProvider::new()`. Add `.with_providers(|providers| { providers.add(saola_kit::SaolaServiceProvider::new()); })` and run again; a provider you configured yourself is left alone.".to_owned());
    }

    write_new(root, "src/saola.rs", include_str!("../assets/install/saola.rs.stub"), &mut log)?;
    for context in CONTEXTS {
        let view = include_str!("../assets/install/home.sao.stub");
        write_new(root, &format!("resources/saola/{context}/views/modules/home/index.sao"), view, &mut log)?;
        write_new(root, &format!("resources/saola/{context}/assets/css/app.css"), include_str!("../assets/install/app.css.stub"), &mut log)?;
    }
    write_new(root, "resources/views/_system/app.html", include_str!("../assets/install/shell.html.stub"), &mut log)?;

    if let Some(body) = new_app {
        write("src/app.rs", body)?;
        log.push("  ~ src/app.rs uses crate::saola::provider()".to_owned());
    }
    if !lib_rs.contains("mod saola;") {
        write(lib, format!("mod saola;\n{lib_rs}"))?;
        log.push(format!("  ~ {lib} declares mod saola"));
    }
    if let Ok(web) = read("src/routes/web.rs")
        && let Some(body) = without_welcome_route(&web)
    {
        write("src/routes/web.rs", body)?;
        log.push("  ~ src/routes/web.rs: removed the welcome route on `/`".to_owned());
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_skeleton_is_wired_once_and_keeps_its_files() {
        let root = std::env::temp_dir().join(format!("saola-install-{}", std::process::id()));
        fs::create_dir_all(root.join("src/routes")).unwrap();
        fs::write(root.join("src/app.rs"), "use saola_kit::SaolaServiceProvider;\nfn f() { p.add(SaolaServiceProvider::new()); }\n").unwrap();
        fs::write(root.join("src/lib.rs"), "mod app;\n").unwrap();
        fs::write(root.join("src/routes/web.rs"), "use crate::http::handlers::welcome;\n\npub fn routes() {\n    route.get(\"/\", welcome::show);\n}\n").unwrap();

        install(&root).unwrap();
        assert_eq!(fs::read_to_string(root.join("src/app.rs")).unwrap(), "fn f() { p.add(crate::saola::provider()); }\n");
        assert!(fs::read_to_string(root.join("src/lib.rs")).unwrap().starts_with("mod saola;\n"));
        assert!(!fs::read_to_string(root.join("src/routes/web.rs")).unwrap().contains("welcome"));
        let view = |context: &str| fs::read_to_string(root.join(format!("resources/saola/{context}/views/modules/home/index.sao"))).unwrap();
        assert!(!view("web").contains("@pageStart") && !view("web").contains("@pageEnd"));
        assert!(!view("mobile").contains("@pageStart"));

        fs::write(root.join("src/saola.rs"), "// mine\n").unwrap();
        install(&root).unwrap();
        assert_eq!(fs::read_to_string(root.join("src/saola.rs")).unwrap(), "// mine\n");
        assert_eq!(fs::read_to_string(root.join("src/lib.rs")).unwrap().matches("mod saola;").count(), 1);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_configured_or_missing_provider_is_left_alone() {
        assert!(use_app_provider("x.add(SaolaServiceProvider::new()\n    .with_module(A));").is_none());
        assert!(use_app_provider("fn configure() {}").is_none());
    }

    #[test]
    fn a_new_app_checks_the_origin_instead_of_a_token() {
        let app = use_app_provider("Application::configure()\n        .with_providers(|p| p.add(SaolaServiceProvider::new()))").unwrap();
        assert_eq!(app, format!("Application::configure(){SAME_ORIGIN}\n        .with_providers(|p| p.add(crate::saola::provider()))"));
    }
}
