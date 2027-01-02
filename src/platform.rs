//! Platform config scaffolding (`saola:platform:init`) and unified native/dist build
//! runner (`saola:build`) driven by `sao.config.json`.
//!
//! Creates missing platform project files (`platforms/apple`, `platforms/android`,
//! `platforms/tauri`, `platforms/electron`) without overwriting user-edited configs.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use laravel::console::{Console, command};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::config_cmd::{
    ResolvedTarget, ensure_config_file, read_json_file, resolve_all_apps, resolve_context_paths,
    resolve_target_shorthand, scaffold_context_dirs, write_json_file,
};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ScaffoldReport {
    pub created: Vec<String>,
    pub existing: Vec<String>,
    pub notes: Vec<String>,
}

/// Convert an app title or slug into a valid PascalCase Swift/Kotlin symbol (`Saola Todo` -> `SaolaTodo`).
pub fn to_pascal_ident(input: &str) -> String {
    let mut out = String::new();
    for word in input.split(|c: char| !c.is_ascii_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        return "SaolaApp".into();
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert_str(0, "Saola");
    }
    out
}

/// Convert a reverse-domain bundle ID into a valid Android Kotlin package name.
pub fn bundle_id_to_package(bundle_id: &str) -> String {
    let parts: Vec<String> = bundle_id
        .split('.')
        .filter(|s| !s.is_empty())
        .map(|seg| {
            let mut clean: String = seg
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c.to_ascii_lowercase() } else { '_' })
                .collect();
            if clean.is_empty() || clean.as_bytes()[0].is_ascii_digit() {
                clean.insert(0, '_');
            }
            clean
        })
        .collect();
    if parts.is_empty() { "org.saolabs.app".into() } else { parts.join(".") }
}

/// Compute a POSIX relative path from `from_dir` to `to_path` without requiring either to exist.
/// When only one of them is absolute, the other is taken from the working directory.
pub fn relative_path(from_dir: &Path, to_path: &Path) -> String {
    if from_dir.is_absolute() != to_path.is_absolute()
        && let (Ok(from), Ok(to)) = (std::path::absolute(from_dir), std::path::absolute(to_path))
    {
        return relative_path(&from, &to);
    }
    let normalize = |p: &Path| -> Vec<String> {
        let mut stack = Vec::new();
        for comp in p.components() {
            match comp {
                Component::CurDir => {}
                Component::ParentDir => {
                    if matches!(stack.last().map(String::as_str), Some(s) if s != "..") {
                        stack.pop();
                    } else {
                        stack.push("..".into());
                    }
                }
                Component::Normal(s) => stack.push(s.to_string_lossy().into_owned()),
                Component::RootDir => stack.push("/".into()),
                Component::Prefix(pre) => stack.push(pre.as_os_str().to_string_lossy().into_owned()),
            }
        }
        stack
    };

    let from_parts = normalize(from_dir);
    let to_parts = normalize(to_path);
    let common = from_parts
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count();
    let mut rel = Vec::new();
    for seg in &from_parts[common..] {
        if seg != "/" {
            rel.push("..".to_owned());
        }
    }
    for seg in &to_parts[common..] {
        rel.push(seg.clone());
    }
    if rel.is_empty() { ".".into() } else { rel.join("/") }
}

/// Extract `<key>KEY</key> ... <string>VAL</string>` from an Apple XML `Info.plist`.
pub fn read_plist_string(path: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let marker = format!("<key>{key}</key>");
    let start = text.find(&marker)? + marker.len();
    let after = &text[start..];
    let s_open = after.find("<string>")? + "<string>".len();
    let s_close = after[s_open..].find("</string>")?;
    let val = after[s_open..s_open + s_close].trim();
    (!val.is_empty()).then(|| val.to_owned())
}

/// Extract `namespace = "..."` from an Android `app/build.gradle.kts`.
pub fn read_gradle_namespace(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("namespace")
            && let Some(rhs) = rest.trim_start().strip_prefix('=')
        {
            let cleaned = rhs.trim().trim_matches('"').trim_matches('\'');
            if !cleaned.is_empty() {
                return Some(cleaned.to_owned());
            }
        }
    }
    None
}

fn find_android_sdk() -> Option<PathBuf> {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(val) = std::env::var(var) {
            let p = PathBuf::from(val.trim());
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        for candidate in [h.join("Library/Android/sdk"), h.join("Android/Sdk")] {
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    None
}

fn extract_dep_path(cargo_toml: &Path, crate_name: &str) -> Option<PathBuf> {
    let text = fs::read_to_string(cargo_toml).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || !trimmed.contains(crate_name) {
            continue;
        }
        if let Some(idx) = trimmed.find("path") {
            let after = &trimmed[idx + 4..];
            if let Some(rhs) = after.trim_start().strip_prefix('=') {
                let raw = rhs.trim().trim_start_matches(['"', '\'']);
                if let Some(end) = raw.find(['"', '\'']) {
                    let candidate = cargo_toml.parent()?.join(&raw[..end]);
                    if candidate.is_dir() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    None
}

/// Locate the local `saola-native` repository (for `swift/` and `kotlin/saolanative`).
pub fn find_saola_native_dir(root: &Path) -> Option<PathBuf> {
    if let Ok(val) = std::env::var("SAOLA_NATIVE_DIR") {
        let p = PathBuf::from(val.trim());
        if p.join("swift/Sources/SaolaNative").is_dir() || p.join("kotlin/saolanative").is_dir() {
            return Some(p);
        }
    }
    for rel in ["saola-native", "../saola-native", "../../saola-native"] {
        let p = root.join(rel);
        if p.join("swift/Sources/SaolaNative").is_dir() || p.join("kotlin/saolanative").is_dir() {
            return Some(p);
        }
    }
    if let Some(p) = extract_dep_path(&root.join("Cargo.toml"), "saola-native") {
        return Some(p);
    }
    None
}

fn binary_works(program: &Path, arg: &str) -> bool {
    Command::new(program)
        .arg(arg)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

fn supports_native_build(program: &Path) -> bool {
    let Ok(out) = Command::new(program).args(["native-build", "--help"]).output() else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stderr);
    text.contains("--out")
}

/// Locate the `rust-saoc` compiler binary from env, local workspace builds, or PATH.
pub fn find_compiler(root: &Path) -> Option<PathBuf> {
    if let Ok(val) = std::env::var("SAOLA_COMPILER") {
        let p = PathBuf::from(val.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let mut local: Vec<(std::time::SystemTime, PathBuf)> = [
        "../.cargo-target/release/rust-saoc",
        "../.cargo-target/debug/rust-saoc",
        "../../.cargo-target/release/rust-saoc",
        "../../.cargo-target/debug/rust-saoc",
        "../saola-compiler/target/release/rust-saoc",
        "../saola-compiler/target/debug/rust-saoc",
        "../../saola-compiler/target/release/rust-saoc",
        "../../saola-compiler/target/debug/rust-saoc",
        "target/release/rust-saoc",
        "target/debug/rust-saoc",
    ]
    .into_iter()
    .map(|rel| root.join(rel))
    .filter(|p| p.is_file())
    .map(|p| {
        let mtime = fs::metadata(&p)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        (mtime, p)
    })
    .collect();
    // Prefer newest local workspace build that supports `native-build`.
    local.sort_by_key(|item| std::cmp::Reverse(item.0));
    for (_, p) in &local {
        if supports_native_build(p) {
            return Some(p.clone());
        }
    }
    // with the compiler's source next to the app, a `rust-saoc` on PATH is an older install: it would compile with
    // yesterday's rules and drop views without a word. Make the caller ask for a local build instead.
    if compiler_source(root).is_some() {
        return None;
    }
    if supports_native_build(Path::new("rust-saoc")) {
        return Some(PathBuf::from("rust-saoc"));
    }
    None
}

/// The `saola-compiler` checkout beside the app (saola-ecosystem layout), if any.
pub fn compiler_source(root: &Path) -> Option<PathBuf> {
    ["../saola-compiler", "../../saola-compiler"]
        .into_iter()
        .map(|rel| root.join(rel))
        .find(|p| fs::read_to_string(p.join("Cargo.toml")).is_ok_and(|t| t.contains("name = \"saola-compiler\"")))
}

/// Why no compiler was found, with the command that fixes it.
fn compiler_missing(root: &Path) -> laravel::Error {
    match compiler_source(root) {
        Some(src) => laravel::Error::msg(format!(
            "`rust-saoc` is not built from {} (a `rust-saoc` on PATH is not used next to the source, it may be older): \
             run `cargo build --bin rust-saoc` there, or set SAOLA_COMPILER.",
            src.display()
        )),
        None => laravel::Error::msg("`rust-saoc` not found (install `saola-compiler` or set SAOLA_COMPILER)."),
    }
}

/// `rust-saoc 0.0.8`, or the bare path for a compiler too old to print its version.
fn compiler_label(compiler: &Path) -> String {
    Command::new(compiler)
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|v| v.starts_with("rust-saoc "))
        .map_or_else(|| compiler.display().to_string(), |v| format!("{v} ({})", compiler.display()))
}

const DEFAULT_MACOS_ICNS: &[u8] = include_bytes!("../assets/icons/AppIcon.icns");
const DEFAULT_IOS_ICON_PNG: &[u8] = include_bytes!("../assets/icons/ios-appicon.png");
const DEFAULT_ANDROID_FG_PNG: &[u8] = include_bytes!("../assets/icons/android-foreground.png");
const DEFAULT_ANDROID_LEGACY_PNG: &[u8] = include_bytes!("../assets/icons/android-legacy.png");
const DEFAULT_ANDROID_ROUND_PNG: &[u8] = include_bytes!("../assets/icons/android-legacy-round.png");

const ANDROID_IC_LAUNCHER_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@drawable/ic_launcher_background" />
    <foreground android:drawable="@drawable/ic_launcher_foreground" />
</adaptive-icon>
"#;

const ANDROID_IC_LAUNCHER_BG_XML: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <solid android:color="#FFFFFF" />
</shape>
"##;

pub(crate) fn write_bytes_if_missing(
    root: &Path,
    rel: &str,
    content: &[u8],
    force: bool,
    dry_run: bool,
    report: &mut ScaffoldReport,
) -> std::io::Result<bool> {
    let full = root.join(rel);
    if full.exists() && !force {
        report.existing.push(rel.to_owned());
        return Ok(false);
    }
    if !dry_run {
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&full, content)?;
    }
    report.created.push(rel.to_owned());
    Ok(true)
}

fn write_if_missing(
    root: &Path,
    rel: &str,
    content: &str,
    force: bool,
    dry_run: bool,
    report: &mut ScaffoldReport,
) -> std::io::Result<bool> {
    write_bytes_if_missing(root, rel, content.as_bytes(), force, dry_run, report)
}

fn swift_ios_plist() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>LSRequiresIPhoneOS</key>
	<true/>
	<key>UIDeviceFamily</key>
	<array>
		<integer>1</integer>
		<integer>2</integer>
	</array>
	<key>UILaunchScreen</key>
	<dict/>
	<key>UIApplicationSceneManifest</key>
	<dict>
		<key>UIApplicationSupportsMultipleScenes</key>
		<true/>
	</dict>
	<key>UIViewControllerBasedStatusBarAppearance</key>
	<true/>
	<key>UIApplicationSupportsIndirectInputEvents</key>
	<true/>
	<key>UISupportedInterfaceOrientations</key>
	<array>
		<string>UIInterfaceOrientationPortrait</string>
		<string>UIInterfaceOrientationLandscapeLeft</string>
		<string>UIInterfaceOrientationLandscapeRight</string>
	</array>
	<key>NSAppTransportSecurity</key>
	<dict>
		<key>NSAllowsLocalNetworking</key>
		<true/>
	</dict>
	<key>CFBundleIdentifier</key>
	<string>$(PRODUCT_BUNDLE_IDENTIFIER)</string>
	<key>CFBundleExecutable</key>
	<string>$(EXECUTABLE_NAME)</string>
	<key>CFBundleName</key>
	<string>$(PRODUCT_NAME)</string>
	<key>CFBundleDisplayName</key>
	<string>$(APP_DISPLAY_NAME)</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$(MARKETING_VERSION)</string>
	<key>CFBundleVersion</key>
	<string>$(CURRENT_PROJECT_VERSION)</string>
</dict>
</plist>
"#
    .to_owned()
}

fn swift_macos_plist() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>NSAppTransportSecurity</key>
	<dict>
		<key>NSAllowsLocalNetworking</key>
		<true/>
	</dict>
	<key>CFBundleIdentifier</key>
	<string>$(PRODUCT_BUNDLE_IDENTIFIER)</string>
	<key>CFBundleExecutable</key>
	<string>$(EXECUTABLE_NAME)</string>
	<key>CFBundleName</key>
	<string>$(PRODUCT_NAME)</string>
	<key>CFBundleDisplayName</key>
	<string>$(APP_DISPLAY_NAME)</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$(MARKETING_VERSION)</string>
	<key>CFBundleVersion</key>
	<string>$(CURRENT_PROJECT_VERSION)</string>
	<key>LSMinimumSystemVersion</key>
	<string>$(MACOSX_DEPLOYMENT_TARGET)</string>
	<key>CFBundleIconFile</key>
	<string>AppIcon</string>
</dict>
</plist>
"#
    .to_owned()
}

fn swift_app_entry(exec_name: &str) -> String {
    // `Main` suffix: an app named "Saola" would otherwise declare `SaolaApp`, hiding the runtime's `SaolaApp`.
    format!(
        r#"import SwiftUI
import SaolaNative

@main
struct {exec_name}Main: App {{
    init() {{
        SaolaGenerated.boot()
    }}

    var body: some Scene {{
        WindowGroup {{
            SaolaRoot(initial: SaolaGenerated.initial) {{ route in
                SaolaGenerated.screen(route)
            }}
        }}
        #if os(macOS)
        .defaultSize(width: 1100, height: 760)
        #endif
    }}
}}
"#
    )
}

fn android_settings_gradle(project_name: &str, saolanative_rel: &str) -> String {
    format!(
        r#"pluginManagement {{ repositories {{ google(); mavenCentral(); gradlePluginPortal() }} }}
dependencyResolutionManagement {{ repositories {{ google(); mavenCentral() }} }}
rootProject.name = "{project_name}"
include(":app", ":saolanative")
val saolaNativeDir = System.getenv("SAOLA_NATIVE_DIR")
project(":saolanative").projectDir = if (!saolaNativeDir.isNullOrBlank()) {{
    file("$saolaNativeDir/kotlin/saolanative")
}} else {{
    file("{saolanative_rel}")
}}
if (file("saola-ui-libraries.settings.gradle.kts").exists()) apply(from = "saola-ui-libraries.settings.gradle.kts")
"#
    )
}

const ANDROID_ROOT_BUILD_GRADLE: &str = r#"plugins {
    id("com.android.application") version "9.5.2" apply false
    id("com.android.library") version "9.5.2" apply false
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.10" apply false
}
"#;

const ANDROID_GRADLE_PROPERTIES: &str = "org.gradle.jvmargs=-Xmx2g\nandroid.useAndroidX=true\n";

const ANDROID_PROJECT_FILES: &[(&str, &[u8])] = &[
    ("gradlew", include_bytes!("../assets/platforms/android/gradlew")),
    ("gradlew.bat", include_bytes!("../assets/platforms/android/gradlew.bat")),
    ("gradle/wrapper/gradle-wrapper.jar", include_bytes!("../assets/platforms/android/gradle-wrapper.jar")),
    ("gradle/wrapper/gradle-wrapper.properties", include_bytes!("../assets/platforms/android/gradle-wrapper.properties")),
    ("keystore.properties.example", include_bytes!("../assets/platforms/android/keystore.properties.example")),
    (".gitignore", include_bytes!("../assets/platforms/android/gitignore")),
];

fn android_app_build_gradle(namespace: &str, app_id: &str) -> String {
    format!(
        r#"import java.util.Properties

plugins {{
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}}

// Release signing: SAOLA_ANDROID_* in the project's .env, or keystore.properties (git-ignored, see keystore.properties.example).
val signing = Properties().apply {{
    rootProject.file("keystore.properties").takeIf {{ it.exists() }}?.inputStream()?.use {{ load(it) }}
}}
fun signingValue(key: String, env: String): String? = signing.getProperty(key)?.ifBlank {{ null }} ?: System.getenv(env)?.ifBlank {{ null }}

android {{
    namespace = "{namespace}"
    compileSdk = 36
    defaultConfig {{
        applicationId = "{app_id}"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }}
    signingConfigs {{
        signingValue("storeFile", "SAOLA_ANDROID_KEYSTORE")?.let {{ keystore ->
            create("release") {{
                storeFile = rootProject.file(keystore)
                storePassword = signingValue("storePassword", "SAOLA_ANDROID_STORE_PASSWORD")
                keyAlias = signingValue("keyAlias", "SAOLA_ANDROID_KEY_ALIAS")
                keyPassword = signingValue("keyPassword", "SAOLA_ANDROID_KEY_PASSWORD")
            }}
        }}
    }}
    buildTypes {{
        getByName("release") {{ signingConfig = signingConfigs.findByName("release") }}
    }}
    buildFeatures {{ compose = true }}
    sourceSets {{
        getByName("main") {{
            kotlin.srcDirs("src/main/kotlin", "../generated")
        }}
    }}
}}

dependencies {{
    implementation(project(":saolanative"))
    implementation(platform("androidx.compose:compose-bom:2025.09.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.2")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}}
if (rootProject.file("saola-ui-libraries.app.gradle.kts").exists()) apply(from = rootProject.file("saola-ui-libraries.app.gradle.kts"))
"#
    )
}

/// Scheme của app = tên viết thường chỉ giữ chữ và số ("Lamson Rust" → lamsonrust).
fn url_scheme(app_name: &str) -> String {
    let scheme: String = app_name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    if scheme.is_empty() { "saolaapp".to_owned() } else { scheme }
}

fn android_manifest_xml(app_name: &str) -> String {
    let scheme = url_scheme(app_name);
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.INTERNET" />
    <application
        android:label="{app_name}"
        android:icon="@mipmap/ic_launcher"
        android:roundIcon="@mipmap/ic_launcher_round"
        android:usesCleartextTraffic="true"
        android:theme="@android:style/Theme.Material.Light.NoActionBar">
        <activity
            android:name=".SaolaNativeActivity"
            android:exported="true"
            android:launchMode="singleTask"
            android:windowSoftInputMode="adjustResize">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
            <!-- đăng nhập bên thứ ba (App.Auth.oauth) trả về `{scheme}://…` -->
            <intent-filter>
                <action android:name="android.intent.action.VIEW" />
                <category android:name="android.intent.category.DEFAULT" />
                <category android:name="android.intent.category.BROWSABLE" />
                <data android:scheme="{scheme}" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#
    )
}

fn android_activity_kt(namespace: &str) -> String {
    format!(
        r#"package {namespace}

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import {namespace}.generated.SaolaGenerated
import dev.saola.saolanative.SaolaApp
import dev.saola.saolanative.SaolaRoot
import dev.saola.saolanative.SaolaTheme

class SaolaNativeActivity : ComponentActivity() {{
    override fun onCreate(savedInstanceState: Bundle?) {{
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        SaolaApp.init(applicationContext)
        SaolaGenerated.boot()
        setContent {{
            SaolaTheme {{
                SaolaRoot(initial = SaolaGenerated.initial) {{ route ->
                    SaolaGenerated.Screen(route)
                }}
            }}
        }}
    }}
}}
"#
    )
}

pub(crate) fn electron_main_source(dist_rel_from_platform: &str) -> String {
    format!(
        "import {{ startSaolaApp }} from '@saolabs/electron';\nimport {{ app }} from 'electron';\nimport {{ join }} from 'node:path';\nimport {{ fileURLToPath }} from 'node:url';\n\n// Packaged: the build copied into the app's resources. Development: the sao-dist output (SAOLA_DIST overrides it).\nconst dist = app.isPackaged ? join(process.resourcesPath, 'dist') : process.env.SAOLA_DIST || fileURLToPath(new URL('{dist_rel_from_platform}', import.meta.url));\nstartSaolaApp({{ dist }});\n"
    )
}

/// `platforms/electron/package.json`: `npm run start` in development, `npm run dist` packages installers.
/// Signing keys come from electron-builder's variables (`CSC_LINK`, `APPLE_ID`, …), never from this file.
pub(crate) fn electron_package_json(name: &str, id: &str, dist_rel: &str, out_rel: &str) -> String {
    let slug = name
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() { "saola-app".to_owned() } else { slug };
    let package = serde_json::json!({
        "name": format!("{slug}-desktop"),
        "version": "0.1.0",
        "private": true,
        "description": name,
        "type": "module",
        "main": "main.mjs",
        "scripts": { "start": "electron .", "dist": "electron-builder" },
        "dependencies": { "@saolabs/electron": "^0.1.1" },
        "devDependencies": { "electron": "^45.0.0", "electron-builder": "^26.0.0" },
        "build": {
            "appId": id,
            "productName": name,
            "directories": { "output": out_rel },
            "files": ["main.mjs"],
            "extraResources": [{ "from": dist_rel, "to": "dist" }],
            "mac": { "target": "dmg", "hardenedRuntime": true },
            "win": { "target": "nsis" },
            "linux": { "target": ["AppImage", "deb"] }
        }
    });
    format!("{}\n", serde_json::to_string_pretty(&package).unwrap_or_default())
}

fn resolved_exec_name(root: &Path, target: &ResolvedTarget, plist_rel: Option<&str>) -> String {
    if let Some(rel) = plist_rel
        && let Some(existing) = crate::xcode::product_name(&root.join(&target.platform_dir))
            .or_else(|| read_plist_string(&root.join(rel), "CFBundleExecutable"))
        && !existing.starts_with('$')
    {
        return existing;
    }
    to_pascal_ident(&target.name)
}

/// Sync newly-created `platforms/tauri/src-tauri/tauri.conf.json` with `sao.config.json`.
/// Only touches `tauri.conf.json` if `force` or if `tauri.conf.json` was missing.
pub fn sync_tauri_config(root: &Path, target: &ResolvedTarget, force: bool) -> std::io::Result<bool> {
    let tauri_root = root.join(&target.platform_dir).join("src-tauri");
    let conf_path = tauri_root.join("tauri.conf.json");
    if !conf_path.is_file() {
        return Ok(false);
    }
    let dist_from_src_tauri = relative_path(
        Path::new(&target.platform_dir).join("src-tauri").as_path(),
        Path::new(&target.out_dir).join(&target.context).as_path(),
    );
    let raw = fs::read_to_string(&conf_path)?;
    let Ok(mut val) = serde_json::from_str::<Value>(&raw) else {
        return Ok(false);
    };
    let Some(obj) = val.as_object_mut() else {
        return Ok(false);
    };
    let mut changed = false;
    if force || obj.get("identifier").and_then(Value::as_str).is_some_and(|id| id == "com.tauri.dev" || id.starts_with("com.example.")) {
        obj.insert("identifier".into(), Value::String(target.id.clone()));
        changed = true;
    }
    if force || obj.get("productName").and_then(Value::as_str).is_some() {
        let cur = obj.get("productName").and_then(Value::as_str).unwrap_or("");
        if force || cur.is_empty() || cur == "app" {
            obj.insert("productName".into(), Value::String(target.name.clone()));
            changed = true;
        }
    }
    if force {
        let build = obj.entry("build").or_insert_with(|| Value::Object(Map::new()));
        if let Some(bobj) = build.as_object_mut() {
            bobj.insert("frontendDist".into(), Value::String(dist_from_src_tauri));
            changed = true;
        }
    }
    // the bundler writes the scheme into Info.plist and the installers: a sign-in in the browser comes back through it
    let plugins = obj.entry("plugins").or_insert_with(|| Value::Object(Map::new()));
    if let Some(plugins) = plugins.as_object_mut().filter(|plugins| !plugins.contains_key("deep-link")) {
        plugins.insert("deep-link".into(), serde_json::json!({ "desktop": { "schemes": [url_scheme(&target.name)] } }));
        changed = true;
    }
    if changed {
        let mut out = serde_json::to_string_pretty(&val)?;
        out.push('\n');
        fs::write(conf_path, out)?;
    }
    Ok(changed)
}

/// Scaffold missing config/entry files for one resolved delivery target (`swiftui`, `compose`, `electron`, `tauri`).
pub fn scaffold_target(
    root: &Path,
    config: &Value,
    target: &ResolvedTarget,
    force: bool,
    dry_run: bool,
) -> Result<ScaffoldReport, String> {
    let io = |e: std::io::Error| e.to_string();
    let mut report = ScaffoldReport::default();

    // Ensure context source directories (`views/`, `assets/css/`, `app/`) exist before any build.
    if !dry_run {
        scaffold_context_dirs(root, config, &target.context).map_err(io)?;
    }

    let plat = target.platform_dir.trim_end_matches('/');
    // every way to get a platform (`add native`, `platform:init`, `build`) comes through here
    report.created.extend(crate::dist_env::scaffold_signing(root, &target.engine, plat, dry_run).map_err(io)?);
    match target.engine.as_str() {
        "swiftui" => {
            // dự án cũ để ở `platforms/ios`: không tự chuyển chỉnh sửa của người dùng, chỉ báo
            if let Some(base) = plat.strip_suffix("apple")
                && !root.join(plat).exists()
                && root.join(format!("{base}ios")).exists()
            {
                report.notes.push(format!(
                    "{base}ios is no longer used: the Apple project now lives in {plat}. Move your edits there, or set \"platformDir\": \"{base}ios\" on the target to keep it."
                ));
            }
            let ios_plist = format!("{plat}/Info.plist");
            let macos_plist = format!("{plat}/Info.macos.plist");
            let app_swift = format!("{plat}/SaolaNativeApp.swift");
            let exec_name = resolved_exec_name(root, target, Some(&ios_plist));

            write_if_missing(root, &ios_plist, &swift_ios_plist(), force, dry_run, &mut report)
                .map_err(io)?;
            write_if_missing(root, &macos_plist, &swift_macos_plist(), force, dry_run, &mut report)
                .map_err(io)?;
            write_if_missing(root, &app_swift, &swift_app_entry(&exec_name), force, dry_run, &mut report)
                .map_err(io)?;
            write_bytes_if_missing(root, &format!("{plat}/AppIcon.icns"), DEFAULT_MACOS_ICNS, force, dry_run, &mut report)
                .map_err(io)?;
            write_bytes_if_missing(root, &format!("{plat}/AppIcon.png"), DEFAULT_IOS_ICON_PNG, force, dry_run, &mut report)
                .map_err(io)?;
            crate::xcode::scaffold(root, plat, target, &exec_name, force, dry_run, &mut report).map_err(io)?;
            if !dry_run {
                fs::create_dir_all(root.join(plat).join("generated")).map_err(io)?;
                // the project opens (and resolves its package) right after `platform:init`
                if let Some(native) = find_saola_native_dir(root) {
                    let libs = crate::ui_libs::discover(root, &config["ui"]).unwrap_or_default();
                    crate::xcode::sync_packages(&root.join(plat), &native, &libs).map_err(io)?;
                }
            }
        }
        "compose" => {
            let native_rel = find_saola_native_dir(root)
                .map(|p| relative_path(root.join(plat).as_path(), &p.join("kotlin/saolanative")))
                .unwrap_or_else(|| {
                    relative_path(
                        Path::new(plat),
                        Path::new("../saola-native/kotlin/saolanative"),
                    )
                });
            let gradle_app_rel = format!("{plat}/app/build.gradle.kts");
            let pkg = read_gradle_namespace(&root.join(&gradle_app_rel))
                .unwrap_or_else(|| bundle_id_to_package(&target.id));
            let proj_slug = target
                .name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_owned();
            let proj_name = if proj_slug.is_empty() {
                "saola-android".to_owned()
            } else if proj_slug.ends_with("-android") {
                proj_slug
            } else {
                format!("{proj_slug}-android")
            };

            write_if_missing(
                root,
                &format!("{plat}/settings.gradle.kts"),
                &android_settings_gradle(&proj_name, &native_rel),
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_if_missing(
                root,
                &format!("{plat}/build.gradle.kts"),
                ANDROID_ROOT_BUILD_GRADLE,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_if_missing(
                root,
                &format!("{plat}/gradle.properties"),
                ANDROID_GRADLE_PROPERTIES,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_if_missing(
                root,
                &gradle_app_rel,
                &android_app_build_gradle(&pkg, &target.id),
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_if_missing(
                root,
                &format!("{plat}/app/src/main/AndroidManifest.xml"),
                &android_manifest_xml(&target.name),
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            let kt_rel = format!(
                "{plat}/app/src/main/kotlin/{}/SaolaNativeActivity.kt",
                pkg.replace('.', "/")
            );
            write_if_missing(root, &kt_rel, &android_activity_kt(&pkg), force, dry_run, &mut report)
                .map_err(io)?;

            // Gradle wrapper (Android Studio, CI and saola:build run the same Gradle), signing example, .gitignore
            for (name, content) in ANDROID_PROJECT_FILES {
                let rel = format!("{plat}/{name}");
                let created = write_bytes_if_missing(root, &rel, content, force, dry_run, &mut report).map_err(io)?;
                #[cfg(unix)]
                if created && !dry_run && *name == "gradlew" {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(root.join(&rel), fs::Permissions::from_mode(0o755)).map_err(io)?;
                }
                #[cfg(not(unix))]
                let _ = created;
            }

            // Default adaptive & legacy Saola launcher icons (never overwrites custom icons).
            write_if_missing(
                root,
                &format!("{plat}/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml"),
                ANDROID_IC_LAUNCHER_XML,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_if_missing(
                root,
                &format!("{plat}/app/src/main/res/mipmap-anydpi-v26/ic_launcher_round.xml"),
                ANDROID_IC_LAUNCHER_XML,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_if_missing(
                root,
                &format!("{plat}/app/src/main/res/drawable/ic_launcher_background.xml"),
                ANDROID_IC_LAUNCHER_BG_XML,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_bytes_if_missing(
                root,
                &format!("{plat}/app/src/main/res/drawable-xxxhdpi/ic_launcher_foreground.png"),
                DEFAULT_ANDROID_FG_PNG,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_bytes_if_missing(
                root,
                &format!("{plat}/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png"),
                DEFAULT_ANDROID_LEGACY_PNG,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_bytes_if_missing(
                root,
                &format!("{plat}/app/src/main/res/mipmap-xxxhdpi/ic_launcher_round.png"),
                DEFAULT_ANDROID_ROUND_PNG,
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;

            let local_props = format!("{plat}/local.properties");
            if let Some(sdk) = find_android_sdk() {
                let escaped = sdk.to_string_lossy().replace('\\', "\\\\");
                write_if_missing(
                    root,
                    &local_props,
                    &format!("sdk.dir={escaped}\n"),
                    false,
                    dry_run,
                    &mut report,
                )
                .map_err(io)?;
            } else if !root.join(&local_props).exists() {
                report.notes.push(format!(
                    "Android SDK not auto-detected for `{local_props}`; set ANDROID_HOME before running Gradle."
                ));
            }
            if !dry_run {
                fs::create_dir_all(root.join(plat).join("generated")).map_err(io)?;
            }
        }
        "electron" => {
            let main_rel = format!("{plat}/main.mjs");
            let dist_rel = relative_path(
                Path::new(plat),
                Path::new(&target.out_dir).join(&target.context).as_path(),
            );
            write_if_missing(root, &main_rel, &electron_main_source(&dist_rel), force, dry_run, &mut report)
                .map_err(io)?;
            let out_rel = relative_path(Path::new(plat), Path::new(&app_output_bucket(config, target, "electron")));
            write_if_missing(
                root,
                &format!("{plat}/package.json"),
                &electron_package_json(&target.name, &target.id, &dist_rel, &out_rel),
                force,
                dry_run,
                &mut report,
            )
            .map_err(io)?;
            write_if_missing(root, &format!("{plat}/.gitignore"), "node_modules/\n", force, dry_run, &mut report).map_err(io)?;
        }
        "native" => {
            let manifest = format!("{plat}/Cargo.toml");
            if root.join(&manifest).exists() && !force {
                report.existing.push(manifest);
            } else {
                // crates.io mặc định; SAOLA_NATIVE_DIR để phát triển saola-native tại chỗ
                let source = match std::env::var_os("SAOLA_NATIVE_DIR") {
                    // cả hai phía tuyệt đối để đường dẫn tương đối không phụ thuộc thư mục đang đứng
                    Some(dir) => {
                        let kit = relative_path(
                            &std::path::absolute(root.join(plat)).map_err(io)?,
                            &std::path::absolute(dir).map_err(io)?,
                        );
                        format!("path = \"{kit}\"")
                    }
                    None => "version = \"0.4\"".to_owned(),
                };
                write_if_missing(root, &manifest, &native_cargo_toml(&target.name, &source), force, dry_run, &mut report)
                    .map_err(io)?;
            }
            write_if_missing(root, &format!("{plat}/.gitignore"), "/target\n", force, dry_run, &mut report)
                .map_err(io)?;
            write_if_missing(root, &format!("{plat}/src/main.rs"), NATIVE_MAIN_RS, force, dry_run, &mut report)
                .map_err(io)?;
        }
        "tauri" => {
            let conf_rel = format!("{plat}/src-tauri/tauri.conf.json");
            if root.join(&conf_rel).exists() {
                report.existing.push(conf_rel);
            } else {
                report.notes.push(format!(
                    "Tauri project missing `{conf_rel}`; run `saola add native` (or `npx tauri init` in `{plat}`) to initialize Tauri."
                ));
            }
        }
        _ => {}
    }

    Ok(report)
}

const NATIVE_MAIN_RS: &str = r#"// Toàn bộ màn hình ở `generated/` do `saola:build` sinh từ `.sao` + CSS. Không viết UI ở đây.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[path = "../generated/mod.rs"]
mod generated;

fn main() {
    saola_native::run(generated::APP);
}
"#;

/// `source`: `version = "…"` hoặc `path = "…"` của `saola-native`; mã sinh ra gọi nó bằng tên `saolanative`.
fn native_cargo_toml(app_name: &str, source: &str) -> String {
    let slug: String = app_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = slug.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    let slug = if slug.starts_with(|c: char| c.is_ascii_alphabetic()) { slug } else { format!("app-{slug}") };
    format!(
        "[package]\nname = \"{slug}-desktop\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n\
         [dependencies]\nsaola-native = {{ {source}, default-features = false, features = [\"desktop\"] }}\n\n[workspace]\n"
    )
}

/// `cargo build` vỏ app desktop rồi chép binary vào `build/desktop-native/`.
fn build_native_app(
    root: &Path,
    config: &Value,
    target: &ResolvedTarget,
    release: bool,
    console: &mut Console,
) -> laravel::Result<PathBuf> {
    let manifest = root.join(&target.platform_dir).join("Cargo.toml");
    let manifest_arg = manifest.to_string_lossy().into_owned();
    // workspace cha có thể đổi target-dir, nên hỏi cargo thay vì đoán
    let meta = run_capture(
        "cargo",
        &["metadata", "--format-version=1", "--no-deps", "--manifest-path", &manifest_arg],
        "cargo metadata",
    )?;
    let meta: Value = serde_json::from_str(&meta).map_err(|e| laravel::Error::msg(format!("cargo metadata: {e}")))?;
    let (Some(target_dir), Some(name)) = (meta["target_directory"].as_str(), meta["packages"][0]["name"].as_str()) else {
        return Err(laravel::Error::msg(format!("`{manifest_arg}` is not a Cargo package")));
    };

    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--manifest-path", &manifest_arg]);
    if release {
        cmd.arg("--release");
    }
    if !target.api_url.is_empty() {
        cmd.env("SAOLA_BUILD_API_URL", &target.api_url);
    }
    console.step(format!("cargo build in {}", target.platform_dir));
    run_checked(&mut cmd, "cargo build (desktop native; Linux/macOS need GTK 4 and libadwaita)")?;

    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let built = Path::new(target_dir).join(if release { "release" } else { "debug" }).join(&file);
    let out_dir = root.join(app_output_bucket(config, target, "desktop-native"));
    let out = out_dir.join(&file);
    fs::create_dir_all(&out_dir)
        .and_then(|()| fs::copy(&built, &out))
        .map_err(|e| laravel::Error::msg(format!("copy `{}`: {e}", built.display())))?;
    Ok(out)
}

fn app_output_bucket(config: &Value, target: &ResolvedTarget, leaf: &str) -> String {
    let build_root = config
        .get("paths")
        .and_then(|p| p.get("build"))
        .and_then(Value::as_str)
        .unwrap_or("build");
    let multi_app = config
        .get("apps")
        .and_then(Value::as_object)
        .is_some_and(|a| a.len() > 1);
    if multi_app {
        format!("{build_root}/{}/{leaf}", target.app)
    } else {
        format!("{build_root}/{leaf}")
    }
}

fn sao_dist(root: &Path, app_spec: &str, mode: &str, config: &str, console: &mut Console) -> laravel::Result<()> {
    let env = crate::dist_env::load(root, mode).map_err(laravel::Error::msg)?;
    npx_saola(root, &["sao-dist", "--app", app_spec, "--mode", mode, "--config", config], &env, console)
}

/// The project's own Vite build bundles this context: it has the entry `saola:install` writes, over the modules `saola compile`
/// writes for `serverViews`.
fn bundles_with_vite(root: &Path, cfg: &Value, context: &str) -> bool {
    cfg.pointer("/serverViews/contexts").is_some_and(|contexts| contexts.get(context).is_some())
        && root.join(format!("resources/js/{context}.ts")).is_file()
}

/// Runs an `@saolabs/builder` command with the `rust-saoc` found here, so a Rust app needs neither PHP nor SAOLA_COMPILER.
fn npx_saola(root: &Path, args: &[&str], env: &std::collections::BTreeMap<String, String>, console: &mut Console) -> laravel::Result<()> {
    // called by the name the npm package has (`sao-dist`): `saola` itself is a native program; shown as the `saola` command it is
    let shown = args.join(" ").replacen("sao-", "saola ", 1);
    console.step(&shown);
    let mut cmd = command_for("npx");
    // `--no-install`: never download
    cmd.current_dir(root).arg("--no-install").args(args).envs(env);
    with_ui_registry(&mut cmd, root);
    if let Some(compiler) = find_compiler(root) {
        console.line(format!("compiler: {}", compiler_label(&compiler)));
        // the child runs in `root`: a path found relative to it must not be resolved twice
        let compiler = if compiler.components().count() > 1 { std::path::absolute(&compiler).unwrap_or(compiler) } else { compiler };
        cmd.env("SAOLA_COMPILER", compiler);
    } else if compiler_source(root).is_some() && std::env::var_os("SAOLA_COMPILER").is_none() {
        // the builder would fall back to PATH on its own
        return Err(compiler_missing(root));
    }
    run_checked(&mut cmd, &shown)
}

/// `SAOLA_UI_LIBS` for a child `rust-saoc` / builder, when this build recorded UI libraries.
fn with_ui_registry(cmd: &mut Command, root: &Path) {
    let reg = root.join(crate::ui_libs::REGISTRY);
    if reg.is_file() {
        cmd.env("SAOLA_UI_LIBS", std::path::absolute(&reg).unwrap_or(reg));
    }
}

/// The file to start for `program`. On Windows npm and npx are `.cmd` files, and `Command` adds only `.exe` to a bare name.
fn program_file(program: &str, windows: bool) -> &str {
    match program {
        "npm" if windows => "npm.cmd",
        "npx" if windows => "npx.cmd",
        _ => program,
    }
}

/// `Command::new` for a program named as in a shell; always start npm and npx through this.
pub(crate) fn command_for(program: &str) -> Command {
    Command::new(program_file(program, cfg!(windows)))
}

pub(crate) fn run_checked(cmd: &mut Command, label: &str) -> laravel::Result<()> {
    let status = cmd.status().map_err(|e| laravel::Error::msg(format!("{label}: {e}")))?;
    if !status.success() {
        return Err(laravel::Error::msg(format!("{label} exited with {status}")));
    }
    Ok(())
}

pub(crate) fn run_capture(program: &str, args: &[&str], label: &str) -> laravel::Result<String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| laravel::Error::msg(format!("{label}: {e}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(laravel::Error::msg(format!("{label} failed: {}", stderr.trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn resolve_java_home() -> Option<String> {
    if let Ok(val) = std::env::var("JAVA_HOME") {
        let p = PathBuf::from(val.trim());
        if p.join("bin/java").is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    for ver in ["21", "17"] {
        if let Ok(out) = Command::new("/usr/libexec/java_home").args(["-v", ver]).output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !s.is_empty() && Path::new(&s).join("bin/java").is_file() {
                return Some(s);
            }
        }
    }
    for candidate in [
        "/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home",
        "/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home",
        "/usr/local/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home",
        "/usr/local/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home",
        "/Applications/Android Studio.app/Contents/jbr/Contents/Home",
        "/usr/lib/jvm/java-21-openjdk-amd64",
        "/usr/lib/jvm/java-21-openjdk-arm64",
        "/usr/lib/jvm/java-17-openjdk-amd64",
        "/usr/lib/jvm/java-17-openjdk-arm64",
    ] {
        if Path::new(candidate).join("bin/java").is_file() {
            return Some(candidate.to_owned());
        }
    }
    None
}

fn find_gradle_bin(plat_dir: &Path) -> Option<PathBuf> {
    let wrapper = if cfg!(windows) { plat_dir.join("gradlew.bat") } else { plat_dir.join("gradlew") };
    if wrapper.is_file() {
        // the child runs in `plat_dir`: a relative program path would be resolved twice
        return Some(std::path::absolute(&wrapper).unwrap_or(wrapper));
    }
    if let Ok(val) = std::env::var("SAOLA_GRADLE_BIN") {
        let p = PathBuf::from(val.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    if binary_works(Path::new("gradle"), "--version") {
        return Some(PathBuf::from("gradle"));
    }
    if let Ok(home) = std::env::var("HOME") {
        let dists = PathBuf::from(home).join(".gradle/wrapper/dists");
        if let Ok(entries) = fs::read_dir(dists) {
            let mut found = Vec::new();
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.starts_with("gradle-") {
                    continue;
                }
                if let Ok(hashes) = fs::read_dir(e.path()) {
                    for h in hashes.flatten() {
                        if let Ok(inner) = fs::read_dir(h.path()) {
                            for dir in inner.flatten() {
                                let bin = dir.path().join("bin/gradle");
                                if bin.is_file() {
                                    found.push(bin);
                                }
                            }
                        }
                    }
                }
            }
            found.sort();
            if let Some(last) = found.pop() {
                return Some(last);
            }
        }
    }
    None
}

/// Writes a copy of the exported runtime whose server address is the target's `apiUrl`, for `rust-saoc native-build`.
/// The export only knows `APP_URL`, the address of the machine that builds. Without an `apiUrl` the export is used as is.
fn target_runtime(root: &Path, target: &ResolvedTarget, runtime_path: &str) -> laravel::Result<String> {
    if target.api_url.is_empty() {
        return Ok(runtime_path.to_owned());
    }
    let mut runtime: Value = serde_json::from_str(&fs::read_to_string(root.join(runtime_path))?)
        .map_err(|e| laravel::Error::msg(format!("`{runtime_path}`: {e}")))?;
    let Some(href) = runtime.get_mut(&target.context).and_then(|c| c.get_mut("href")).and_then(Value::as_object_mut) else {
        // rust-saoc reports a context the export does not have
        return Ok(runtime_path.to_owned());
    };
    href.insert("primary".into(), Value::String(target.api_url.clone()));
    let out = Path::new(runtime_path)
        .with_extension(format!("{}-{}.json", target.app, target.target))
        .to_string_lossy()
        .into_owned();
    fs::write(root.join(&out), runtime.to_string())?;
    Ok(out)
}

fn run_rust_saoc_native(
    root: &Path,
    config: &Value,
    target: &ResolvedTarget,
    runtime_path: &str,
    package_opt: Option<&str>,
    console: &mut Console,
) -> laravel::Result<()> {
    // `package_opt`: package Kotlin, hoặc app id của app desktop native.
    if let Ok(value) = std::env::var("SAOLA_COMPILER") {
        if !value.trim().is_empty() && !Path::new(value.trim()).is_file() {
            return Err(laravel::Error::msg(format!("SAOLA_COMPILER does not point to a file: {value}")));
        }
    }
    let compiler = find_compiler(root).ok_or_else(|| compiler_missing(root))?;
    console.line(format!("compiler: {}", compiler_label(&compiler)));
    let sources = resolve_context_paths(config, &target.context).map_err(laravel::Error::msg)?;
    let out_dir = Path::new(&target.platform_dir).join("generated");
    let emit = match target.engine.as_str() {
        "compose" => "compose",
        "native" => "rust",
        _ => "swiftui",
    };

    let runtime_path = target_runtime(root, target, runtime_path)?;
    if !target.api_url.is_empty() {
        console.line(format!("server: {}", target.api_url));
    }
    let mut cmd = Command::new(&compiler);
    with_ui_registry(&mut cmd, root);
    cmd.current_dir(root)
        .arg("native-build")
        .arg(&sources.views_dir)
        .arg(format!("--out={}", out_dir.to_string_lossy()))
        .arg(format!("--runtime={runtime_path}"))
        .arg(format!("--context={}", target.context))
        .arg(format!("--emit={emit}"));
    if root.join(&sources.css_dir).is_dir() {
        cmd.arg(format!("--css-dir={}", sources.css_dir));
    }
    if let Some(pkg) = package_opt {
        cmd.arg(format!("--package={pkg}"));
    }
    if emit == "rust" {
        cmd.arg(format!("--title={}", target.name));
    }
    console.step(format!(
        "rust-saoc native-build {} -> {} ({emit})",
        sources.views_dir,
        out_dir.to_string_lossy()
    ));
    run_checked(&mut cmd, "rust-saoc native-build")
}

fn collect_files_with_ext(dir: &Path, ext: &str) -> laravel::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if !dir.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some(ext) {
            files.push(p);
        }
    }
    files.sort();
    Ok(files)
}

/// xcodebuild's DerivedData, outside `build/`.
pub fn swift_kit_cache_dir(target: &ResolvedTarget, cache_key: &str, release: bool) -> PathBuf {
    let base = std::env::var("SAOLA_SWIFT_CACHE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("saola-swift-build"));
    let profile = if release { "release" } else { "debug" };
    base.join(format!("{}-{cache_key}-{profile}", target.app))
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    if dst.exists() {
        fs::remove_dir_all(dst)?;
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &to)?;
        } else if ty.is_symlink() {
            #[cfg(unix)]
            {
                let target = fs::read_link(entry.path())?;
                std::os::unix::fs::symlink(target, &to)?;
            }
            #[cfg(not(unix))]
            {
                fs::copy(entry.path(), &to)?;
            }
        } else {
            fs::copy(entry.path(), &to)?;
            if let Ok(meta) = entry.metadata() {
                let _ = fs::set_permissions(&to, meta.permissions());
            }
        }
    }
    Ok(())
}

fn copy_bundle_preserving_perms(src: &Path, dst: &Path) -> std::io::Result<()> {
    if dst.exists() {
        fs::remove_dir_all(dst)?;
    }
    #[cfg(unix)]
    {
        if let Ok(status) = Command::new("cp").arg("-R").arg(src).arg(dst).status()
            && status.success()
        {
            return Ok(());
        }
    }
    copy_dir_all(src, dst)
}

fn package_macos_dmg(
    app_dir: &Path,
    volume_name: &str,
    out_dmg: &Path,
    console: &mut Console,
) -> laravel::Result<PathBuf> {
    let app_name = app_dir
        .file_name()
        .ok_or_else(|| laravel::Error::msg("Invalid .app bundle path"))?;
    let staging = std::env::temp_dir().join(format!(
        "saola-dmg-{}-{}",
        app_name.to_string_lossy(),
        std::process::id()
    ));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    fs::create_dir_all(&staging)?;

    let res = (|| -> laravel::Result<()> {
        copy_bundle_preserving_perms(app_dir, &staging.join(app_name))?;
        #[cfg(unix)]
        {
            let link = staging.join("Applications");
            if link.exists() {
                let _ = fs::remove_file(&link);
            }
            std::os::unix::fs::symlink("/Applications", &link)?;
        }
        if out_dmg.exists() {
            fs::remove_file(out_dmg)?;
        }
        if let Some(parent) = out_dmg.parent() {
            fs::create_dir_all(parent)?;
        }
        console.step(format!("Packaging DMG {}", out_dmg.display()));
        run_checked(
            Command::new("hdiutil").args([
                "create",
                "-volname",
                volume_name,
                "-srcfolder",
                &staging.to_string_lossy(),
                "-ov",
                "-format",
                "UDZO",
                &out_dmg.to_string_lossy(),
            ]),
            "hdiutil create",
        )
    })();

    let _ = fs::remove_dir_all(&staging);
    res?;
    Ok(out_dmg.to_path_buf())
}

/// Cargo's target directory of the Tauri crate: a workspace or `.cargo/config.toml` may move it out of `src-tauri/`.
fn tauri_target_dir(crate_dir: &Path) -> PathBuf {
    let manifest = crate_dir.join("Cargo.toml");
    if manifest.is_file()
        && let Ok(meta) = run_capture(
            "cargo",
            &["metadata", "--format-version=1", "--no-deps", "--manifest-path", &manifest.to_string_lossy()],
            "cargo metadata",
        )
        && let Ok(meta) = serde_json::from_str::<Value>(&meta)
        && let Some(dir) = meta["target_directory"].as_str()
    {
        return PathBuf::from(dir);
    }
    crate_dir.join("target")
}

/// Collect built Tauri installers (`.dmg`, `.msi`, `.exe`, `.deb`, `.AppImage`, `.rpm`) and `.app`
/// bundles from `<platformDir>/src-tauri/target/release/bundle` into `build/[<app>/]<target>/`.
pub fn collect_tauri_bundles(
    root: &Path,
    config: &Value,
    target: &ResolvedTarget,
) -> laravel::Result<Vec<PathBuf>> {
    let bundle_root = tauri_target_dir(&root.join(&target.platform_dir).join("src-tauri")).join("release/bundle");
    if !bundle_root.is_dir() {
        return Ok(Vec::new());
    }
    let dest_dir = root.join(app_output_bucket(config, target, &target.target));
    fs::create_dir_all(&dest_dir)?;

    fn visit(dir: &Path, dest_dir: &Path, out: &mut Vec<PathBuf>) -> laravel::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let ty = entry.file_type()?;
            if ty.is_dir() {
                let is_app = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("app"));
                if is_app {
                    let dst = dest_dir.join(entry.file_name());
                    copy_bundle_preserving_perms(&path, &dst)?;
                    out.push(dst);
                } else {
                    visit(&path, dest_dir, out)?;
                }
            } else if ty.is_file() {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .unwrap_or_default();
                if matches!(
                    ext.as_str(),
                    "dmg" | "msi" | "exe" | "deb" | "appimage" | "rpm"
                ) {
                    let dst = dest_dir.join(entry.file_name());
                    fs::copy(&path, &dst)?;
                    if let Ok(meta) = fs::metadata(&path) {
                        let _ = fs::set_permissions(&dst, meta.permissions());
                    }
                    out.push(dst);
                }
            }
        }
        Ok(())
    }

    let mut copied = Vec::new();
    visit(&bundle_root, &dest_dir, &mut copied)?;
    copied.sort();
    Ok(copied)
}

fn build_compose_apk(
    root: &Path,
    config: &Value,
    target: &ResolvedTarget,
    release: bool,
    ui_libs: &[crate::ui_libs::UiLib],
    console: &mut Console,
) -> laravel::Result<Vec<PathBuf>> {
    let plat_dir = root.join(&target.platform_dir);
    // module Kotlin của thư viện component nằm tại chỗ trong crate; Gradle trỏ thẳng tới đó
    if !ui_libs.is_empty() || plat_dir.join(crate::ui_libs::SETTINGS_FRAGMENT).is_file() {
        for f in crate::ui_libs::wire_android(&plat_dir, ui_libs)? {
            console.step(format!("Hooked UI libraries into {}", f.display()));
        }
    }
    let gradle = find_gradle_bin(&plat_dir).ok_or_else(|| {
        laravel::Error::msg(
            "Gradle not found (`./gradlew`, `gradle` on PATH, or cached in ~/.gradle/wrapper/dists). Set SAOLA_GRADLE_BIN or run `gradle wrapper`.",
        )
    })?;
    let tasks: &[&str] = if release { &[":app:assembleRelease", ":app:bundleRelease"] } else { &[":app:assembleDebug"] };
    console.step(format!("Running Gradle {} in {}", tasks.join(" "), target.platform_dir));
    let mut cmd = Command::new(&gradle);
    cmd.current_dir(&plat_dir).arg("--no-daemon").args(tasks);
    if let Some(jh) = resolve_java_home() {
        cmd.env("JAVA_HOME", jh);
    }
    // `.env` lists the signing keys before they have a value, and an older `build.gradle.kts` takes an empty keystore for a path
    for key in crate::dist_env::ANDROID_SIGNING {
        if std::env::var_os(key).is_some_and(|value| value.to_string_lossy().trim().is_empty()) {
            cmd.env_remove(key);
        }
    }
    // settings.gradle.kts đọc SAOLA_NATIVE_DIR từ thư mục platforms/android: đường dẫn tương đối của dự án phải thành tuyệt đối
    if let Some(dir) = std::env::var_os("SAOLA_NATIVE_DIR").map(PathBuf::from).filter(|d| d.is_relative()) {
        cmd.env("SAOLA_NATIVE_DIR", fs::canonicalize(root.join(&dir)).unwrap_or(dir));
    }
    run_checked(&mut cmd, "gradle")?;

    let variant_dir = if release { "release" } else { "debug" };
    let apk_search = plat_dir.join("app/build/outputs/apk").join(variant_dir);
    let apks = collect_files_with_ext(&apk_search, "apk")?;
    let built_apk = apks.first().ok_or_else(|| {
        laravel::Error::msg(format!("APK not found in {}", apk_search.display()))
    })?;
    let exec_name = to_pascal_ident(&target.name);
    let out_dir = root.join(app_output_bucket(config, target, "android"));
    fs::create_dir_all(&out_dir)?;
    let out_apk = out_dir.join(format!("{exec_name}.apk"));
    fs::copy(built_apk, &out_apk)?;
    let mut artifacts = vec![out_apk];
    if release {
        if built_apk.to_string_lossy().ends_with("-unsigned.apk") {
            console.warn(format!(
                "Release is unsigned, and Google Play refuses it: fill in the SAOLA_ANDROID_* lines of `.env` (or {}/keystore.properties).",
                target.platform_dir
            ));
        }
        if let Some(aab) = collect_files_with_ext(&plat_dir.join("app/build/outputs/bundle/release"), "aab")?.first() {
            let out_aab = out_dir.join(format!("{exec_name}.aab"));
            fs::copy(aab, &out_aab)?;
            artifacts.push(out_aab);
        }
    }
    Ok(artifacts)
}

/// Scaffold missing platform configs and entrypoints for every configured target (never overwrites user edits).
#[command("saola:platform:init")]
async fn platform_init(
    /// Optional `<app>`, `<app>:<target>`, or target shorthand (`ios`, `android`, `desktop`).
    spec: Option<String>,
    /// Overwrite existing platform config files.
    #[arg(long)]
    force: bool,
    /// Preview files that would be created without writing them.
    #[arg(long)]
    dry_run: bool,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let root = Path::new(".");
    let (cfg, created_cfg) = if dry_run && !root.join(&config).exists() {
        (read_json_file(&config)?, false)
    } else {
        ensure_config_file(root, &config)?
    };
    if created_cfg {
        console.step(format!("Created `{config}` (default preset)."));
    }

    let targets = resolve_init_targets(&cfg, spec.as_deref()).map_err(laravel::Error::msg)?;

    if targets.is_empty() {
        return Err(laravel::Error::msg("No matching targets found in sao.config.json."));
    }

    let mut seen_dirs = BTreeSet::new();
    let mut created_total = Vec::new();
    let mut existing_total = Vec::new();
    let mut notes_total = Vec::new();
    for target in &targets {
        let key = format!("{}:{}", target.engine, target.platform_dir);
        if !seen_dirs.insert(key) {
            continue;
        }
        let r = scaffold_target(root, &cfg, target, force, dry_run).map_err(laravel::Error::msg)?;
        created_total.extend(r.created);
        existing_total.extend(r.existing);
        notes_total.extend(r.notes);
    }

    for path in &created_total {
        console.line(format!("  + {path}"));
    }
    for path in &existing_total {
        console.line(format!("  ✓ exists: {path}"));
    }
    for note in &notes_total {
        console.warn(note);
    }
    if !dry_run && crate::dist_env::scaffold(root)? {
        console.line("  + .env.production: put the address of your server there (SAOLA_DIST_API_URL) before a release");
    }
    console.success(if dry_run {
        format!("Dry run: {} file(s) would be created, {} kept.", created_total.len(), existing_total.len())
    } else {
        format!("Platform configs ready ({} created, {} kept).", created_total.len(), existing_total.len())
    });
    Ok(())
}

fn resolve_init_targets(cfg: &Value, spec: Option<&str>) -> Result<Vec<ResolvedTarget>, String> {
    // Preserve bare app names accepted by platform:init.
    match spec.map(str::trim) {
        Some(s) if !s.is_empty() && s != "all" && !s.contains(':') && !crate::config_cmd::KNOWN_TARGETS.contains(&s) =>
            resolve_build_targets(cfg, Some(&format!("{s}:all"))),
        other => resolve_build_targets(cfg, other),
    }
}

/// Resolve `all`, `<app>:all`, or a single target spec into ordered targets to build.
pub fn resolve_build_targets(cfg: &Value, spec: Option<&str>) -> Result<Vec<ResolvedTarget>, String> {
    let trimmed = spec.map(str::trim).filter(|s| !s.is_empty());
    match trimmed {
        None | Some("all") => {
            let all = resolve_all_apps(cfg)?;
            if all.is_empty() {
                return Err("No enabled targets found in sao.config.json.".into());
            }
            Ok(all)
        }
        Some(s) if s.ends_with(":all") => {
            let app = s.trim_end_matches(":all");
            let matched: Vec<ResolvedTarget> = resolve_all_apps(cfg)?
                .into_iter()
                .filter(|t| t.app == app)
                .collect();
            if matched.is_empty() {
                return Err(format!("No enabled targets found for app `{app}` in sao.config.json."));
            }
            Ok(matched)
        }
        Some(s) => Ok(vec![resolve_target_shorthand(cfg, s)?]),
    }
}

/// Check whether `engine` can be built on host OS (`std::env::consts::OS` values: `macos`, `linux`, `windows`).
pub fn host_can_build(engine: &str, os: &str) -> Result<(), String> {
    if engine == "swiftui" && os != "macos" {
        return Err("SwiftUI builds require macOS with Xcode".into());
    }
    Ok(())
}

/// App desktop native không biên dịch chéo: WinUI cần Windows, `linux` cần Linux.
/// `macos` và `desktop` build bằng máy hiện tại.
fn native_host(target: &str, os: &str) -> Result<(), String> {
    match target {
        "linux" | "windows" | "macos" if target != os => {
            Err(format!("Native `{target}` apps build on {target} only (use --codegen-only to just generate)"))
        }
        _ => Ok(()),
    }
}

/// `rust-saoc`, which every `saola:build` calls; the cache step before it keeps the installed binary.
const CI_COMPILER: &str = "      - run: cargo install saola-compiler --locked\n";
/// The Swift and Kotlin sources of saola-native are not in its crate.
const CI_NATIVE: &str = "      - uses: actions/checkout@v4\n        with:\n          repository: saolabs/saola-native\n          path: saola-native\n";

/// Render a cross-OS GitHub Actions release workflow (`.github/workflows/saola-release.yml`)
/// for every configured Tauri, Compose, and SwiftUI target.
pub fn render_ci_release_workflow(cfg: &Value) -> String {
    let targets = resolve_all_apps(cfg).unwrap_or_default();
    let tauri_specs: Vec<String> = targets
        .iter()
        .filter(|t| t.engine == "tauri")
        .map(|t| format!("{}:{}", t.app, t.target))
        .collect();
    let compose_specs: Vec<String> = targets
        .iter()
        .filter(|t| t.engine == "compose")
        .map(|t| format!("{}:{}", t.app, t.target))
        .collect();
    let swift_specs: Vec<(String, String)> = targets
        .iter()
        .filter(|t| t.engine == "swiftui")
        .map(|t| (format!("{}:{}", t.app, t.target), t.target.clone()))
        .collect();

    let mut yaml = String::from(
        "name: Saola Release Installers\n\non:\n  push:\n    tags:\n      - \"v*\"\n  workflow_dispatch:\n\njobs:\n",
    );

    if !tauri_specs.is_empty() {
        let build_steps: String = tauri_specs
            .iter()
            .map(|spec| format!("      - run: cargo run -- saola:build {spec} --release\n"))
            .collect();
        yaml.push_str(&format!(
            r#"  desktop:
    name: Desktop Installers (${{{{ matrix.os }}}})
    runs-on: ${{{{ matrix.os }}}}
    strategy:
      fail-fast: false
      matrix:
        os: [macos-latest, windows-latest, ubuntu-latest]
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: "22"
      - uses: dtolnay/rust-toolchain@stable
      - uses: swatinem/rust-cache@v2
{CI_COMPILER}      - name: Install Linux Tauri dependencies
        if: runner.os == 'Linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
      - run: npm ci
{build_steps}      - uses: actions/upload-artifact@v4
        with:
          name: desktop-${{{{ runner.os }}}}
          path: |
            build/**/desktop/*.dmg
            build/**/desktop/*.msi
            build/**/desktop/*.exe
            build/**/desktop/*.deb
            build/**/desktop/*.AppImage
            build/**/desktop/*.rpm
            build/desktop/*.dmg
            build/desktop/*.msi
            build/desktop/*.exe
            build/desktop/*.deb
            build/desktop/*.AppImage
            build/desktop/*.rpm
          if-no-files-found: ignore
"#
        ));
    }

    if !compose_specs.is_empty() {
        let build_steps: String = compose_specs
            .iter()
            .map(|spec| format!("      - run: cargo run -- saola:build {spec} --release\n"))
            .collect();
        yaml.push_str(&format!(
            r#"  android:
    name: Android APK
    runs-on: ubuntu-latest
    # Ký release: secrets ANDROID_KEYSTORE_BASE64 (base64 của tệp .jks), ANDROID_STORE_PASSWORD, ANDROID_KEY_ALIAS, ANDROID_KEY_PASSWORD
    env:
      SAOLA_NATIVE_DIR: ${{{{ github.workspace }}}}/saola-native
      SAOLA_ANDROID_STORE_PASSWORD: ${{{{ secrets.ANDROID_STORE_PASSWORD }}}}
      SAOLA_ANDROID_KEY_ALIAS: ${{{{ secrets.ANDROID_KEY_ALIAS }}}}
      SAOLA_ANDROID_KEY_PASSWORD: ${{{{ secrets.ANDROID_KEY_PASSWORD }}}}
    steps:
      - uses: actions/checkout@v4
{CI_NATIVE}      - uses: actions/setup-java@v4
        with:
          distribution: temurin
          java-version: "21"
      - uses: android-actions/setup-android@v3
      - name: Restore the signing keystore
        env:
          ANDROID_KEYSTORE_BASE64: ${{{{ secrets.ANDROID_KEYSTORE_BASE64 }}}}
        run: |
          if [ -n "$ANDROID_KEYSTORE_BASE64" ]; then
            echo "$ANDROID_KEYSTORE_BASE64" | base64 -d > "$RUNNER_TEMP/release.jks"
            echo "SAOLA_ANDROID_KEYSTORE=$RUNNER_TEMP/release.jks" >> "$GITHUB_ENV"
          fi
      - uses: dtolnay/rust-toolchain@stable
      - uses: swatinem/rust-cache@v2
{CI_COMPILER}{build_steps}      - uses: actions/upload-artifact@v4
        with:
          name: android-apk
          path: |
            build/**/android/*.apk
            build/**/android/*.aab
            build/android/*.apk
            build/android/*.aab
          if-no-files-found: ignore
"#
        ));
    }

    if !swift_specs.is_empty() {
        let build_steps: String = swift_specs
            .iter()
            .map(|(spec, tgt)| {
                if tgt == "macos" {
                    format!("      - run: cargo run -- saola:build {spec} --release\n")
                } else {
                    format!("      - run: cargo run -- saola:build {spec} --platform macos --release\n")
                }
            })
            .collect();
        yaml.push_str(&format!(
            r#"  macos-native:
    name: macOS SwiftUI DMG
    runs-on: macos-latest
    env:
      SAOLA_NATIVE_DIR: ${{{{ github.workspace }}}}/saola-native
    steps:
      - uses: actions/checkout@v4
{CI_NATIVE}      - uses: dtolnay/rust-toolchain@stable
      - uses: swatinem/rust-cache@v2
{CI_COMPILER}{build_steps}      - uses: actions/upload-artifact@v4
        with:
          name: macos-swiftui-dmg
          path: |
            build/**/macos/*.dmg
            build/macos/*.dmg
          if-no-files-found: ignore
"#
        ));
    }

    yaml
}

/// Auto-scaffold missing configs, export runtime routes, compile views, and build native/dist installers.
#[command("saola:build")]
#[allow(clippy::too_many_arguments)]
async fn saola_build(
    /// Target (`all`, `ios`, `android`, `desktop`, `web`, `<app>:all`, or `<app>:<target>`). Defaults to `all`.
    spec: Option<String>,
    /// Override host flavor for SwiftUI (`ios` simulator or `macos` desktop).
    #[arg(long)]
    platform: Option<String>,
    /// Build iOS SwiftUI target for physical device (`iphoneos` SDK) and package `.ipa`.
    #[arg(long)]
    device: bool,
    /// Skip installer packaging (`.dmg` / `.ipa`) when producing native Apple `.app` bundles.
    #[arg(long)]
    no_installer: bool,
    /// Only export runtime and emit generated views/dist without native binary packaging.
    #[arg(long)]
    codegen_only: bool,
    /// Reuse existing runtime JSON instead of exporting routes in-process.
    #[arg(long)]
    skip_export: bool,
    /// Build optimized release artifact when supported.
    #[arg(long)]
    release: bool,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let root = Path::new(".");
    let (mut cfg, created_cfg) = ensure_config_file(root, &config)?;
    if created_cfg {
        console.step(format!("Created `{config}` (default preset)."));
    }
    let dist_env = crate::dist_env::load(root, if release { "production" } else { "app" }).map_err(laravel::Error::msg)?;
    crate::dist_env::expand_api_urls(&mut cfg, &dist_env);

    let targets = resolve_build_targets(&cfg, spec.as_deref()).map_err(laravel::Error::msg)?;
    if release && let Some(target) = targets.iter().find(|t| t.engine != "ssr" && crate::dist_env::is_local(&t.api_url)) {
        crate::dist_env::scaffold(root)?;
        return Err(laravel::Error::msg(crate::dist_env::missing_server(&format!("{}:{}", target.app, target.target), &target.api_url)));
    }
    let multi = targets.len() > 1;
    let mut built: Vec<(String, Vec<String>)> = Vec::new();
    let mut skipped: Vec<(String, String)> = Vec::new();

    let runtime_path = cfg
        .get("paths")
        .and_then(|p| p.get("runtime"))
        .and_then(Value::as_str)
        .unwrap_or("storage/saola/dist-runtime.json")
        .to_owned();

    if !skip_export {
        #[cfg(feature = "page")]
        {
            let exported = crate::page::write_dist_runtime(&[], &runtime_path).await?;
            console.step(format!("Exported {} to `{runtime_path}`.", exported.join(", ")));
        }
        #[cfg(not(feature = "page"))]
        if !root.join(&runtime_path).is_file() {
            return Err(laravel::Error::msg(format!(
                "`page` feature is disabled and `{runtime_path}` does not exist; enable `saola-kit/page` or pass --skip-export after exporting runtime."
            )));
        }
    }

    // thư viện component (`@use saolaui::…`): tìm qua cargo metadata, ghi storage/saola/ui-libraries.json cho rust-saoc
    let ui_libs = match crate::ui_libs::prepare(root, &cfg) {
        Ok((libs, _)) => {
            for l in &libs {
                console.step(format!("UI library `{}` = {} {} ({})", l.name, l.crate_name, l.version, l.root.display()));
            }
            libs
        }
        Err(e) => {
            console.warn(format!("UI libraries not resolved ({e}); views using `@use <lib>::…` will fail to compile."));
            Vec::new()
        }
    };

    let mut failures = Vec::new();
    for target in &targets {
        let app_spec = format!("{}:{}", target.app, target.target);
        let os = std::env::consts::OS;
        let checked = host_can_build(&target.engine, os).and_then(|()| {
            if codegen_only || target.engine != "native" { Ok(()) } else { native_host(&target.target, os) }
        });
        if let Err(reason) = checked {
            if multi {
                console.warn(format!("Skipping `{app_spec}`: {reason}"));
                skipped.push((app_spec, reason));
                continue;
            }
            return Err(laravel::Error::msg(reason));
        }

        let result = (|| -> laravel::Result<Vec<String>> {
            let report = scaffold_target(root, &cfg, target, false, false).map_err(laravel::Error::msg)?;
            for path in &report.created {
                console.line(format!("  + auto-created {path}"));
            }
            for note in &report.notes {
                console.warn(note);
            }

            let mut artifacts = Vec::new();
            match target.engine.as_str() {
                "swiftui" => {
                    let swift_plat = if !multi {
                        platform
                            .as_deref()
                            .unwrap_or(if target.target == "macos" { "macos" } else { "ios" })
                    } else if target.target == "macos" {
                        "macos"
                    } else {
                        "ios"
                    };
                    run_rust_saoc_native(root, &cfg, target, &runtime_path, None, console)?;
                    let plat_dir = root.join(&target.platform_dir);
                    let native = find_saola_native_dir(root).ok_or_else(|| {
                        laravel::Error::msg("`saola-native/swift` not found. Set SAOLA_NATIVE_DIR or place saola-native beside your project.")
                    })?;
                    crate::xcode::sync_packages(&plat_dir, &native, &ui_libs)?;
                    if codegen_only {
                        artifacts.push(format!("{}/generated", target.platform_dir));
                    } else {
                        let macos = swift_plat == "macos";
                        let bucket = if macos { "macos" } else { "ios" };
                        let out_dir = root.join(app_output_bucket(&cfg, target, bucket));
                        let cache = if macos { "macos" } else if device { "ios-device" } else { "ios-sim" };
                        let derived = swift_kit_cache_dir(target, cache, release);
                        let built = crate::xcode::build(&plat_dir, &out_dir, &derived, macos, device, release, !no_installer, console)?;
                        artifacts.extend(built.iter().map(|p| p.to_string_lossy().into_owned()));
                        if macos && !no_installer {
                            let app_path = &built[0];
                            let dmg_path = app_path.with_extension("dmg");
                            let built_dmg = package_macos_dmg(app_path, &target.name, &dmg_path, console)?;
                            artifacts.push(built_dmg.to_string_lossy().into_owned());
                        }
                    }
                }
                "native" => {
                    run_rust_saoc_native(root, &cfg, target, &runtime_path, Some(&target.id), console)?;
                    if codegen_only {
                        artifacts.push(format!("{}/generated", target.platform_dir));
                    } else {
                        let bin = build_native_app(root, &cfg, target, release, console)?;
                        artifacts.push(bin.to_string_lossy().into_owned());
                    }
                }
                "compose" => {
                    let gradle_app = root.join(&target.platform_dir).join("app/build.gradle.kts");
                    let ns = read_gradle_namespace(&gradle_app)
                        .unwrap_or_else(|| bundle_id_to_package(&target.id));
                    let gen_pkg = format!("{ns}.generated");
                    run_rust_saoc_native(root, &cfg, target, &runtime_path, Some(&gen_pkg), console)?;
                    if codegen_only {
                        artifacts.push(format!("{}/generated", target.platform_dir));
                    } else {
                        let built = build_compose_apk(root, &cfg, target, release, &ui_libs, console)?;
                        artifacts.extend(built.iter().map(|p| p.to_string_lossy().into_owned()));
                    }
                }
                "tauri" => {
                    let mode = if release { "production" } else { "app" };
                    sao_dist(root, &app_spec, mode, &config, console)?;
                    if codegen_only {
                        artifacts.push(format!("{}/{}", target.out_dir, target.context));
                    } else {
                        let plat_dir = root.join(&target.platform_dir);
                        // Pin `frontendDist` to what sao-dist just wrote: a stale value in the user's file
                        // would silently package an old page.
                        let dist = relative_path(
                            &Path::new(&target.platform_dir).join("src-tauri"),
                            &Path::new(&target.out_dir).join(&target.context),
                        );
                        let conf = fs::read_to_string(plat_dir.join("src-tauri/tauri.conf.json")).unwrap_or_default();
                        if let Ok(conf) = serde_json::from_str::<Value>(&conf)
                            && conf["build"]["frontendDist"].as_str().is_some_and(|cur| cur != dist)
                        {
                            console.step(format!(
                                "warning: {}/src-tauri/tauri.conf.json has a stale build.frontendDist; building with `{dist}`. Update the file so `tauri build` by hand matches.",
                                target.platform_dir
                            ));
                        }
                        let pin = serde_json::json!({"build": {"frontendDist": dist}}).to_string();
                        console.step(format!("npx tauri build in {}", target.platform_dir));
                        run_checked(
                            command_for("npx").current_dir(&plat_dir).args(["tauri", "build", "--config", &pin]),
                            "npx tauri build",
                        )?;
                        let collected = collect_tauri_bundles(root, &cfg, target)?;
                        if collected.is_empty() {
                            artifacts.push(format!("{}/src-tauri/target/release/bundle", target.platform_dir));
                        } else {
                            for p in collected {
                                artifacts.push(p.to_string_lossy().into_owned());
                            }
                        }
                    }
                }
                "electron" => {
                    let mode = if release { "production" } else { "app" };
                    sao_dist(root, &app_spec, mode, &config, console)?;
                    let plat_dir = root.join(&target.platform_dir);
                    if release && !codegen_only && plat_dir.join("node_modules").is_dir() {
                        console.step(format!("npm run dist in {}", target.platform_dir));
                        run_checked(command_for("npm").current_dir(&plat_dir).args(["run", "dist"]), "npm run dist")?;
                        artifacts.push(app_output_bucket(&cfg, target, "electron"));
                    } else {
                        if release && !codegen_only {
                            console.warn(format!("No installers: run `npm install` in {} first.", target.platform_dir));
                        }
                        artifacts.push(format!("{}/{} (entry: {}/main.mjs)", target.out_dir, target.context, target.platform_dir));
                    }
                }
                // Server-rendered by this app: Jinja templates in resources/views, and what the pages load, in public/build.
                "ssr" if bundles_with_vite(root, &cfg, &target.context) => {
                    npx_saola(root, &["sao-compile"], &Default::default(), console)?;
                    console.step("npm run build");
                    run_checked(command_for("npm").current_dir(root).args(["run", "build"]), "npm run build")?;
                    artifacts.push("public/build".to_owned());
                }
                // The same without a Vite entry of its own: assets in public/saola.
                "ssr" => {
                    let mut args = vec!["sao-web", target.context.as_str()];
                    if !release {
                        args.push("--dev");
                    }
                    npx_saola(root, &args, &Default::default(), console)?;
                    artifacts.push(format!("public/saola/{}", target.context));
                }
                "spa" => {
                    let mode = if release { "production" } else { "development" };
                    sao_dist(root, &app_spec, mode, &config, console)?;
                    artifacts.push(format!("{}/{}", target.out_dir, target.context));
                }
                other => {
                    return Err(laravel::Error::msg(format!("Unsupported engine `{other}`")));
                }
            }
            Ok(artifacts)
        })();
        let artifacts = match result {
            Ok(files) => files,
            Err(error) if multi => {
                console.warn(format!("{app_spec}: {error}"));
                failures.push(format!("{app_spec}: {error}"));
                continue;
            }
            Err(error) => return Err(error),
        };
        if !multi {
            console.success(format!("Built {}", artifacts.join(", ")));
        }
        built.push((app_spec, artifacts));
    }

    if multi {
        console.line("");
        console.step("Build summary:");
        for (spec_name, files) in &built {
            console.line(format!("  ✓ {spec_name} -> {}", files.join(", ")));
        }
        for (spec_name, reason) in &skipped {
            console.line(format!("  - {spec_name} (skipped: {reason})"));
        }
        if !failures.is_empty() {
            return Err(laravel::Error::msg(format!(
                "Built {}, skipped {}, failed {}:\n{}", built.len(), skipped.len(), failures.len(), failures.join("\n")
            )));
        }
        console.success(format!(
            "Built {} target(s){}.",
            built.len(),
            if skipped.is_empty() { String::new() } else { format!(", skipped {}", skipped.len()) }
        ));
    }
    Ok(())
}

/// Generate a cross-platform GitHub Actions release workflow building desktop & mobile installers.
#[command("saola:ci:init")]
async fn ci_init(
    /// Overwrite existing workflow file.
    #[arg(long)]
    force: bool,
    /// Preview workflow without writing files.
    #[arg(long)]
    dry_run: bool,
    /// Output workflow path.
    #[arg(long, default_value = ".github/workflows/saola-release.yml")]
    out: String,
    /// Path to sao.config.json.
    #[arg(long, default_value = "sao.config.json")]
    config: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let root = Path::new(".");
    let (cfg, created_cfg) = if dry_run && !root.join(&config).exists() {
        (read_json_file(&config)?, false)
    } else {
        ensure_config_file(root, &config)?
    };
    if created_cfg {
        console.step(format!("Created `{config}` (default preset)."));
    }

    let yaml = render_ci_release_workflow(&cfg);
    let mut report = ScaffoldReport::default();
    write_if_missing(root, &out, &yaml, force, dry_run, &mut report)?;
    for path in &report.created {
        console.line(format!("  + {path}"));
    }
    for path in &report.existing {
        console.line(format!("  ✓ exists: {path} (kept; pass --force to overwrite)"));
    }
    console.success(if dry_run {
        format!("Dry run: `{out}` ({} line(s)).", yaml.lines().count())
    } else {
        format!("CI release workflow ready at `{out}`.")
    });
    Ok(())
}

#[allow(dead_code)]
fn _keep_write_json_used(path: &str, value: &Value) -> laravel::Result<()> {
    write_json_file(path, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_cmd::{add_app_config, add_context_config, init_config};
    use serde_json::json;

    fn tmp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("saola-platform-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn npm_and_npx_are_cmd_files_on_windows_only() {
        assert_eq!(["npm", "npx", "cargo"].map(|p| program_file(p, true)), ["npm.cmd", "npx.cmd", "cargo"]);
        assert_eq!(["npm", "npx", "cargo"].map(|p| program_file(p, false)), ["npm", "npx", "cargo"]);
        assert_eq!(command_for("npx").get_program(), if cfg!(windows) { "npx.cmd" } else { "npx" });
    }

    #[test]
    fn web_is_bundled_by_vite_only_with_an_entry_and_server_views() {
        let root = std::env::temp_dir().join(format!("saola-bundle-{}", std::process::id()));
        fs::create_dir_all(root.join("resources/js")).unwrap();
        let cfg = serde_json::json!({"serverViews": {"contexts": {"web": ["resources/saola/web/views"]}}});
        assert!(!bundles_with_vite(&root, &cfg, "web"));
        fs::write(root.join("resources/js/web.ts"), "").unwrap();
        assert!(bundles_with_vite(&root, &cfg, "web"));
        assert!(!bundles_with_vite(&root, &cfg, "admin") && !bundles_with_vite(&root, &serde_json::json!({}), "web"));
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn native_builds_use_the_api_url_of_the_target() {
        let root = tmp_root("api-url");
        let export = r#"{"app":{"routes":[],"href":{"links":{},"primary":"http://localhost:8000"}}}"#;
        fs::write(root.join("runtime.json"), export).unwrap();
        let cfg = json!({
            "defaults": {"apiUrl": "https://api.example.com/"},
            "contexts": {"app": {}},
            "apps": {"main": {"id": "com.acme.app", "context": "app", "targets": {
                "ios": {"engine": "swiftui"},
                "android": {"engine": "compose", "apiUrl": "https://android.example.com"}
            }}}
        });
        for (spec, url) in [("main:ios", "https://api.example.com"), ("main:android", "https://android.example.com")] {
            let target = resolve_build_targets(&cfg, Some(spec)).unwrap().remove(0);
            let path = target_runtime(&root, &target, "runtime.json").unwrap();
            let got: Value = serde_json::from_str(&fs::read_to_string(root.join(path)).unwrap()).unwrap();
            assert_eq!(got["app"]["href"]["primary"], url);
        }
        // the export itself stays as written, and is used when no `apiUrl` is set
        assert_eq!(fs::read_to_string(root.join("runtime.json")).unwrap(), export);
        let mut target = resolve_build_targets(&cfg, Some("main:ios")).unwrap().remove(0);
        target.api_url.clear();
        assert_eq!(target_runtime(&root, &target, "runtime.json").unwrap(), "runtime.json");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn compiler_source_next_to_app_refuses_path_fallback() {
        // <tmp>/saola-compiler (mã nguồn, chưa build) cạnh <tmp>/app: không được lấy rust-saoc trên PATH
        let base = tmp_root("compiler-src");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(base.join("saola-compiler")).unwrap();
        fs::write(base.join("saola-compiler/Cargo.toml"), "[package]\nname = \"saola-compiler\"\n").unwrap();
        assert_eq!(compiler_source(&app), Some(app.join("../saola-compiler")));
        assert_eq!(find_compiler(&app), None);
        assert!(compiler_missing(&app).to_string().contains("cargo build --bin rust-saoc"));
        // một bản build cạnh mã nguồn thì được dùng
        let bin = base.join("saola-compiler/target/debug/rust-saoc");
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&bin, "#!/bin/sh\necho 'usage: rust-saoc native-build --out <dir>' >&2\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(find_compiler(&app), Some(app.join("../saola-compiler/target/debug/rust-saoc")));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn desktop_native_target_resolves_and_scaffolds() {
        let mut cfg = init_config(json!({}), "default", Some("Saola Todo"), Some("org.saolabs.example.todo"), None, false).unwrap();
        cfg["apps"]["main"]["targets"]["linux"] = json!({ "engine": "native" });
        let target = resolve_target_shorthand(&cfg, "linux").unwrap();
        assert_eq!(target.platform_dir, "platforms/desktop-native");
        assert_eq!(target.out_dir, "platforms/desktop-native/generated");
        let manifest = native_cargo_toml("Saola Todo", "version = \"0.4\"");
        assert!(manifest.contains("name = \"saola-todo-desktop\"") && manifest.contains("saola-native = { version = \"0.4\", default-features = false, features = [\"desktop\"] }\n"));
        assert!(native_host("linux", "macos").is_err());
        assert!(native_host("desktop", "macos").is_ok());

        cfg["apps"]["main"]["targets"]["ios"] = json!({ "engine": "native" });
        assert!(resolve_target_shorthand(&cfg, "ios").is_err());
    }

    #[test]
    fn scaffolds_swiftui_ios_and_macos_without_overwriting_user_edits() {
        let root = tmp_root("swiftui");
        let cfg = init_config(json!({}), "split-mobile", Some("Saola Todo"), Some("org.saolabs.example.todo"), None, false).unwrap();
        let mut cfg = add_app_config(cfg, "main", Some("Saola Todo"), Some("org.saolabs.example.todo"), Some("app"), None, None, None, None, Some("mobile"), Some("mobile"), None, None, None, true).unwrap();
        cfg["apps"]["main"]["targets"]["ios"] = json!({ "context": "mobile", "engine": "swiftui" });
        let target = resolve_target_shorthand(&cfg, "ios").unwrap();

        let first = scaffold_target(&root, &cfg, &target, false, false).unwrap();
        assert!(first.created.contains(&"platforms/apple/Info.plist".to_owned()));
        assert!(first.created.contains(&"platforms/apple/Info.macos.plist".to_owned()));
        assert!(first.created.contains(&"platforms/apple/SaolaNativeApp.swift".to_owned()));
        assert!(first.created.contains(&"platforms/apple/AppIcon.icns".to_owned()));
        assert!(first.created.contains(&"platforms/apple/AppIcon.png".to_owned()));
        assert!(root.join("resources/saola/mobile/views").is_dir());
        assert!(root.join("platforms/apple/generated").is_dir());

        let ios_plist = fs::read_to_string(root.join("platforms/apple/Info.plist")).unwrap();
        assert!(ios_plist.contains("<key>UILaunchScreen</key>"));
        assert!(ios_plist.contains("<key>UIApplicationSceneManifest</key>"));
        assert!(ios_plist.contains("<string>$(PRODUCT_BUNDLE_IDENTIFIER)</string>"));
        assert!(!ios_plist.contains("iPhoneSimulator"), "a pinned platform breaks device archives");
        let xcconfig = fs::read_to_string(root.join("platforms/apple/Config.xcconfig")).unwrap();
        assert!(xcconfig.contains("PRODUCT_BUNDLE_IDENTIFIER = org.saolabs.example.todo"));
        assert_eq!(crate::xcode::product_name(&root.join("platforms/apple")).as_deref(), Some("SaolaTodo"));
        let project = fs::read_to_string(root.join("platforms/apple/SaolaTodo.xcodeproj/project.pbxproj")).unwrap();
        assert!(project.contains("PBXFileSystemSynchronizedRootGroup") && !project.contains("{{"), "{project}");
        assert!(root.join("platforms/apple/SaolaTodo.xcodeproj/xcshareddata/xcschemes/SaolaTodo.xcscheme").is_file());

        let app_swift = fs::read_to_string(root.join("platforms/apple/SaolaNativeApp.swift")).unwrap();
        assert!(app_swift.contains("struct SaolaTodoMain: App"));
        assert!(!swift_app_entry("Saola").contains("struct SaolaApp:"), "must not shadow the runtime's SaolaApp");

        // User edits Info.plist -> second run never overwrites it
        fs::write(root.join("platforms/apple/Info.plist"), "<custom-plist/>").unwrap();
        let second = scaffold_target(&root, &cfg, &target, false, false).unwrap();
        assert!(second.created.is_empty());
        assert!(second.existing.contains(&"platforms/apple/Info.plist".to_owned()));
        assert_eq!(fs::read_to_string(root.join("platforms/apple/Info.plist")).unwrap(), "<custom-plist/>");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scaffolds_compose_android_and_preserves_custom_namespace() {
        let root = tmp_root("compose");
        fs::create_dir_all(root.join("../saola-native/kotlin/saolanative")).ok();
        let mut cfg = init_config(json!({}), "split-mobile", Some("Saola Todo"), Some("org.saolabs.example.todo"), None, false).unwrap();
        cfg["apps"]["main"]["targets"]["android"] = json!({ "context": "mobile", "engine": "compose" });
        let target = resolve_target_shorthand(&cfg, "android").unwrap();

        let rep = scaffold_target(&root, &cfg, &target, false, false).unwrap();
        assert!(rep.created.contains(&"platforms/android/settings.gradle.kts".to_owned()));
        assert!(rep.created.contains(&"platforms/android/app/build.gradle.kts".to_owned()));
        assert!(rep.created.contains(&"platforms/android/app/src/main/AndroidManifest.xml".to_owned()));
        assert!(rep.created.contains(&"platforms/android/app/src/main/kotlin/org/saolabs/example/todo/SaolaNativeActivity.kt".to_owned()));
        assert!(rep.created.contains(&"platforms/android/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml".to_owned()));
        assert!(rep.created.contains(&"platforms/android/app/src/main/res/drawable-xxxhdpi/ic_launcher_foreground.png".to_owned()));

        let manifest = fs::read_to_string(root.join("platforms/android/app/src/main/AndroidManifest.xml")).unwrap();
        assert!(manifest.contains(r#"android:scheme="saolatodo""#) && manifest.contains(r#"launchMode="singleTask""#), "the app scheme brings third-party sign-in back");
        assert!(root.join("platforms/android/gradlew").is_file());
        assert!(root.join("platforms/android/gradle/wrapper/gradle-wrapper.jar").is_file());
        let ignore = fs::read_to_string(root.join("platforms/android/.gitignore")).unwrap();
        assert!(ignore.contains("keystore.properties") && ignore.contains("*.jks"), "secrets must not be committable");

        // Custom namespace in user-edited build.gradle.kts is respected
        let gradle = root.join("platforms/android/app/build.gradle.kts");
        let updated = fs::read_to_string(&gradle)
            .unwrap()
            .replace("namespace = \"org.saolabs.example.todo\"", "namespace = \"dev.saola.example\"");
        fs::write(&gradle, updated).unwrap();
        assert_eq!(read_gradle_namespace(&gradle).as_deref(), Some("dev.saola.example"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn electron_scaffold_is_a_packageable_npm_project() {
        let root = tmp_root("electron");
        let cfg = init_config(json!({}), "default", Some("Saola Todo"), Some("org.saolabs.todo"), None, false).unwrap();
        let mut target = resolve_target_shorthand(&cfg, "desktop").unwrap();
        target.engine = "electron".into();
        target.platform_dir = "platforms/electron".into();
        scaffold_target(&root, &cfg, &target, false, false).unwrap();
        let package: Value = serde_json::from_str(&fs::read_to_string(root.join("platforms/electron/package.json")).unwrap()).unwrap();
        assert_eq!(package["build"]["appId"], "org.saolabs.todo");
        assert_eq!(package["build"]["extraResources"][0]["to"], "dist");
        assert!(fs::read_to_string(root.join("platforms/electron/main.mjs")).unwrap().contains("app.isPackaged"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn android_scaffold_already_applies_ui_library_fragments() {
        // mẫu mới có sẵn dòng apply: saola:build không phải thêm lần nữa
        assert!(android_settings_gradle("Demo", "../saolanative").contains(crate::ui_libs::SETTINGS_APPLY));
        assert!(android_app_build_gradle("a.b", "a.b").contains(crate::ui_libs::APP_APPLY));
    }

    #[test]
    fn auto_creates_sao_config_when_missing() {
        let root = tmp_root("nocfg");
        fs::write(root.join("Cargo.toml"), "[package]\nname = \"my-shop\"\nversion = \"0.1.0\"\n").unwrap();
        let (cfg, created) = ensure_config_file(&root, "sao.config.json").unwrap();
        assert!(created);
        assert!(root.join("sao.config.json").is_file());
        let desktop = resolve_target_shorthand(&cfg, "desktop").unwrap();
        assert_eq!(desktop.name, "My Shop");
        assert_eq!(desktop.id, "com.example.myshop");
        assert_eq!(desktop.engine, "tauri");

        let (_cfg2, created2) = ensure_config_file(&root, "sao.config.json").unwrap();
        assert!(!created2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn multi_app_relative_paths_for_saolanative_and_tauri_dist() {
        let root = tmp_root("multi");
        let mut cfg = init_config(json!({}), "multi-app", Some("Acme"), Some("com.acme"), None, false).unwrap();
        cfg["apps"]["admin"]["targets"]["android"] = json!({ "context": "admin_mobile", "engine": "compose" });
        let admin_android = resolve_target_shorthand(&cfg, "admin:android").unwrap();
        assert_eq!(admin_android.platform_dir, "platforms/admin/android");

        let _ = scaffold_target(&root, &cfg, &admin_android, false, false).unwrap();
        let settings = fs::read_to_string(root.join("platforms/admin/android/settings.gradle.kts")).unwrap();
        let sibling_native = root.join("../saola-native/kotlin/saolanative");
        if sibling_native.is_dir() {
            assert!(settings.contains("saola-native/kotlin/saolanative"), "{settings}");
        } else {
            assert!(settings.contains("../../../../saola-native/kotlin/saolanative"), "{settings}");
        }

        let admin_desktop = resolve_target_shorthand(&cfg, "admin:desktop").unwrap();
        let tauri_conf = root.join(&admin_desktop.platform_dir).join("src-tauri/tauri.conf.json");
        fs::create_dir_all(tauri_conf.parent().unwrap()).unwrap();
        fs::write(&tauri_conf, r#"{"productName":"app","identifier":"com.tauri.dev","build":{"frontendDist":"../dist"}}"#).unwrap();
        assert!(sync_tauri_config(&root, &admin_desktop, true).unwrap());
        let synced = fs::read_to_string(&tauri_conf).unwrap();
        assert!(synced.contains("\"identifier\": \"com.acme.admin\""), "{synced}");
        assert!(synced.contains("\"frontendDist\": \"../../../../build/admin/tauri/admin\""), "{synced}");
        let synced: Value = serde_json::from_str(&synced).unwrap();
        assert_eq!(synced["plugins"]["deep-link"]["desktop"]["schemes"], json!([url_scheme(&admin_desktop.name)]));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn android_finds_an_absolute_saola_native_from_a_relative_project_root() {
        let cwd = std::env::current_dir().unwrap();
        let native = "../../../saola-native/kotlin/saolanative";
        assert_eq!(relative_path(Path::new("./platforms/android"), &cwd.join("../saola-native/kotlin/saolanative")), native);
        assert_eq!(relative_path(&cwd.join("platforms/android"), Path::new("../saola-native/kotlin/saolanative")), native);

        // the commands run with root "."; `saola-native` comes from an absolute `path` in Cargo.toml (or SAOLA_NATIVE_DIR)
        let base = tmp_root("mixed-paths");
        let root = PathBuf::from(relative_path(&cwd, &base)).join("a/b/app");
        let native = base.join("vendor/saola-native");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(native.join("kotlin/saolanative")).unwrap();
        fs::write(root.join("Cargo.toml"), format!("saola-native = {{ path = \"{}\" }}", native.display())).unwrap();
        let mut cfg = init_config(json!({}), "split-mobile", Some("Todo"), Some("org.test.todo"), None, false).unwrap();
        cfg["apps"]["main"]["targets"]["android"] = json!({ "context": "mobile", "engine": "compose" });
        let target = resolve_target_shorthand(&cfg, "android").unwrap();
        scaffold_target(&root, &cfg, &target, false, false).unwrap();

        let plat = base.join("a/b/app/platforms/android");
        let settings = fs::read_to_string(plat.join("settings.gradle.kts")).unwrap();
        let dir = settings.split("file(\"").find(|s| s.starts_with("..")).and_then(|s| s.split('"').next()).unwrap();
        assert!(plat.join(dir).is_dir(), "{settings}");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn resolves_shorthand_targets_and_context_css_dirs() {
        let mut cfg = init_config(json!({}), "split-mobile", Some("Todo"), Some("org.test.todo"), None, false).unwrap();
        cfg = add_context_config(cfg, "web", None, None, Some("theme"), Some("default"), None, None, None, true).unwrap();
        let web_paths = resolve_context_paths(&cfg, "web").unwrap();
        assert_eq!(web_paths.views_dir, "resources/saola/web/themes/default/views");
        assert_eq!(web_paths.css_dir, "resources/saola/web/themes/default/assets/css");

        let mob_paths = resolve_context_paths(&cfg, "mobile").unwrap();
        assert_eq!(mob_paths.views_dir, "resources/saola/mobile/views");
        assert_eq!(mob_paths.css_dir, "resources/saola/mobile/assets/css");
    }

    #[test]
    fn swift_kit_cache_dir_lives_outside_build_and_separates_flavors() {
        let cfg = init_config(json!({}), "split-mobile", Some("Todo"), Some("org.test.todo"), None, false).unwrap();
        let target = resolve_target_shorthand(&cfg, "ios").unwrap();
        let mac_dbg = swift_kit_cache_dir(&target, "macos", false);
        let sim_dbg = swift_kit_cache_dir(&target, "ios-sim", false);
        let dev_rel = swift_kit_cache_dir(&target, "ios-device", true);
        assert!(!mac_dbg.to_string_lossy().contains("/build/"));
        assert_ne!(mac_dbg, sim_dbg);
        assert_ne!(sim_dbg, dev_rel);
        assert!(dev_rel.to_string_lossy().ends_with("main-ios-device-release"));
    }

    #[test]
    fn collect_tauri_bundles_copies_installers_and_app_bundle() {
        let root = tmp_root("tauri-bundles");
        let cfg = init_config(json!({}), "default", Some("Todo"), Some("org.test.todo"), None, false).unwrap();
        let desktop = resolve_target_shorthand(&cfg, "desktop").unwrap();
        let bundle = root.join(&desktop.platform_dir).join("src-tauri/target/release/bundle");
        for sub in ["dmg", "msi", "nsis", "deb", "appimage", "rpm"] {
            fs::create_dir_all(bundle.join(sub)).unwrap();
        }
        fs::create_dir_all(bundle.join("macos/Saola Todo.app/Contents/MacOS")).unwrap();
        fs::write(bundle.join("macos/Saola Todo.app/Contents/MacOS/Saola Todo"), b"bin").unwrap();
        fs::write(bundle.join("dmg/Saola Todo_0.1.0_aarch64.dmg"), b"dmg").unwrap();
        fs::write(bundle.join("msi/Saola Todo_0.1.0_x64.msi"), b"msi").unwrap();
        fs::write(bundle.join("nsis/Saola Todo_0.1.0_x64-setup.exe"), b"exe").unwrap();
        fs::write(bundle.join("deb/saola-todo_0.1.0_amd64.deb"), b"deb").unwrap();
        fs::write(bundle.join("appimage/Saola Todo_0.1.0_amd64.AppImage"), b"appimage").unwrap();
        fs::write(bundle.join("rpm/saola-todo-0.1.0.rpm"), b"rpm").unwrap();

        let copied = collect_tauri_bundles(&root, &cfg, &desktop).unwrap();
        assert_eq!(copied.len(), 7);
        assert!(root.join("build/desktop/Saola Todo_0.1.0_aarch64.dmg").is_file());
        assert!(root.join("build/desktop/Saola Todo_0.1.0_x64.msi").is_file());
        assert!(root.join("build/desktop/Saola Todo_0.1.0_x64-setup.exe").is_file());
        assert!(root.join("build/desktop/saola-todo_0.1.0_amd64.deb").is_file());
        assert!(root.join("build/desktop/Saola Todo_0.1.0_amd64.AppImage").is_file());
        assert!(root.join("build/desktop/saola-todo-0.1.0.rpm").is_file());
        assert!(root.join("build/desktop/Saola Todo.app/Contents/MacOS/Saola Todo").is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn native_preset_resolves_all_platforms_without_tauri() {
        let cfg = init_config(json!({}), "native", Some("Demo"), Some("ai.example.app"), None, false).unwrap();
        for spec in [None, Some("all"), Some("main"), Some("main:all")] {
            let targets = resolve_init_targets(&cfg, spec).unwrap();
            assert_eq!(targets.len(), 6);
            for (name, engine) in [("macos", "swiftui"), ("ios", "swiftui"), ("android", "compose"), ("windows", "native"), ("linux", "native")] {
                assert!(targets.iter().any(|t| t.target == name && t.engine == engine && t.context == "app"));
            }
        }
    }

    #[test]
    fn resolve_build_targets_supports_all_and_app_all_and_host_gate() {
        let cfg = init_config(json!({}), "multi-app", Some("Acme"), Some("com.acme"), None, false).unwrap();
        let all = resolve_build_targets(&cfg, None).unwrap();
        assert_eq!(all.len(), resolve_build_targets(&cfg, Some("all")).unwrap().len());
        assert!(all.iter().any(|t| t.app == "user"));
        assert!(all.iter().any(|t| t.app == "admin"));

        let admin_only = resolve_build_targets(&cfg, Some("admin:all")).unwrap();
        assert!(!admin_only.is_empty());
        assert!(admin_only.iter().all(|t| t.app == "admin"));

        assert!(host_can_build("swiftui", "macos").is_ok());
        assert!(host_can_build("swiftui", "linux").is_err());
        assert!(host_can_build("swiftui", "windows").is_err());
        assert!(host_can_build("tauri", "windows").is_ok());
        assert!(host_can_build("compose", "linux").is_ok());
    }

    #[test]
    fn renders_and_scaffolds_ci_workflow_without_overwriting() {
        let root = tmp_root("ci");
        let mut cfg = init_config(json!({}), "split-mobile", Some("Todo"), Some("org.test.todo"), None, false).unwrap();
        cfg["apps"]["main"]["targets"]["ios"] = json!({ "context": "mobile", "engine": "swiftui" });
        cfg["apps"]["main"]["targets"]["android"] = json!({ "context": "mobile", "engine": "compose" });
        let yaml = render_ci_release_workflow(&cfg);
        assert!(yaml.contains("macos-latest"), "{yaml}");
        assert!(yaml.contains("windows-latest"), "{yaml}");
        assert!(yaml.contains("ubuntu-latest"), "{yaml}");
        assert!(yaml.contains("saola:build main:desktop --release"), "{yaml}");
        assert!(yaml.contains("saola:build main:android --release"), "{yaml}");
        assert!(yaml.contains("saola:build main:ios --platform macos --release"), "{yaml}");
        assert!(yaml.contains("runs-on: ${{ matrix.os }}") && yaml.contains("${{ secrets.ANDROID_KEY_ALIAS }}") && !yaml.contains("${ "), "{yaml}");
        assert_eq!(yaml.matches("cargo install saola-compiler").count(), 3, "{yaml}");
        assert_eq!(yaml.matches("repository: saolabs/saola-native").count(), 2, "{yaml}");
        assert_eq!(yaml.matches("SAOLA_NATIVE_DIR: ${{ github.workspace }}/saola-native").count(), 2, "{yaml}");

        let mut report = ScaffoldReport::default();
        write_if_missing(&root, ".github/workflows/saola-release.yml", &yaml, false, false, &mut report).unwrap();
        assert_eq!(report.created, vec![".github/workflows/saola-release.yml"]);

        fs::write(root.join(".github/workflows/saola-release.yml"), "# custom").unwrap();
        let mut rep2 = ScaffoldReport::default();
        write_if_missing(&root, ".github/workflows/saola-release.yml", &yaml, false, false, &mut rep2).unwrap();
        assert!(rep2.created.is_empty());
        assert_eq!(fs::read_to_string(root.join(".github/workflows/saola-release.yml")).unwrap(), "# custom");

        let _ = fs::remove_dir_all(&root);
    }
}
