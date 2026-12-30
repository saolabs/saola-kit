//! The `.env` files of a packaged app: where it finds its server (`SAOLA_DIST_*`, read the way `sao-dist` reads them), and the keys
//! that sign it.
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Write, path::Path};

pub const API_URL: &str = "SAOLA_DIST_API_URL";
const PRODUCTION: &str = ".env.production";
const PRODUCTION_BODY: &str = "# Address of your server, without a trailing slash. `saola:build --release` puts it into every app (iOS, Android, desktop).\n# It is public: keep passwords and keys out of this file.\n# SAOLA_DIST_API_URL=https://api.example.com\n";

/// `SAOLA_DIST_*` for a build in `mode` (`production` with `--release`). The shell wins over the files, and `.env.<mode>` over `.env`.
/// The framework exports `.env` into the process, so a value equal to the one in `.env` does not count as set in the shell.
pub fn load(root: &Path, mode: &str) -> Result<BTreeMap<String, String>, String> {
    load_from(root, mode, std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))))
}

fn load_from(root: &Path, mode: &str, process: impl Iterator<Item = (String, String)>) -> Result<BTreeMap<String, String>, String> {
    let read = |name: &str| -> Result<Vec<(String, String)>, String> {
        let path = root.join(name);
        if !path.is_file() {
            return Ok(Vec::new());
        }
        let vars: Vec<(String, String)> = dotenvy::from_path_iter(&path).and_then(Iterator::collect).map_err(|e| format!("{name}: {e}"))?;
        Ok(vars.into_iter().filter(|(k, v)| k.starts_with("SAOLA_DIST_") && !v.is_empty()).collect())
    };
    let base: BTreeMap<String, String> = read(".env")?.into_iter().collect();
    let mut env = base.clone();
    for name in [".env.local".to_owned(), format!(".env.{mode}"), format!(".env.{mode}.local")] {
        env.extend(read(&name)?);
    }
    env.extend(process.filter(|(k, v)| k.starts_with("SAOLA_DIST_") && !v.is_empty() && base.get(k) != Some(v)));
    Ok(env)
}

/// Resolves the `${VAR:-fallback}` of every `apiUrl` in the config with `env`.
pub fn expand_api_urls(config: &mut Value, env: &BTreeMap<String, String>) {
    match config {
        Value::Object(map) => {
            for (key, value) in map {
                match value {
                    Value::String(url) if key == "apiUrl" => {
                        *url = crate::config_cmd::expand_template(url, &|name| env.get(name).cloned().or_else(|| std::env::var(name).ok()));
                    }
                    other => expand_api_urls(other, env),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| expand_api_urls(item, env)),
        _ => {}
    }
}

/// Creates `.env.production` with the line to fill in, or adds that line to an existing file. True when it wrote something.
pub fn scaffold(root: &Path) -> std::io::Result<bool> {
    let path = root.join(PRODUCTION);
    let current = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if current.contains(API_URL) {
        return Ok(false);
    }
    let gap = if current.is_empty() { "" } else if current.ends_with('\n') { "\n" } else { "\n\n" };
    fs::write(path, format!("{current}{gap}{PRODUCTION_BODY}"))?;
    Ok(true)
}

/// The variables Gradle signs a release with (`app/build.gradle.kts`).
pub const ANDROID_SIGNING: [&str; 4] =
    ["SAOLA_ANDROID_KEYSTORE", "SAOLA_ANDROID_STORE_PASSWORD", "SAOLA_ANDROID_KEY_ALIAS", "SAOLA_ANDROID_KEY_PASSWORD"];
const APPLE_SIGNING: [&str; 1] = ["SAOLA_APPLE_TEAM_ID"];

/// Lists the signing keys of an `engine` in `.env`, and in `.env.example` for the rest of the team, so nobody has to know their names.
/// Only keys a file does not mention are added, at its end; a commented one counts as mentioned. A file that does not exist is not
/// created: the application would start without the rest of its settings. Returns what was added (with `dry_run`, what would be).
pub fn scaffold_signing(root: &Path, engine: &str, platform_dir: &str, dry_run: bool) -> std::io::Result<Vec<String>> {
    let (keys, about): (&[&str], String) = match engine {
        "swiftui" => (
            &APPLE_SIGNING,
            "# Signs the iOS app (`saola build <app>:ios --device --release`): the Team ID of your Apple Developer account, on\n# developer.apple.com under Membership details.\n".into(),
        ),
        "compose" => (
            &ANDROID_SIGNING,
            format!(
                "# Signs the Android app (`saola build <app>:android --release`). Create the key once, inside {platform_dir}, and back it up:\n#   keytool -genkeypair -v -keystore release.jks -keyalg RSA -keysize 2048 -validity 10000 -alias upload\n# Then set SAOLA_ANDROID_KEYSTORE=release.jks (a path from {platform_dir}), and write the passwords in 'single quotes'.\n"
            ),
        ),
        _ => return Ok(Vec::new()),
    };
    let mut added = Vec::new();
    for name in [".env", ".env.example"] {
        let path = root.join(name);
        let current = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let missing: Vec<&str> = keys.iter().copied().filter(|key| !mentions(&current, key)).collect();
        if missing.is_empty() {
            continue;
        }
        if !dry_run {
            let gap = if current.is_empty() { "" } else if current.ends_with('\n') { "\n" } else { "\n\n" };
            let lines: String = missing.iter().map(|key| format!("{key}={}\n", if key.ends_with("_ALIAS") { "upload" } else { "" })).collect();
            let secret = "# Write the values in `.env` or the CI's secrets, never in a file git tracks (`.env.example`, `.env.production`).\n";
            // appended, not rewritten: the file holds the application's own secrets
            fs::OpenOptions::new().append(true).open(&path)?.write_all(format!("{gap}{about}{secret}{lines}").as_bytes())?;
        }
        added.push(format!("{name}: {}", missing.join(", ")));
    }
    Ok(added)
}

/// Whether a line of a dotenv file sets `key`, commented out or not.
fn mentions(text: &str, key: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start_matches([' ', '\t', '#']);
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        line.strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='))
    })
}

/// An address only the machine that builds can reach.
pub fn is_local(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    host == "localhost" || host.ends_with(".localhost") || host.starts_with("127.") || matches!(host, "0.0.0.0" | "::1" | "10.0.2.2")
}

/// What to tell someone whose release would call their own computer.
pub fn missing_server(app: &str, url: &str) -> String {
    format!(
        "A release of `{app}` would call {url}, which only exists on this computer. Put the address of your server in `{PRODUCTION}`:\n\n    {API_URL}=https://api.example.com\n\n(or set {API_URL} in the shell or CI). To try the app against this computer, leave out --release."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("saola-dist-env-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn production_file_wins_over_dotenv_and_the_shell_over_both() {
        let root = root("order");
        fs::write(root.join(".env"), "APP_KEY=secret\nSAOLA_DIST_API_URL=http://127.0.0.1:8000\n").unwrap();
        fs::write(root.join(".env.production"), "SAOLA_DIST_API_URL=https://api.example.com\n").unwrap();
        let get = |mode: &str, shell: &str| {
            let env = load_from(&root, mode, [(API_URL.to_owned(), shell.to_owned())].into_iter()).unwrap();
            assert!(!env.contains_key("APP_KEY"));
            env[API_URL].clone()
        };
        // the framework exported `.env`
        assert_eq!(get("production", "http://127.0.0.1:8000"), "https://api.example.com");
        assert_eq!(get("app", "http://127.0.0.1:8000"), "http://127.0.0.1:8000");
        assert_eq!(get("production", "https://staging.example.com"), "https://staging.example.com");
        assert_eq!(get("production", ""), "https://api.example.com");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fills_every_api_url() {
        let mut cfg = json!({"defaults": {"apiUrl": "${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}"}, "apps": {"main": {"apiUrl": "https://fixed.example.com"}}});
        let env = BTreeMap::from([(API_URL.to_owned(), "https://api.example.com".to_owned())]);
        expand_api_urls(&mut cfg, &env);
        assert_eq!(cfg["defaults"]["apiUrl"], "https://api.example.com");
        assert_eq!(cfg["apps"]["main"]["apiUrl"], "https://fixed.example.com");
    }

    #[test]
    fn scaffold_keeps_what_is_there() {
        let root = root("scaffold");
        assert!(scaffold(&root).unwrap());
        assert!(!scaffold(&root).unwrap());
        // the line is a comment until it is filled in: an empty value would reach `sao-dist` as an address
        assert!(load_from(&root, "production", std::iter::empty()).unwrap().is_empty());
        fs::write(root.join(".env.production"), "A=1").unwrap();
        assert!(scaffold(&root).unwrap());
        assert!(fs::read_to_string(root.join(".env.production")).unwrap().starts_with("A=1\n\n#"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn signing_keys_are_listed_once_and_nothing_else_changes() {
        let root = root("signing");
        // no `.env`: none is made up
        assert!(scaffold_signing(&root, "compose", "platforms/android", false).unwrap().is_empty());
        assert!(!root.join(".env").exists());

        fs::write(root.join(".env"), "APP_KEY=secret\nSAOLA_ANDROID_KEYSTORE=mine.jks\n# SAOLA_ANDROID_KEY_ALIAS=\nMY_SAOLA_ANDROID_KEY_PASSWORD=x").unwrap();
        let read = || fs::read_to_string(root.join(".env")).unwrap();
        let before = read();
        let expected = [".env: SAOLA_ANDROID_STORE_PASSWORD, SAOLA_ANDROID_KEY_PASSWORD"];
        assert_eq!(scaffold_signing(&root, "compose", "platforms/android", true).unwrap(), expected);
        assert_eq!(read(), before, "a dry run writes nothing");
        assert_eq!(scaffold_signing(&root, "compose", "platforms/android", false).unwrap(), expected);
        assert!(read().starts_with(&format!("{before}\n\n#")), "{}", read());
        let after = read();
        assert!(scaffold_signing(&root, "compose", "platforms/android", false).unwrap().is_empty());
        assert!(scaffold_signing(&root, "tauri", "platforms/tauri", false).unwrap().is_empty());
        assert_eq!(read(), after);

        fs::write(root.join(".env.example"), "").unwrap();
        assert_eq!(
            scaffold_signing(&root, "swiftui", "platforms/apple", false).unwrap(),
            [".env: SAOLA_APPLE_TEAM_ID", ".env.example: SAOLA_APPLE_TEAM_ID"]
        );
        let vars: Vec<(String, String)> = dotenvy::from_path_iter(root.join(".env")).unwrap().collect::<Result<_, _>>().unwrap();
        assert!(vars.contains(&("APP_KEY".into(), "secret".into())) && vars.contains(&("SAOLA_APPLE_TEAM_ID".into(), String::new())));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn local_addresses() {
        for url in ["http://127.0.0.1:8000", "http://localhost", "http://app.localhost:8000/x", "http://[::1]:8000", "http://10.0.2.2:8000"] {
            assert!(is_local(url), "{url}");
        }
        for url in ["https://api.example.com", "http://192.168.1.5:8000", "https://localhost.example.com"] {
            assert!(!is_local(url), "{url}");
        }
    }
}
