//! Where a packaged app finds its server: `SAOLA_DIST_*` from the environment and the `.env` files, read the way `sao-dist` reads them.
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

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
    fn local_addresses() {
        for url in ["http://127.0.0.1:8000", "http://localhost", "http://app.localhost:8000/x", "http://[::1]:8000", "http://10.0.2.2:8000"] {
            assert!(is_local(url), "{url}");
        }
        for url in ["https://api.example.com", "http://192.168.1.5:8000", "https://localhost.example.com"] {
            assert!(!is_local(url), "{url}");
        }
    }
}
