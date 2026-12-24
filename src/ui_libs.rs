//! Component libraries for `.sao` views (`@use saolaui::actions::Button`).
//!
//! A library is any Cargo dependency whose `Cargo.toml` has `[package.metadata.saola] ui = "<prefix>"`. It is used
//! in place (registry, `path =` or `git =` alike, never copied): `cargo metadata` gives its directory, its manifest
//! (`saola-ui.json`) says where the Swift sources, the Kotlin module and the fonts live. The result is written to
//! `storage/saola/ui-libraries.json`, which `rust-saoc` reads through `SAOLA_UI_LIBS`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// Path of the registry file, relative to the project root.
pub const REGISTRY: &str = "storage/saola/ui-libraries.json";

#[derive(Clone, Debug, PartialEq)]
pub struct UiLib {
    /// Prefix used after `@use` (`saolaui`), after any rename in `sao.config.json`.
    pub name: String,
    pub crate_name: String,
    pub version: String,
    /// The library's directory, the one that holds the manifest.
    pub root: PathBuf,
    pub swift_module: Option<String>,
    pub swift_sources: Option<PathBuf>,
    pub kotlin_module: Option<PathBuf>,
    pub fonts: Vec<PathBuf>,
    /// Crate names it depends on: a library built on saola-ui needs its Swift module too.
    pub depends: Vec<String>,
}

/// Libraries among the project's dependencies. A project without `Cargo.toml` has none.
///
/// `renames`: `sao.config.json` `{ "ui": { "kit": "saola-ui" } }` lets a project write `@use kit::…` for crate `saola-ui`.
pub fn discover(root: &Path, renames: &Value) -> Result<Vec<UiLib>, String> {
    if !root.join("Cargo.toml").is_file() {
        return Ok(Vec::new());
    }
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(root)
        .args(["metadata", "--format-version=1"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let meta: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    from_metadata(&meta, renames)
}

/// Pure part of [`discover`]: picks the UI libraries out of `cargo metadata` output.
pub fn from_metadata(meta: &Value, renames: &Value) -> Result<Vec<UiLib>, String> {
    let mut libs: Vec<UiLib> = Vec::new();
    for pkg in meta["packages"].as_array().into_iter().flatten() {
        let saola = &pkg["metadata"]["saola"];
        let Some(prefix) = saola["ui"].as_str() else { continue };
        let crate_name = pkg["name"].as_str().unwrap_or_default().to_string();
        let Some(dir) = pkg["manifest_path"].as_str().and_then(|p| Path::new(p).parent()) else { continue };
        // `components()` drops the `.` of `resources = "."`
        let root: PathBuf = dir.join(saola["resources"].as_str().unwrap_or("resources")).components().collect();
        let manifest_rel = saola["manifest"].as_str().map(|m| dir.join(m));
        let manifest_path = manifest_rel.filter(|p| p.is_file()).unwrap_or_else(|| root.join(format!("{prefix}.json")));
        let manifest: Value = fs::read_to_string(&manifest_path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .ok_or_else(|| format!("{crate_name}: cannot read UI manifest {}", manifest_path.display()))?;
        let name = renames
            .as_object()
            .and_then(|o| o.iter().find(|(_, c)| c.as_str() == Some(crate_name.as_str())).map(|(alias, _)| alias.clone()))
            .unwrap_or_else(|| prefix.to_string());
        if let Some(other) = libs.iter().find(|l| l.name == name) {
            return Err(format!(
                "two UI libraries use the prefix `{name}` ({} and {crate_name}); rename one in sao.config.json: {{ \"ui\": {{ \"<prefix>\": \"<crate>\" }} }}",
                other.crate_name
            ));
        }
        let rel = |k: &str| manifest[k].as_str().map(|p| root.join(p));
        libs.push(UiLib {
            name,
            crate_name,
            version: pkg["version"].as_str().unwrap_or_default().to_string(),
            swift_module: manifest["swiftModule"].as_str().map(String::from),
            swift_sources: rel("swiftSources"),
            kotlin_module: rel("kotlinModule"),
            fonts: manifest["fonts"].as_array().into_iter().flatten().filter_map(|f| f.as_str()).map(|f| root.join(f)).collect(),
            depends: pkg["dependencies"].as_array().into_iter().flatten().filter_map(|d| d["name"].as_str().map(String::from)).collect(),
            root,
        });
    }
    libs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(libs)
}

/// Write `storage/saola/ui-libraries.json` (`{ "<prefix>": { "crate", "version", "root" } }`), the form `rust-saoc` reads.
pub fn write_registry(root: &Path, libs: &[UiLib]) -> std::io::Result<PathBuf> {
    let mut map = serde_json::Map::new();
    for l in libs {
        map.insert(l.name.clone(), json!({ "crate": l.crate_name, "version": l.version, "root": l.root.to_string_lossy() }));
    }
    let path = root.join(REGISTRY);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&path, serde_json::to_string_pretty(&Value::Object(map))? + "\n")?;
    Ok(path)
}

/// Discover and record the libraries for one build. Returns them with the registry path to pass as `SAOLA_UI_LIBS`.
pub fn prepare(root: &Path, config: &Value) -> Result<(Vec<UiLib>, PathBuf), String> {
    let libs = discover(root, &config["ui"])?;
    let path = write_registry(root, &libs).map_err(|e| format!("{REGISTRY}: {e}"))?;
    Ok((libs, path))
}

/// Gradle settings fragment for the libraries' Kotlin modules (rewritten each build). Each module is a project named
/// after the prefix (`:saolaui`), pointing at the library's own directory.
pub fn gradle_settings(libs: &[UiLib]) -> String {
    let mut out = String::from("// Generated by saola:build from storage/saola/ui-libraries.json. Do not edit.\n");
    for l in libs {
        if let Some(dir) = &l.kotlin_module {
            out.push_str(&format!("include(\":{}\")\nproject(\":{}\").projectDir = file({:?})\n", l.name, l.name, dir.to_string_lossy()));
        }
    }
    out
}

/// Gradle fragment applied to `:app`: depend on every library module.
pub fn gradle_app(libs: &[UiLib]) -> String {
    let mut out = String::from("// Generated by saola:build from storage/saola/ui-libraries.json. Do not edit.\ndependencies {\n");
    for l in libs.iter().filter(|l| l.kotlin_module.is_some()) {
        out.push_str(&format!("    add(\"implementation\", project(\":{}\"))\n", l.name));
    }
    out.push_str("}\n");
    out
}

/// Line that makes `file` apply `fragment` when present. Appended once to a scaffolded Gradle file that predates
/// UI libraries; a no-op when the line is already there.
pub fn ensure_apply_line(file: &Path, line: &str) -> std::io::Result<bool> {
    let text = fs::read_to_string(file)?;
    if text.contains(line) {
        return Ok(false);
    }
    let sep = if text.ends_with('\n') { "" } else { "\n" };
    fs::write(file, format!("{text}{sep}{line}\n"))?;
    Ok(true)
}

pub const SETTINGS_FRAGMENT: &str = "saola-ui-libraries.settings.gradle.kts";
pub const APP_FRAGMENT: &str = "saola-ui-libraries.app.gradle.kts";
pub const SETTINGS_APPLY: &str = "if (file(\"saola-ui-libraries.settings.gradle.kts\").exists()) apply(from = \"saola-ui-libraries.settings.gradle.kts\")";
pub const APP_APPLY: &str = "if (rootProject.file(\"saola-ui-libraries.app.gradle.kts\").exists()) apply(from = rootProject.file(\"saola-ui-libraries.app.gradle.kts\"))";

/// Write both Gradle fragments into `platforms/android` and hook them into `settings.gradle.kts` and
/// `app/build.gradle.kts`. Returns the files that gained the apply line.
pub fn wire_android(plat_dir: &Path, libs: &[UiLib]) -> std::io::Result<Vec<PathBuf>> {
    fs::write(plat_dir.join(SETTINGS_FRAGMENT), gradle_settings(libs))?;
    fs::write(plat_dir.join(APP_FRAGMENT), gradle_app(libs))?;
    let mut touched = Vec::new();
    for (file, line) in [(plat_dir.join("settings.gradle.kts"), SETTINGS_APPLY), (plat_dir.join("app/build.gradle.kts"), APP_APPLY)] {
        if file.is_file() && ensure_apply_line(&file, line)? {
            touched.push(file);
        }
    }
    Ok(touched)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("saola-ui-libs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn fake_crate(dir: &Path) {
        fs::create_dir_all(dir.join("resources")).unwrap();
        fs::write(
            dir.join("resources/saola-ui.json"),
            r#"{"specVersion":1,"swiftModule":"SaolaUI","swiftSources":"swift/Sources/SaolaUI","kotlinModule":"kotlin/saolaui","fonts":["fonts/a.ttf"],"components":{}}"#,
        )
        .unwrap();
    }

    fn meta(dir: &Path) -> Value {
        json!({ "packages": [
            { "name": "serde", "version": "1.0.0", "manifest_path": "/x/serde/Cargo.toml", "metadata": null },
            { "name": "saola-ui", "version": "0.1.0", "manifest_path": dir.join("Cargo.toml").to_string_lossy(),
              "metadata": { "saola": { "ui": "saolaui", "resources": "resources", "manifest": "resources/saola-ui.json" } } }
        ]})
    }

    #[test]
    fn finds_libraries_and_their_native_parts() {
        let d = tmp("find");
        fake_crate(&d);
        let libs = from_metadata(&meta(&d), &Value::Null).unwrap();
        assert_eq!(libs.len(), 1);
        let l = &libs[0];
        assert_eq!((l.name.as_str(), l.crate_name.as_str(), l.version.as_str()), ("saolaui", "saola-ui", "0.1.0"));
        assert_eq!(l.swift_sources.as_deref(), Some(d.join("resources/swift/Sources/SaolaUI").as_path()));
        assert_eq!(l.kotlin_module.as_deref(), Some(d.join("resources/kotlin/saolaui").as_path()));
        assert_eq!(l.fonts, vec![d.join("resources/fonts/a.ttf")]);
        // đổi tiền tố trong sao.config.json
        let renamed = from_metadata(&meta(&d), &json!({ "kit": "saola-ui" })).unwrap();
        assert_eq!(renamed[0].name, "kit");
        let reg = write_registry(&d, &libs).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(reg).unwrap()).unwrap();
        assert_eq!(v["saolaui"]["root"], d.join("resources").to_string_lossy().as_ref());
    }

    #[test]
    fn library_at_the_crate_root() {
        let d = tmp("root");
        fs::write(d.join("saola-ui.json"), r#"{"specVersion":1,"swiftModule":"AcmeUI","swiftSources":"swift/Sources/AcmeUI","fonts":["assets/fonts/a.ttf"],"components":{}}"#).unwrap();
        let meta = json!({ "packages": [{ "name": "acme-ui", "version": "0.1.0", "manifest_path": d.join("Cargo.toml").to_string_lossy(),
            "dependencies": [{ "name": "saola-ui" }],
            "metadata": { "saola": { "ui": "acmeui", "resources": ".", "manifest": "saola-ui.json" } } }] });
        let l = &from_metadata(&meta, &Value::Null).unwrap()[0];
        assert_eq!(l.root.as_os_str(), d.as_os_str());
        assert_eq!(l.swift_sources.as_deref(), Some(d.join("swift/Sources/AcmeUI").as_path()));
        assert_eq!(l.fonts, vec![d.join("assets/fonts/a.ttf")]);
        assert_eq!(l.depends, ["saola-ui"]);
    }

    #[test]
    fn wires_android_once() {
        let d = tmp("android");
        fake_crate(&d);
        let libs = from_metadata(&meta(&d), &Value::Null).unwrap();
        let plat = d.join("platforms/android");
        fs::create_dir_all(plat.join("app")).unwrap();
        fs::write(plat.join("settings.gradle.kts"), "include(\":app\")").unwrap();
        fs::write(plat.join("app/build.gradle.kts"), "plugins {}\n").unwrap();
        assert_eq!(wire_android(&plat, &libs).unwrap().len(), 2);
        assert!(wire_android(&plat, &libs).unwrap().is_empty(), "lần hai không thêm dòng");
        let settings = fs::read_to_string(plat.join(SETTINGS_FRAGMENT)).unwrap();
        assert!(settings.contains("include(\":saolaui\")") && settings.contains("kotlin/saolaui"), "{settings}");
        assert!(fs::read_to_string(plat.join(APP_FRAGMENT)).unwrap().contains("project(\":saolaui\")"));
        assert!(fs::read_to_string(plat.join("settings.gradle.kts")).unwrap().ends_with(&format!("{SETTINGS_APPLY}\n")));
    }
}
