//! CLI generators and resolver for multi-platform & multi-app `sao.config.json`.
//!
//! Defaults:
//! - Both `desktop` and `mobile` default to engine `"tauri"`.
//! - App context defaults to `"app"` (falling back to `"web"` when `contexts.app` does not exist).
//! - Single-app layout: `platforms/<engine|target>/` and `build/<bucket>/`.
//! - Multi-app layout: `platforms/<app>/<engine|target>/` and `build/<app>/<bucket>/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use laravel::console::{Console, command};
use serde::Serialize;
use serde_json::{Map, Value, json};

pub const PRESETS: &[&str] = &["default", "native", "unified", "split-mobile", "per-platform", "multi-app"];
pub const KNOWN_TARGETS: &[&str] = &["web", "desktop", "macos", "windows", "linux", "mobile", "ios", "android"];
pub const KNOWN_ENGINES: &[&str] = &["ssr", "spa", "tauri", "electron", "swiftui", "compose", "native"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedAuth {
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoints: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedTarget {
    pub app: String,
    pub target: String,
    pub name: String,
    pub id: String,
    pub context: String,
    pub engine: String,
    pub mode: String,
    #[serde(rename = "apiUrl")]
    pub api_url: String,
    #[serde(rename = "platformDir")]
    pub platform_dir: String,
    #[serde(rename = "outDir")]
    pub out_dir: String,
    pub auth: ResolvedAuth,
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn target_group(target: &str) -> Option<&'static str> {
    match target {
        "web" => Some("web"),
        "desktop" | "macos" | "windows" | "linux" => Some("desktop"),
        "mobile" | "ios" | "android" => Some("mobile"),
        _ => None,
    }
}

pub fn expand_env_template(value: &str) -> String {
    expand_template(value, &|name| std::env::var(name).ok())
}

/// [`expand_env_template`] with the variables `lookup` knows.
pub(crate) fn expand_template(value: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let expr = &after[..end];
        if let Some((var, fallback)) = expr.split_once(":-") {
            match lookup(var) {
                Some(v) if !v.is_empty() => out.push_str(&v),
                _ => out.push_str(&expand_template(fallback, lookup)),
            }
        } else if let Some(v) = lookup(expr) {
            out.push_str(&v);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn str_field<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    obj.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn parse_target_spec(spec: Option<&Value>) -> Result<(bool, Map<String, Value>), String> {
    match spec {
        None | Some(Value::Null) | Some(Value::Bool(false)) => Ok((false, Map::new())),
        Some(Value::Bool(true)) => Ok((true, Map::new())),
        Some(Value::String(ctx)) => {
            let mut m = Map::new();
            m.insert("context".into(), Value::String(ctx.clone()));
            Ok((true, m))
        }
        Some(Value::Object(map)) => {
            let enabled = map.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            Ok((enabled, map.clone()))
        }
        Some(other) => Err(format!("Invalid target spec: {other}")),
    }
}

fn default_folders(config: &Value, app_name: &str, multi_app: bool, target: &str, engine: &str) -> (String, String) {
    let platforms_root = config.get("paths").and_then(|p| p.get("platforms")).and_then(Value::as_str).unwrap_or("platforms");
    let build_root = config.get("paths").and_then(|p| p.get("build")).and_then(Value::as_str).unwrap_or("build");
    let prefix_plat = if multi_app { format!("{platforms_root}/{app_name}") } else { platforms_root.to_owned() };
    let prefix_build = if multi_app { format!("{build_root}/{app_name}") } else { build_root.to_owned() };

    match engine {
        // một project Xcode cho iOS và macOS
        "swiftui" => {
            let dir = format!("{prefix_plat}/apple");
            (dir.clone(), format!("{dir}/generated"))
        }
        "compose" => {
            let dir = format!("{prefix_plat}/android");
            (dir.clone(), format!("{dir}/generated"))
        }
        "electron" => (format!("{prefix_plat}/electron"), format!("{prefix_build}/electron")),
        // Như SwiftUI/Compose: outDir là mã sinh ra, binary ở `build/desktop-native/`.
        "native" => {
            let dir = format!("{prefix_plat}/desktop-native");
            (dir.clone(), format!("{dir}/generated"))
        }
        "tauri" => (format!("{prefix_plat}/tauri"), format!("{prefix_build}/tauri")),
        _ if target == "web" => (
            format!("{platforms_root}/web"),
            if multi_app { prefix_build } else { build_root.to_owned() },
        ),
        _ => (format!("{prefix_plat}/{target}"), format!("{prefix_build}/{target}")),
    }
}

fn synthesized_apps(config: &Value) -> Map<String, Value> {
    if let Some(apps) = config.get("apps").and_then(Value::as_object)
        && !apps.is_empty()
    {
        return apps.clone();
    }
    let contexts = config.get("contexts").and_then(Value::as_object);
    let default_ctx = config
        .get("dist")
        .and_then(|d| d.get("defaultContext"))
        .and_then(Value::as_str)
        .or_else(|| contexts.and_then(|c| if c.contains_key("web") { Some("web") } else { c.keys().next().map(String::as_str) }))
        .unwrap_or("web");
    let app_ctx = contexts.filter(|c| c.contains_key("app")).map_or(default_ctx, |_| "app");
    let title = contexts
        .and_then(|c| c.get(default_ctx))
        .and_then(|c| c.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Saola App");
    let api_url = config
        .get("defaults")
        .and_then(|d| d.get("apiUrl"))
        .and_then(Value::as_str)
        .or_else(|| contexts.and_then(|c| c.get(default_ctx)).and_then(|c| c.get("dist")).and_then(|d| d.get("apiUrl")).and_then(Value::as_str));

    let mut main = json!({
        "name": title,
        "id": "org.saolabs.app",
        "context": app_ctx,
        "targets": {
            "web": { "context": default_ctx, "engine": "ssr" },
            "desktop": true,
            "mobile": true
        }
    });
    if let Some(url) = api_url {
        main["apiUrl"] = Value::String(url.to_owned());
    }
    let mut map = Map::new();
    map.insert("main".into(), main);
    map
}

pub fn validate_unique_app_ids(config: &Value) -> Result<(), String> {
    let apps = synthesized_apps(config);
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (app_name, app) in apps {
        if let Some(id) = app.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            if let Some(owner) = seen.get(id)
                && owner != &app_name
            {
                return Err(format!("Duplicate app bundle id `{id}` shared by `{owner}` and `{app_name}`."));
            }
            seen.insert(id.to_owned(), app_name);
        }
    }
    Ok(())
}

fn merge_auth_layers<'a>(layers: impl IntoIterator<Item = Option<&'a Value>>) -> ResolvedAuth {
    let mut mode = String::new();
    let mut guard: Option<String> = None;
    let mut endpoints: Option<Value> = None;
    for layer in layers.into_iter().flatten() {
        let Some(obj) = layer.as_object() else { continue };
        if let Some(m) = str_field(obj, "mode") {
            mode = m.to_owned();
        }
        if let Some(g) = str_field(obj, "guard") {
            guard = Some(g.to_owned());
        }
        if let Some(ep) = obj.get("endpoints").filter(|v| v.is_object()) {
            endpoints = Some(ep.clone());
        }
    }
    ResolvedAuth { mode, guard, endpoints }
}

pub fn resolve_target(config: &Value, app_name: &str, target: &str) -> Result<Option<ResolvedTarget>, String> {
    if !KNOWN_TARGETS.contains(&target) {
        return Err(format!("Unknown target `{target}`. Known targets: {}", KNOWN_TARGETS.join(", ")));
    }
    let apps = synthesized_apps(config);
    let Some(app_val) = apps.get(app_name) else {
        return Err(format!("Unknown app `{app_name}`"));
    };
    let app = app_val.as_object().ok_or_else(|| format!("App `{app_name}` must be an object"))?;
    let targets = app.get("targets").and_then(Value::as_object).ok_or_else(|| format!("App `{app_name}` missing targets"))?;

    let group = target_group(target).unwrap_or("desktop");
    let parent_name = (group != target).then_some(group);
    let (direct_enabled, direct) = parse_target_spec(targets.get(target))?;
    let (parent_enabled, parent) = match parent_name {
        Some(name) => parse_target_spec(targets.get(name))?,
        None => (false, Map::new()),
    };
    let enabled = if targets.contains_key(target) { direct_enabled } else { parent_enabled };
    if !enabled {
        return Ok(None);
    }

    let contexts = config.get("contexts").and_then(Value::as_object).ok_or("Config missing `contexts`")?;
    let multi_app = apps.len() > 1;
    let default_app_ctx = str_field(app, "context")
        .or_else(|| contexts.contains_key("app").then_some("app"))
        .or_else(|| contexts.contains_key("web").then_some("web"))
        .or_else(|| contexts.keys().next().map(String::as_str))
        .ok_or("No contexts declared")?;

    let context = str_field(&direct, "context")
        .or_else(|| str_field(&parent, "context"))
        .unwrap_or_else(|| {
            if target == "web" && contexts.contains_key("web") {
                "web"
            } else {
                default_app_ctx
            }
        });

    let ctx_cfg = contexts
        .get(context)
        .ok_or_else(|| format!("{app_name}:{target} resolves to missing context `{context}`"))?;

    let defaults = config.get("defaults");
    let group_default_engine = if group == "web" {
        "ssr"
    } else {
        defaults
            .and_then(|d| d.get(group))
            .and_then(|g| g.get("engine"))
            .and_then(Value::as_str)
            .unwrap_or("tauri")
    };
    let explicit_mode = str_field(&direct, "mode").or_else(|| str_field(&parent, "mode"));
    let engine = str_field(&direct, "engine")
        .or_else(|| str_field(&parent, "engine"))
        .or(if target == "web" { explicit_mode } else { None })
        .unwrap_or(group_default_engine);

    if !KNOWN_ENGINES.contains(&engine) {
        return Err(format!("{app_name}:{target} uses unknown engine `{engine}`"));
    }
    if engine == "native" && group != "desktop" {
        return Err(format!("{app_name}:{target}: engine `native` is for desktop targets (use swiftui or compose on mobile)"));
    }

    let (default_plat, default_out) = default_folders(config, app_name, multi_app, target, engine);
    let raw_api = str_field(&direct, "apiUrl")
        .or_else(|| str_field(&parent, "apiUrl"))
        .or_else(|| str_field(app, "apiUrl"))
        .or_else(|| ctx_cfg.get("dist").and_then(|d| d.get("apiUrl")).and_then(Value::as_str))
        .or_else(|| defaults.and_then(|d| d.get("apiUrl")).and_then(Value::as_str))
        .unwrap_or("");
    let api_url = expand_env_template(raw_api).trim_end_matches('/').to_owned();

    let id = str_field(&direct, "id")
        .or_else(|| str_field(&parent, "id"))
        .or_else(|| str_field(app, "id"))
        .ok_or_else(|| format!("App `{app_name}` missing bundle id"))?
        .to_owned();

    let is_ssr = target == "web" && engine == "ssr";
    let auth = if is_ssr {
        let mut a = merge_auth_layers([
            ctx_cfg.get("auth"),
            app.get("auth"),
            parent.get("auth"),
            direct.get("auth"),
        ]);
        a.endpoints = None;
        if a.mode.is_empty() {
            a.mode = "cookie".into();
        }
        a
    } else {
        let mut a = merge_auth_layers([
            defaults.and_then(|d| d.get("auth")),
            ctx_cfg.get("auth"),
            ctx_cfg.get("dist").and_then(|d| d.get("auth")),
            app.get("auth"),
            parent.get("auth"),
            direct.get("auth"),
        ]);
        if a.mode != "cookie" {
            a.mode = "bearer".into();
        }
        a
    };

    Ok(Some(ResolvedTarget {
        app: app_name.to_owned(),
        target: target.to_owned(),
        name: str_field(app, "name").unwrap_or(app_name).to_owned(),
        id,
        context: context.to_owned(),
        engine: engine.to_owned(),
        mode: explicit_mode.unwrap_or(if engine == "ssr" { "ssr" } else { "spa" }).to_owned(),
        api_url,
        platform_dir: str_field(&direct, "platformDir").or_else(|| str_field(&parent, "platformDir")).unwrap_or(&default_plat).to_owned(),
        out_dir: str_field(&direct, "outDir").or_else(|| str_field(&parent, "outDir")).unwrap_or(&default_out).to_owned(),
        auth,
    }))
}

pub fn resolve_all_apps(config: &Value) -> Result<Vec<ResolvedTarget>, String> {
    validate_unique_app_ids(config)?;
    let apps = synthesized_apps(config);
    let mut out = Vec::new();
    for (app_name, app) in apps {
        if let Some(targets) = app.get("targets").and_then(Value::as_object) {
            for target_name in targets.keys() {
                if let Some(resolved) = resolve_target(config, &app_name, target_name)? {
                    out.push(resolved);
                }
            }
        }
    }
    Ok(out)
}

pub fn resolve_app_spec(config: &Value, spec: &str) -> Result<ResolvedTarget, String> {
    validate_unique_app_ids(config)?;
    let apps = synthesized_apps(config);
    let (app_part, target_part) = spec.split_once(':').unwrap_or((spec, ""));
    let app_name = if app_part.is_empty() {
        if apps.contains_key("main") { "main" } else { apps.keys().next().map(String::as_str).ok_or("No apps")? }
    } else {
        app_part
    };
    let app = apps.get(app_name).ok_or_else(|| format!("Unknown app `{app_name}`"))?;
    let targets = app.get("targets").and_then(Value::as_object).ok_or("App missing targets")?;
    let target_name = if target_part.is_empty() {
        if targets.contains_key("desktop") { "desktop" } else { targets.keys().next().map(String::as_str).ok_or("App has no targets")? }
    } else {
        target_part
    };
    resolve_target(config, app_name, target_name)?.ok_or_else(|| format!("Target `{app_name}:{target_name}` is disabled"))
}

fn ensure_paths_and_defaults(root: &mut Map<String, Value>, api_url: Option<&str>) {
    let default_paths = json!({
        "resources": "resources/saola",
        "saoView": "resources/saola",
        "bladeView": "platforms/web/generated/blade",
        "compiled": "platforms/web/generated/js",
        "public": "platforms/web/generated/public",
        "platforms": "platforms",
        "build": "build",
        "runtime": "storage/saola/dist-runtime.json"
    });
    let paths_entry = root.entry("paths").or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(paths_map) = paths_entry
        && let Some(defaults_obj) = default_paths.as_object()
    {
        for (k, v) in defaults_obj {
            paths_map.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }

    // sao-dist reads the runtime export and output folder from `dist`, not from `paths`.
    let dist_entry = root.entry("dist").or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(dist) = dist_entry {
        dist.entry("outDir").or_insert_with(|| "build".into());
        dist.entry("runtime").or_insert_with(|| "storage/saola/dist-runtime.json".into());
    }

    let default_api = api_url.unwrap_or("${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}");
    let defaults_entry = root.entry("defaults").or_insert_with(|| {
        json!({
            "apiUrl": default_api,
            "desktop": { "engine": "tauri" },
            "mobile": { "engine": "tauri" },
            "auth": {
                "mode": "bearer",
                "endpoints": {
                    "session": "/api/auth/session",
                    "login": "/api/auth/token",
                    "logout": "/api/auth/logout",
                    "refresh": "/api/auth/refresh"
                }
            }
        })
    });
    if let Some(url) = api_url
        && let Value::Object(def_obj) = defaults_entry
    {
        def_obj.insert("apiUrl".into(), Value::String(url.to_owned()));
    }
    if !root.contains_key("contexts") {
        root.insert("contexts".into(), Value::Object(Map::new()));
    }
}

pub const CONTEXT_MODES: &[&str] = &["standalone", "theme", "admin-theme", "package"];

fn resolve_context_mode(mode: Option<&str>, theme: Option<&str>) -> Result<&'static str, String> {
    if let Some(m) = mode {
        return match m {
            "standalone" => Ok("standalone"),
            "theme" => Ok("theme"),
            "admin-theme" | "package" => Ok("package"),
            _ => Err(format!("Unknown context mode `{m}`. Known modes: {}", CONTEXT_MODES.join(", "))),
        };
    }
    if theme.is_some() {
        return Ok("theme");
    }
    Ok("standalone")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContextSourcePaths {
    #[serde(rename = "viewsDir")]
    pub views_dir: String,
    #[serde(rename = "cssDir")]
    pub css_dir: String,
}

fn join_rel(base: &str, rel: &str) -> String {
    let b = base.trim_matches('/');
    let r = rel.trim_start_matches('/');
    if b.is_empty() || b == "." {
        r.to_owned()
    } else if r.is_empty() {
        b.to_owned()
    } else {
        format!("{b}/{r}")
    }
}

/// Resolve canonical source `views_dir` and sibling `assets/css` directory for a context.
pub fn resolve_context_paths(config: &Value, context: &str) -> Result<ContextSourcePaths, String> {
    let ctx = config
        .get("contexts")
        .and_then(Value::as_object)
        .and_then(|c| c.get(context))
        .ok_or_else(|| format!("Context `{context}` not found in sao.config.json"))?;
    let sao_view = config
        .get("paths")
        .and_then(|p| p.get("saoView"))
        .and_then(Value::as_str)
        .unwrap_or("resources/saola");
    let views_rel = ctx
        .get("views")
        .and_then(Value::as_object)
        .and_then(|v| {
            v.get(context)
                .and_then(Value::as_str)
                .or_else(|| v.values().find_map(Value::as_str))
        })
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let mode = ctx.get("mode").and_then(Value::as_str).unwrap_or("standalone");
            if matches!(mode, "theme" | "package") {
                let theme = ctx.get("theme").and_then(Value::as_str).unwrap_or("default");
                format!("{context}/themes/{theme}/views")
            } else {
                format!("{context}/views")
            }
        });
    let views_dir = join_rel(sao_view, &views_rel);
    let css_dir = Path::new(&views_dir)
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join("assets")
        .join("css")
        .to_string_lossy()
        .replace('\\', "/");
    Ok(ContextSourcePaths { views_dir, css_dir })
}

/// Lists every context served as server-rendered pages in `serverViews`: the `.sao` folder `saola compile` reads, and where it
/// writes the client modules and the templates `SaolaPage` renders. Entries that exist are left alone. True when it added one.
pub(crate) fn ensure_server_views(config: &mut Value) -> Result<bool, String> {
    let mut contexts = Map::new();
    for target in resolve_all_apps(config)?.iter().filter(|t| t.engine == "ssr") {
        contexts.insert(target.context.clone(), json!([resolve_context_paths(config, &target.context)?.views_dir]));
    }
    if contexts.is_empty() {
        return Ok(false);
    }
    let root = config.as_object_mut().ok_or("Config must be a JSON object")?;
    let views = root.entry("serverViews").or_insert_with(|| {
        json!({
            "scripts": "resources/js/saola",
            "templates": "resources/views",
            "csrOnly": "resources/saola/csr-only.txt",
            "contexts": {}
        })
    });
    let listed = views.get_mut("contexts").and_then(Value::as_object_mut).ok_or("serverViews.contexts must be an object")?;
    let before = listed.len();
    for (name, layers) in contexts {
        listed.entry(name).or_insert(layers);
    }
    Ok(listed.len() > before)
}

/// Resolve `<app>:<target>` or a bare `<target>` shorthand (`ios`, `android`, `desktop`, `web`, ...).
pub fn resolve_target_shorthand(config: &Value, spec: &str) -> Result<ResolvedTarget, String> {
    if !spec.contains(':') && KNOWN_TARGETS.contains(&spec) {
        let apps = synthesized_apps(config);
        let default_app = if apps.contains_key("main") {
            "main".to_owned()
        } else if apps.len() == 1 {
            apps.keys().next().cloned().unwrap_or_else(|| "main".into())
        } else {
            return resolve_app_spec(config, spec);
        };
        return resolve_app_spec(config, &format!("{default_app}:{spec}"));
    }
    resolve_app_spec(config, spec)
}

fn infer_crate_name(root: &Path) -> Option<String> {
    let text = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let mut in_package = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package
            && let Some(rest) = trimmed.strip_prefix("name")
            && let Some(val) = rest.trim_start().strip_prefix('=')
        {
            let cleaned = val.trim().trim_matches('"').trim_matches('\'');
            if !cleaned.is_empty() {
                return Some(cleaned.to_owned());
            }
        }
    }
    None
}

fn humanize_slug(slug: &str) -> String {
    let words: Vec<String> = slug
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(capitalize)
        .collect();
    if words.is_empty() { "Saola App".into() } else { words.join(" ") }
}

/// Load `config_rel`, or auto-initialize a `default` preset config if the file is missing.
pub fn ensure_config_file(root: &Path, config_rel: &str) -> laravel::Result<(Value, bool)> {
    let path = root.join(config_rel);
    if path.exists() {
        let cfg = read_json_file(path.to_str().unwrap_or(config_rel))?;
        return Ok((cfg, false));
    }
    let slug = infer_crate_name(root).unwrap_or_else(|| "saola_app".into());
    let title = humanize_slug(&slug);
    let clean_slug: String = slug
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    let bundle_id = if clean_slug.is_empty() {
        "com.example.app".to_owned()
    } else {
        format!("com.example.{clean_slug}")
    };
    let mut initial = json!({});
    if let Ok(cfg) = init_config(json!({}), "default", Some(&title), Some(&bundle_id), None, false) {
        initial = cfg;
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    write_json_file(path.to_str().unwrap_or(config_rel), &initial)?;
    Ok((initial, true))
}

#[allow(clippy::too_many_arguments)]
fn build_context_value(
    name: &str,
    extends: Option<&str>,
    views: Option<&str>,
    mode: Option<&str>,
    theme: Option<&str>,
    router_mode: Option<&str>,
    guard: Option<&str>,
    fallback_layout: Option<&str>,
) -> Result<Value, String> {
    let resolved_mode = resolve_context_mode(mode, theme)?;
    let is_themed = matches!(resolved_mode, "theme" | "package");
    let selected_theme = is_themed.then(|| theme.unwrap_or("default"));
    let mut map = Map::new();
    map.insert("name".into(), Value::String(capitalize(name)));
    map.insert("mode".into(), Value::String(resolved_mode.to_owned()));
    if let Some(t) = selected_theme {
        map.insert("theme".into(), Value::String(t.to_owned()));
    }
    map.insert("namespace".into(), Value::String(name.to_owned()));
    if let Some(parent) = extends {
        map.insert("extends".into(), Value::String(parent.to_owned()));
    }
    if let Some(layout) = fallback_layout {
        map.insert("fallbackLayout".into(), Value::String(layout.to_owned()));
    }
    map.insert("app".into(), Value::Array(Vec::new()));
    let views_path = views.map_or_else(
        || match selected_theme {
            Some(t) => format!("{name}/themes/{t}/views"),
            None => format!("{name}/views"),
        },
        str::to_owned,
    );
    map.insert("views".into(), json!({ name: views_path }));
    map.insert("blade".into(), json!({ name: name }));
    map.insert("compiled".into(), json!({
        "views": format!("{name}/views"),
        "app": format!("{name}/app"),
        "registry": format!("{name}/registry.js"),
    }));
    let rmode = router_mode.unwrap_or(if name == "web" { "history" } else { "hash" });
    map.insert("router".into(), json!({ "mode": rmode }));
    if let Some(g) = guard {
        map.insert("auth".into(), json!({ "guard": g }));
    }
    Ok(Value::Object(map))
}

pub(crate) fn scaffold_context_dirs(root: &Path, config: &Value, name: &str) -> std::io::Result<()> {
    let sao_view = config.get("paths").and_then(|p| p.get("saoView")).and_then(Value::as_str).unwrap_or("resources/saola");
    let Some(ctx) = config.get("contexts").and_then(|c| c.get(name)) else { return Ok(()); };
    let base = root.join(sao_view).join(name);
    fs::create_dir_all(base.join("app"))?;
    fs::create_dir_all(base.join("assets"))?;
    let mode = ctx.get("mode").and_then(Value::as_str).unwrap_or("standalone");
    if matches!(mode, "theme" | "package") {
        let t = ctx.get("theme").and_then(Value::as_str).unwrap_or("default");
        let t_dir = base.join("themes").join(t);
        for sub in ["app", "assets/css", "views/components", "views/layouts", "views/modules", "lang"] {
            fs::create_dir_all(t_dir.join(sub))?;
        }
        if mode == "package" {
            let manifest = t_dir.join("theme.manifest.json");
            if !manifest.exists() {
                let text = serde_json::to_string_pretty(&json!({
                    "contract": 1,
                    "name": t,
                    "view_context": format!("{name}.{t}"),
                    "views": "views",
                    "css": "assets/css/app.css"
                }))?;
                fs::write(manifest, format!("{text}\n"))?;
            }
        }
    } else {
        for sub in ["assets/css", "views/components", "views/layouts", "views/modules"] {
            fs::create_dir_all(base.join(sub))?;
        }
    }
    Ok(())
}

pub fn init_config(
    existing: Value,
    preset: &str,
    name: Option<&str>,
    id: Option<&str>,
    api_url: Option<&str>,
    force: bool,
) -> Result<Value, String> {
    if !PRESETS.contains(&preset) {
        return Err(format!("Unknown preset `{preset}`. Known presets: {}", PRESETS.join(", ")));
    }
    let mut root = existing.as_object().cloned().unwrap_or_default();
    ensure_paths_and_defaults(&mut root, api_url);

    let title = name
        .map(str::to_owned)
        .or_else(|| root.get("contexts").and_then(|c| c.get("web")).and_then(|w| w.get("name")).and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "Saola App".into());
    let bundle_id = id.unwrap_or("com.example.app");

    let ensure_ctx = |ctxs: &mut Map<String, Value>, n: &str, ext: Option<&str>, router: Option<&str>, guard: Option<&str>, fallback: Option<&str>| {
        if (force || !ctxs.contains_key(n))
            && let Ok(val) = build_context_value(n, ext, None, None, None, router, guard, fallback)
        {
            ctxs.insert(n.to_owned(), val);
        }
    };

    let ctxs = root.get_mut("contexts").and_then(Value::as_object_mut).ok_or("contexts must be an object")?;
    match preset {
        "unified" => {
            ensure_ctx(ctxs, "web", None, None, None, None);
            root.insert("apps".into(), json!({
                "main": { "name": title, "id": bundle_id, "context": "web", "targets": { "web": "web", "desktop": true, "mobile": true } }
            }));
        }
        "native" => {
            ensure_ctx(ctxs, "web", None, None, None, None);
            ensure_ctx(ctxs, "app", None, None, None, None);
            root.insert("apps".into(), json!({
                "main": { "name": title, "id": bundle_id, "context": "app", "targets": {
                    "web": "web",
                    "macos": {"context":"app","engine":"swiftui"},
                    "ios": {"context":"app","engine":"swiftui"},
                    "android": {"context":"app","engine":"compose"},
                    "windows": {"context":"app","engine":"native"},
                    "linux": {"context":"app","engine":"native"}
                }}
            }));
        }
        "default" => {
            ensure_ctx(ctxs, "web", None, None, None, None);
            ensure_ctx(ctxs, "app", None, None, None, None);
            root.insert("apps".into(), json!({
                "main": { "name": title, "id": bundle_id, "context": "app", "targets": { "web": "web", "desktop": true, "mobile": true } }
            }));
        }
        "split-mobile" => {
            ensure_ctx(ctxs, "web", None, None, None, None);
            ensure_ctx(ctxs, "app", None, None, None, None);
            ensure_ctx(ctxs, "mobile", Some("app"), None, None, Some("_native.shell"));
            root.insert("apps".into(), json!({
                "main": { "name": title, "id": bundle_id, "context": "app", "targets": { "web": "web", "desktop": "app", "mobile": "mobile" } }
            }));
        }
        "per-platform" => {
            ensure_ctx(ctxs, "web", None, None, None, None);
            ensure_ctx(ctxs, "desktop", None, Some("hash"), None, None);
            ensure_ctx(ctxs, "ios", None, Some("hash"), None, Some("_native.shell"));
            ensure_ctx(ctxs, "android", None, Some("hash"), None, Some("_native.shell"));
            root.insert("apps".into(), json!({
                "main": { "name": title, "id": bundle_id, "context": "desktop", "targets": { "web": "web", "desktop": "desktop", "ios": "ios", "android": "android" } }
            }));
        }
        "multi-app" => {
            ensure_ctx(ctxs, "web", None, None, None, None);
            ensure_ctx(ctxs, "app", None, None, None, None);
            ensure_ctx(ctxs, "mobile", Some("app"), None, None, Some("_native.shell"));
            ensure_ctx(ctxs, "admin", None, Some("hash"), Some("admin"), None);
            ensure_ctx(ctxs, "admin_mobile", Some("admin"), Some("hash"), Some("admin"), Some("_native.shell"));
            root.insert("apps".into(), json!({
                "user": { "name": title, "id": bundle_id, "context": "app", "targets": { "web": "web", "desktop": "app", "mobile": "mobile" } },
                "admin": {
                    "name": format!("{title} Admin"),
                    "id": format!("{bundle_id}.admin"),
                    "context": "admin",
                    "auth": { "guard": "admin" },
                    "targets": { "web": { "context": "admin", "mode": "spa" }, "desktop": "admin", "mobile": "admin_mobile" }
                }
            }));
        }
        _ => unreachable!(),
    }

    let mut out = Value::Object(root);
    validate_unique_app_ids(&out)?;
    ensure_server_views(&mut out)?;
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn add_context_config(
    existing: Value,
    name: &str,
    extends: Option<&str>,
    views: Option<&str>,
    mode: Option<&str>,
    theme: Option<&str>,
    router_mode: Option<&str>,
    guard: Option<&str>,
    fallback_layout: Option<&str>,
    force: bool,
) -> Result<Value, String> {
    let mut root = existing.as_object().cloned().unwrap_or_default();
    ensure_paths_and_defaults(&mut root, None);
    let ctxs = root.get_mut("contexts").and_then(Value::as_object_mut).ok_or("contexts must be an object")?;
    if let Some(parent) = extends
        && !ctxs.contains_key(parent)
    {
        return Err(format!("Parent context `{parent}` does not exist"));
    }
    if ctxs.contains_key(name) && !force {
        return Err(format!("Context `{name}` already exists (pass --force to overwrite)"));
    }
    ctxs.insert(name.to_owned(), build_context_value(name, extends, views, mode, theme, router_mode, guard, fallback_layout)?);
    Ok(Value::Object(root))
}

#[allow(clippy::too_many_arguments)]
pub fn add_app_config(
    existing: Value,
    name: &str,
    title: Option<&str>,
    id: Option<&str>,
    context: Option<&str>,
    api_url: Option<&str>,
    web: Option<&str>,
    desktop: Option<&str>,
    mobile: Option<&str>,
    ios: Option<&str>,
    android: Option<&str>,
    desktop_engine: Option<&str>,
    mobile_engine: Option<&str>,
    guard: Option<&str>,
    force: bool,
) -> Result<Value, String> {
    let mut root = existing.as_object().cloned().unwrap_or_default();
    ensure_paths_and_defaults(&mut root, api_url);
    let default_ctx = context
        .map(str::to_owned)
        .or_else(|| root.get("contexts").and_then(Value::as_object).and_then(|c| c.contains_key("app").then(|| "app".to_owned())))
        .unwrap_or_else(|| "web".to_owned());

    let has_web = root.get("contexts").and_then(Value::as_object).is_some_and(|c| c.contains_key("web"));
    let apps = root.entry("apps").or_insert_with(|| Value::Object(Map::new()));
    let apps_map = apps.as_object_mut().ok_or("apps must be an object")?;
    if apps_map.contains_key(name) && !force {
        return Err(format!("App `{name}` already exists (pass --force to overwrite)"));
    }

    let slug: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let app_id = id.map(str::to_owned).unwrap_or_else(|| if name == "main" { "com.example.app".into() } else { format!("com.example.{slug}") });

    let mut targets = Map::new();
    match web {
        Some("false") => {}
        Some("true") => {
            targets.insert("web".into(), Value::String(if has_web { "web".into() } else { default_ctx.clone() }));
        }
        Some(ctx) => {
            targets.insert("web".into(), Value::String(ctx.to_owned()));
        }
        None if has_web => {
            targets.insert("web".into(), Value::String("web".into()));
        }
        None => {}
    }

    let insert_group = |targets: &mut Map<String, Value>, key: &str, raw: Option<&str>, engine: Option<&str>| {
        if raw == Some("false") {
            return;
        }
        let ctx_opt = raw.filter(|v| *v != "true");
        match (ctx_opt, engine) {
            (Some(c), Some(e)) => { targets.insert(key.into(), json!({ "context": c, "engine": e })); }
            (Some(c), None) => { targets.insert(key.into(), Value::String(c.to_owned())); }
            (None, Some(e)) => { targets.insert(key.into(), json!({ "engine": e })); }
            (None, None) => { targets.insert(key.into(), Value::Bool(true)); }
        }
    };

    insert_group(&mut targets, "desktop", desktop, desktop_engine);
    if ios.is_some() || android.is_some() {
        if let Some(c) = ios.filter(|v| *v != "false") {
            targets.insert("ios".into(), if c == "true" { Value::Bool(true) } else { Value::String(c.to_owned()) });
        }
        if let Some(c) = android.filter(|v| *v != "false") {
            targets.insert("android".into(), if c == "true" { Value::Bool(true) } else { Value::String(c.to_owned()) });
        }
    } else {
        insert_group(&mut targets, "mobile", mobile, mobile_engine);
    }

    let mut app_obj = Map::new();
    let default_title = if name == "main" { "Saola App".into() } else { format!("Saola {}", capitalize(name)) };
    app_obj.insert("name".into(), Value::String(title.map_or(default_title, str::to_owned)));
    app_obj.insert("id".into(), Value::String(app_id));
    app_obj.insert("context".into(), Value::String(default_ctx));
    if let Some(url) = api_url {
        app_obj.insert("apiUrl".into(), Value::String(url.to_owned()));
    }
    if let Some(g) = guard {
        app_obj.insert("auth".into(), json!({ "guard": g }));
    }
    app_obj.insert("targets".into(), Value::Object(targets));
    apps_map.insert(name.to_owned(), Value::Object(app_obj));

    let mut out = Value::Object(root);
    validate_unique_app_ids(&out)?;
    // a project that does not use `serverViews` keeps what `saola compile` does for it
    if out.get("serverViews").is_some() {
        ensure_server_views(&mut out)?;
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn set_app_target_config(
    existing: Value,
    app_name: &str,
    target: &str,
    context: Option<&str>,
    engine: Option<&str>,
    mode: Option<&str>,
    id: Option<&str>,
    api_url: Option<&str>,
    out_dir: Option<&str>,
    platform_dir: Option<&str>,
    disable: bool,
) -> Result<Value, String> {
    if !KNOWN_TARGETS.contains(&target) {
        return Err(format!("Unknown target `{target}`"));
    }
    if let Some(eng) = engine
        && !KNOWN_ENGINES.contains(&eng)
    {
        return Err(format!("Unknown engine `{eng}`"));
    }
    let mut root = existing.as_object().cloned().ok_or("Config must be a JSON object")?;
    if let Some(ctx) = context {
        let has_ctx = root.get("contexts").and_then(Value::as_object).is_some_and(|c| c.contains_key(ctx));
        if !has_ctx {
            return Err(format!("Context `{ctx}` does not exist"));
        }
    }
    let targets = root
        .get_mut("apps")
        .and_then(Value::as_object_mut)
        .and_then(|a| a.get_mut(app_name))
        .and_then(Value::as_object_mut)
        .and_then(|app| app.get_mut("targets"))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("App `{app_name}` or its `targets` does not exist"))?;

    if disable {
        targets.insert(target.to_owned(), Value::Bool(false));
        return Ok(Value::Object(root));
    }

    let mut cur = match targets.get(target) {
        Some(Value::Object(m)) => m.clone(),
        Some(Value::String(s)) => {
            let mut m = Map::new();
            m.insert("context".into(), Value::String(s.clone()));
            m
        }
        _ => Map::new(),
    };
    if let Some(v) = context { cur.insert("context".into(), Value::String(v.to_owned())); }
    if let Some(v) = engine { cur.insert("engine".into(), Value::String(v.to_owned())); }
    if let Some(v) = mode { cur.insert("mode".into(), Value::String(v.to_owned())); }
    if let Some(v) = id { cur.insert("id".into(), Value::String(v.to_owned())); }
    if let Some(v) = api_url { cur.insert("apiUrl".into(), Value::String(v.to_owned())); }
    if let Some(v) = out_dir { cur.insert("outDir".into(), Value::String(v.to_owned())); }
    if let Some(v) = platform_dir { cur.insert("platformDir".into(), Value::String(v.to_owned())); }

    let val = if cur.is_empty() {
        Value::Bool(true)
    } else if cur.len() == 1 && cur.contains_key("context") {
        cur.remove("context").unwrap()
    } else {
        Value::Object(cur)
    };
    targets.insert(target.to_owned(), val);
    Ok(Value::Object(root))
}

fn format_table(entries: &[ResolvedTarget]) -> String {
    if entries.is_empty() {
        return "No enabled targets configured.".into();
    }
    let headers = ["TARGET", "CONTEXT", "ENGINE", "ID", "PLATFORM_DIR", "OUT_DIR", "AUTH", "SERVER"];
    let rows: Vec<[String; 8]> = entries
        .iter()
        .map(|e| {
            let auth = match &e.auth.guard {
                Some(g) => format!("{} ({g})", e.auth.mode),
                None => e.auth.mode.clone(),
            };
            [
                format!("{}:{}", e.app, e.target),
                e.context.clone(),
                e.engine.clone(),
                e.id.clone(),
                e.platform_dir.clone(),
                e.out_dir.clone(),
                auth,
                // a page rendered by the server is on the server
                if e.engine == "ssr" || e.api_url.is_empty() { "-".to_owned() } else { e.api_url.clone() },
            ]
        })
        .collect();
    let mut widths = [0usize; 8];
    for (i, h) in headers.iter().enumerate() {
        widths[i] = h.len().max(rows.iter().map(|r| r[i].len()).max().unwrap_or(0));
    }
    let fmt_row = |cols: &[&str]| -> String {
        cols.iter().enumerate().map(|(i, c)| format!("{c:<width$}", width = widths[i])).collect::<Vec<_>>().join("  ")
    };
    let mut lines = vec![fmt_row(&headers)];
    for row in &rows {
        let refs: Vec<&str> = row.iter().map(String::as_str).collect();
        lines.push(fmt_row(&refs));
    }
    lines.join("\n")
}

pub(crate) fn read_json_file(path: &str) -> laravel::Result<Value> {
    let p = Path::new(path);
    if !p.exists() {
        return Ok(json!({}));
    }
    let text = fs::read_to_string(p)?;
    serde_json::from_str(&text).map_err(|e| laravel::Error::msg(format!("Invalid JSON in `{path}`: {e}")))
}

pub(crate) fn write_json_file(path: &str, value: &Value) -> laravel::Result<()> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    fs::write(path, text)?;
    Ok(())
}

/// Scaffold or reset `apps` and `defaults` in `sao.config.json` from a preset topology.
#[command("saola:config:init")]
async fn config_init(
    /// Preset: default, native, unified, split-mobile, per-platform, multi-app.
    #[arg(long, default_value = "default")]
    preset: String,
    /// Display name for the app.
    #[arg(long)]
    name: Option<String>,
    /// Reverse-domain bundle identifier (permanent after release).
    #[arg(long)]
    id: Option<String>,
    /// API origin (supports ${ENV_VAR:-fallback}).
    #[arg(long)]
    api_url: Option<String>,
    /// Overwrite existing contexts with the same names.
    #[arg(long)]
    force: bool,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let existing = read_json_file(&config)?;
    let updated = init_config(existing, &preset, name.as_deref(), id.as_deref(), api_url.as_deref(), force)
        .map_err(laravel::Error::msg)?;
    write_json_file(&config, &updated)?;
    crate::dist_env::scaffold(Path::new("."))?;
    let resolved = resolve_all_apps(&updated).map_err(laravel::Error::msg)?;
    console.success(format!("Updated `{config}` (preset: {preset}). Edit `name` and `id` as needed:"));
    console.line(format_table(&resolved));
    console.line("Before a release, put the address of your server in `.env.production`: SAOLA_DIST_API_URL=https://api.example.com");
    Ok(())
}

/// Add or update a context entry in `sao.config.json` (and optionally create its views folder).
#[command("saola:context:add")]
#[allow(clippy::too_many_arguments)]
async fn context_add(
    /// Context slug (e.g. mobile, admin, admin_mobile).
    name: String,
    /// Optional parent context to inherit routes/theme conventions from.
    #[arg(long)]
    extends: Option<String>,
    /// Views directory relative to paths.saoView.
    #[arg(long)]
    views: Option<String>,
    /// Layout mode: standalone (direct views), theme (system theme), or admin-theme (runtime-managed theme).
    #[arg(long)]
    mode: Option<String>,
    /// Theme name (implies `theme` mode when set).
    #[arg(long)]
    theme: Option<String>,
    /// Router mode: history or hash.
    #[arg(long)]
    router: Option<String>,
    /// Auth guard name (e.g. admin).
    #[arg(long)]
    guard: Option<String>,
    /// Fallback native shell layout (e.g. _native.shell).
    #[arg(long)]
    fallback_layout: Option<String>,
    /// Create canonical directories under resources/saola/.
    #[arg(long)]
    mkdir: bool,
    /// Overwrite context if it already exists.
    #[arg(long)]
    force: bool,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let existing = read_json_file(&config)?;
    let updated = add_context_config(
        existing,
        &name,
        extends.as_deref(),
        views.as_deref(),
        mode.as_deref(),
        theme.as_deref(),
        router.as_deref(),
        guard.as_deref(),
        fallback_layout.as_deref(),
        force,
    )
    .map_err(laravel::Error::msg)?;
    write_json_file(&config, &updated)?;
    if mkdir {
        scaffold_context_dirs(Path::new("."), &updated, &name)?;
    }
    console.success(format!("Added context `{name}` to `{config}`."));
    Ok(())
}

/// Add a deliverable app (e.g. user, admin) to `sao.config.json`.
#[command("saola:app:add")]
#[allow(clippy::too_many_arguments)]
async fn app_add(
    /// App key (e.g. main, user, admin).
    name: String,
    /// Human-readable app display name.
    #[arg(long)]
    title: Option<String>,
    /// Unique reverse-domain bundle id.
    #[arg(long)]
    id: Option<String>,
    /// Default UI context for this app (defaults to `app` if declared, else `web`).
    #[arg(long)]
    context: Option<String>,
    /// API base URL or ${ENV_VAR:-fallback}.
    #[arg(long)]
    api_url: Option<String>,
    /// Web target context name or false.
    #[arg(long)]
    web: Option<String>,
    /// Desktop target context name or true/false.
    #[arg(long)]
    desktop: Option<String>,
    /// Mobile target context name or true/false.
    #[arg(long)]
    mobile: Option<String>,
    /// iOS target context override.
    #[arg(long)]
    ios: Option<String>,
    /// Android target context override.
    #[arg(long)]
    android: Option<String>,
    /// Desktop engine override (tauri, electron or native).
    #[arg(long)]
    desktop_engine: Option<String>,
    /// Mobile engine override (tauri, swiftui, compose).
    #[arg(long)]
    mobile_engine: Option<String>,
    /// Auth guard for this app (e.g. admin).
    #[arg(long)]
    guard: Option<String>,
    /// Overwrite app if it already exists.
    #[arg(long)]
    force: bool,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let existing = read_json_file(&config)?;
    let updated = add_app_config(
        existing,
        &name,
        title.as_deref(),
        id.as_deref(),
        context.as_deref(),
        api_url.as_deref(),
        web.as_deref(),
        desktop.as_deref(),
        mobile.as_deref(),
        ios.as_deref(),
        android.as_deref(),
        desktop_engine.as_deref(),
        mobile_engine.as_deref(),
        guard.as_deref(),
        force,
    )
    .map_err(laravel::Error::msg)?;
    write_json_file(&config, &updated)?;
    let resolved = resolve_all_apps(&updated).map_err(laravel::Error::msg)?;
    console.success(format!("Added app `{name}` to `{config}`:"));
    console.line(format_table(&resolved));
    Ok(())
}

/// Set or override a specific platform target (context, engine, outDir, ...) for an app.
#[command("saola:app:target")]
#[allow(clippy::too_many_arguments)]
async fn app_target(
    /// App key (e.g. main, user, admin).
    app: String,
    /// Target name: web, desktop, macos, windows, linux, mobile, ios, android.
    target: String,
    /// Context slug to use for this target.
    #[arg(long)]
    context: Option<String>,
    /// Engine: ssr, spa, tauri, electron, swiftui, compose, native.
    #[arg(long)]
    engine: Option<String>,
    /// Web mode: ssr or spa.
    #[arg(long)]
    mode: Option<String>,
    /// Override bundle id for this target.
    #[arg(long)]
    id: Option<String>,
    /// Override API URL for this target.
    #[arg(long)]
    api_url: Option<String>,
    /// Override output directory.
    #[arg(long)]
    out_dir: Option<String>,
    /// Override platform project directory.
    #[arg(long)]
    platform_dir: Option<String>,
    /// Disable this target.
    #[arg(long)]
    disable: bool,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let existing = read_json_file(&config)?;
    let updated = set_app_target_config(
        existing,
        &app,
        &target,
        context.as_deref(),
        engine.as_deref(),
        mode.as_deref(),
        id.as_deref(),
        api_url.as_deref(),
        out_dir.as_deref(),
        platform_dir.as_deref(),
        disable,
    )
    .map_err(laravel::Error::msg)?;
    write_json_file(&config, &updated)?;
    let resolved = resolve_all_apps(&updated).map_err(laravel::Error::msg)?;
    console.success(format!("Updated `{app}:{target}` in `{config}`:"));
    console.line(format_table(&resolved));
    Ok(())
}

/// Show the resolved context, engine, bundle id, folders, and auth mode for every configured app target.
#[command("saola:config:show")]
async fn config_show(
    /// Optional filter in the form `<app>` or `<app>:<target>`.
    spec: Option<String>,
    /// Print JSON instead of a table.
    #[arg(long)]
    json: bool,
    /// Show the addresses a `saola:build --release` uses (`.env.production`).
    #[arg(long)]
    release: bool,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let mut cfg = read_json_file(&config)?;
    let env = crate::dist_env::load(Path::new("."), if release { "production" } else { "app" }).map_err(laravel::Error::msg)?;
    crate::dist_env::expand_api_urls(&mut cfg, &env);
    let list = match spec.as_deref() {
        Some(s) => vec![resolve_app_spec(&cfg, s).map_err(laravel::Error::msg)?],
        None => resolve_all_apps(&cfg).map_err(laravel::Error::msg)?,
    };
    if json {
        let out = if spec.is_some() {
            serde_json::to_string_pretty(&list[0])?
        } else {
            serde_json::to_string_pretty(&list)?
        };
        console.line(out);
    } else {
        let seen: BTreeSet<&str> = list.iter().map(|e| e.app.as_str()).collect();
        let _ = seen;
        console.line(format_table(&list));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_and_mobile_default_to_tauri_and_app_context_is_app() {
        let cfg = init_config(json!({}), "default", Some("Acme"), Some("com.acme.app"), Some("https://api.acme.com"), false).unwrap();
        assert_eq!(cfg["dist"]["runtime"], "storage/saola/dist-runtime.json");
        let desktop = resolve_target(&cfg, "main", "desktop").unwrap().unwrap();
        let mobile = resolve_target(&cfg, "main", "mobile").unwrap().unwrap();
        let ios = resolve_target(&cfg, "main", "ios").unwrap().unwrap();
        let web = resolve_target(&cfg, "main", "web").unwrap().unwrap();

        assert_eq!(web.context, "web");
        assert_eq!(web.engine, "ssr");
        assert_eq!(web.auth.mode, "cookie");

        assert_eq!(desktop.context, "app");
        assert_eq!(desktop.engine, "tauri");
        assert_eq!(desktop.platform_dir, "platforms/tauri");
        let macos = |dir: Value| {
            let mut c = cfg.clone();
            c["apps"]["main"]["targets"]["macos"] = dir;
            resolve_target(&c, "main", "macos").unwrap().unwrap().platform_dir
        };
        assert_eq!(macos(json!({ "engine": "swiftui" })), "platforms/apple");
        assert_eq!(macos(json!({ "engine": "swiftui", "platformDir": "platforms/ios" })), "platforms/ios");
        assert_eq!(desktop.out_dir, "build/tauri");
        assert_eq!(desktop.auth.mode, "bearer");

        assert_eq!(mobile.context, "app");
        assert_eq!(mobile.engine, "tauri");
        assert_eq!(ios.context, "app");
        assert_eq!(ios.engine, "tauri");
    }

    #[test]
    fn server_views_follow_the_server_rendered_contexts() {
        for preset in PRESETS {
            let cfg = init_config(json!({}), preset, None, None, None, false).unwrap();
            // apps in a shell and static sites (`admin` of multi-app) are compiled by their own build
            assert_eq!(
                cfg["serverViews"],
                json!({
                    "scripts": "resources/js/saola",
                    "templates": "resources/views",
                    "csrOnly": "resources/saola/csr-only.txt",
                    "contexts": { "web": ["resources/saola/web/views"] }
                }),
                "{preset}"
            );
        }

        let mut cfg = json!({ "contexts": {}, "serverViews": { "scripts": "js", "templates": "t", "contexts": { "web": ["mine"] } } });
        cfg = add_context_config(cfg, "web", None, None, None, None, None, None, None, false).unwrap();
        cfg = add_context_config(cfg, "shop", None, None, Some("theme"), Some("aurora"), None, None, None, false).unwrap();
        cfg = init_config(cfg, "default", None, None, None, false).unwrap();
        let cfg = add_app_config(cfg, "shop", None, None, Some("shop"), None, Some("shop"), Some("false"), Some("false"), None, None, None, None, None, false).unwrap();
        assert_eq!(
            cfg["serverViews"],
            json!({ "scripts": "js", "templates": "t", "contexts": { "web": ["mine"], "shop": ["resources/saola/shop/themes/aurora/views"] } })
        );
        assert!(!ensure_server_views(&mut cfg.clone()).unwrap());
    }

    #[test]
    fn unified_split_and_multi_app_presets_resolve_cleanly() {
        let unified = init_config(json!({}), "unified", None, Some("com.acme.uni"), None, false).unwrap();
        assert_eq!(resolve_target(&unified, "main", "desktop").unwrap().unwrap().context, "web");
        assert_eq!(resolve_target(&unified, "main", "mobile").unwrap().unwrap().context, "web");

        let split = init_config(json!({}), "split-mobile", None, Some("com.acme.split"), None, false).unwrap();
        assert_eq!(resolve_target(&split, "main", "desktop").unwrap().unwrap().context, "app");
        assert_eq!(resolve_target(&split, "main", "ios").unwrap().unwrap().context, "mobile");

        let multi = init_config(json!({}), "multi-app", Some("Acme"), Some("com.acme"), None, false).unwrap();
        let user_desktop = resolve_target(&multi, "user", "desktop").unwrap().unwrap();
        let admin_mobile = resolve_target(&multi, "admin", "mobile").unwrap().unwrap();
        assert_eq!(user_desktop.platform_dir, "platforms/user/tauri");
        assert_eq!(admin_mobile.id, "com.acme.admin");
        assert_eq!(admin_mobile.context, "admin_mobile");
        assert_eq!(admin_mobile.engine, "tauri");
        assert_eq!(admin_mobile.auth.guard.as_deref(), Some("admin"));
    }

    #[test]
    fn rejects_duplicate_bundle_ids_and_preserves_custom_fields() {
        let seed = json!({ "customField": "keep-me" });
        let cfg = init_config(seed, "default", Some("Demo"), Some("com.demo.app"), None, false).unwrap();
        assert_eq!(cfg["customField"], "keep-me");
        assert_eq!(cfg["contexts"]["app"]["mode"], "standalone");
        assert_eq!(cfg["contexts"]["app"]["views"]["app"], "app/views");

        let cfg = add_context_config(cfg, "admin", None, None, None, None, Some("hash"), Some("admin"), None, false).unwrap();
        assert_eq!(cfg["contexts"]["admin"]["mode"], "standalone");

        let cfg = add_context_config(cfg, "store", None, None, Some("theme"), Some("aurora"), None, None, None, false).unwrap();
        assert_eq!(cfg["contexts"]["store"]["mode"], "theme");
        assert_eq!(cfg["contexts"]["store"]["views"]["store"], "store/themes/aurora/views");

        let cfg = add_context_config(cfg, "portal", None, None, Some("admin-theme"), Some("clean"), None, None, None, false).unwrap();
        assert_eq!(cfg["contexts"]["portal"]["mode"], "package");

        let err = add_app_config(cfg, "admin", None, Some("com.demo.app"), Some("admin"), None, Some("admin"), None, None, None, None, None, None, Some("admin"), false).unwrap_err();
        assert!(err.contains("Duplicate app bundle id"), "{err}");
    }
}
