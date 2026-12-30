//! The Xcode project of a SwiftUI target (`platforms/apple`, iOS + macOS) and its `xcodebuild` run.
//!
//! `saola:build` builds the same project Xcode opens, so a build that works here archives there too. Project files are
//! written once and then belong to the user; only `SaolaPackages/` and `fonts/` are rewritten on every build.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use laravel::console::Console;

use crate::config_cmd::ResolvedTarget;
use crate::platform::{ScaffoldReport, run_checked, run_capture, write_bytes_if_missing};
use crate::ui_libs::UiLib;

const PBXPROJ: &str = include_str!("../assets/platforms/apple/project.pbxproj");
const SCHEME: &str = include_str!("../assets/platforms/apple/app.xcscheme");
const CONFIG: &str = include_str!("../assets/platforms/apple/Config.xcconfig");
const SIGNING_EXAMPLE: &str = include_str!("../assets/platforms/apple/Signing.example.xcconfig");
const EXPORT_OPTIONS: &str = include_str!("../assets/platforms/apple/ExportOptions.plist");
const ICON_CONTENTS: &str = include_str!("../assets/platforms/apple/AppIcon.contents.json");
const GITIGNORE: &str = include_str!("../assets/platforms/apple/gitignore");
const ICON_1024: &[u8] = include_bytes!("../assets/icons/saola-icon.png");

/// The `*.xcodeproj` already in `plat_dir` (the user may have renamed it).
fn find_project(plat_dir: &Path) -> Option<PathBuf> {
    fs::read_dir(plat_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "xcodeproj"))
}

/// `PRODUCT_NAME = …` of an existing `Config.xcconfig`.
pub fn product_name(plat_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(plat_dir.join("Config.xcconfig")).ok()?;
    text.lines().find_map(|l| {
        let (key, value) = l.split_once('=')?;
        (key.trim() == "PRODUCT_NAME" && !value.trim().is_empty()).then(|| value.trim().to_owned())
    })
}

/// Project, shared scheme, xcconfig, icons. Never overwrites.
pub fn scaffold(
    root: &Path,
    plat: &str,
    target: &ResolvedTarget,
    exec: &str,
    force: bool,
    dry_run: bool,
    report: &mut ScaffoldReport,
) -> std::io::Result<()> {
    let fill = |t: &str| t.replace("{{EXEC}}", exec).replace("{{ID}}", &target.id).replace("{{NAME}}", &target.name);
    let project = find_project(&root.join(plat))
        .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_else(|| format!("{exec}.xcodeproj"));
    let files: [(String, Vec<u8>); 8] = [
        (format!("{project}/project.pbxproj"), fill(PBXPROJ).into_bytes()),
        (format!("{project}/xcshareddata/xcschemes/{}.xcscheme", project.trim_end_matches(".xcodeproj")), fill(SCHEME).into_bytes()),
        ("Config.xcconfig".into(), fill(CONFIG).into_bytes()),
        ("Signing.example.xcconfig".into(), SIGNING_EXAMPLE.into()),
        ("ExportOptions.plist".into(), EXPORT_OPTIONS.into()),
        ("Assets.xcassets/AppIcon.appiconset/Contents.json".into(), ICON_CONTENTS.into()),
        ("Assets.xcassets/AppIcon.appiconset/icon-1024.png".into(), ICON_1024.into()),
        (".gitignore".into(), GITIGNORE.into()),
    ];
    for (name, content) in files {
        write_bytes_if_missing(root, &format!("{plat}/{name}"), &content, force, dry_run, report)?;
    }
    Ok(())
}

/// `SaolaPackages/` (the local Swift package the project links) and `fonts/`, from the runtime and UI libraries this
/// build resolved. Sources are symlinked, so their location never enters the Xcode project.
pub fn sync_packages(plat_dir: &Path, native_dir: &Path, ui_libs: &[UiLib]) -> std::io::Result<()> {
    let package = plat_dir.join("SaolaPackages");
    if package.join("Sources").exists() {
        fs::remove_dir_all(package.join("Sources"))?; // only symlinks: their targets are not followed
    }
    fs::create_dir_all(package.join("Sources"))?;
    let link = |name: &str, source: &Path| -> std::io::Result<()> {
        let source = std::path::absolute(source)?;
        #[cfg(unix)]
        return std::os::unix::fs::symlink(source, package.join("Sources").join(name));
        #[cfg(not(unix))]
        {
            let _ = (name, source);
            Err(std::io::Error::other("SwiftUI projects are built on macOS"))
        }
    };
    link("SaolaNative", &native_dir.join("swift/Sources/SaolaNative"))?;
    let mut modules = vec!["\"SaolaNative\"".to_owned()];
    let mut targets = vec!["        .target(name: \"SaolaNative\"),".to_owned()];
    for lib in ui_libs {
        let (Some(module), Some(dir)) = (&lib.swift_module, &lib.swift_sources) else { continue };
        link(module, dir)?;
        modules.push(format!("\"{module}\""));
        let mut needs = vec!["\"SaolaNative\"".to_owned()];
        needs.extend(ui_libs.iter().filter(|l| lib.depends.contains(&l.crate_name) && l.swift_sources.is_some()).filter_map(|l| l.swift_module.as_ref()).map(|m| format!("\"{m}\"")));
        targets.push(format!("        .target(name: \"{module}\", dependencies: [{}]),", needs.join(", ")));
    }
    fs::write(
        package.join("Package.swift"),
        format!(
            "// swift-tools-version: 5.9\n// Generated by saola:build. Do not edit.\nimport PackageDescription\n\n\
             let package = Package(\n    name: \"SaolaPackages\",\n    platforms: [.iOS(.v17), .macOS(.v14)],\n    \
             products: [.library(name: \"SaolaPackages\", targets: [{}])],\n    targets: [\n{}\n    ]\n)\n",
            modules.join(", "),
            targets.join("\n")
        ),
    )?;
    let fonts = plat_dir.join("fonts");
    if fonts.exists() {
        fs::remove_dir_all(&fonts)?;
    }
    fs::create_dir_all(&fonts)?;
    for font in ui_libs.iter().flat_map(|l| &l.fonts) {
        if let Some(name) = font.file_name() {
            fs::copy(font, fonts.join(name))?;
        }
    }
    Ok(())
}

/// Whether a team is configured, in the environment or `Signing.xcconfig`.
fn has_team(plat_dir: &Path) -> bool {
    std::env::var("SAOLA_APPLE_TEAM_ID").is_ok_and(|v| !v.trim().is_empty())
        || fs::read_to_string(plat_dir.join("Signing.xcconfig")).is_ok_and(|t| {
            t.lines().any(|l| l.trim_start().starts_with("DEVELOPMENT_TEAM") && l.split_once('=').is_some_and(|(_, v)| !v.trim().is_empty()))
        })
}

/// Signing from the environment (CI), as build settings.
fn signing_overrides() -> Vec<String> {
    [
        ("SAOLA_APPLE_TEAM_ID", "DEVELOPMENT_TEAM"),
        ("SAOLA_SIGN_IDENTITY", "CODE_SIGN_IDENTITY"),
        ("SAOLA_IOS_PROVISION_PROFILE", "PROVISIONING_PROFILE_SPECIFIER"),
        ("SAOLA_IOS_ENTITLEMENTS", "CODE_SIGN_ENTITLEMENTS"),
    ]
    .iter()
    .filter_map(|(var, setting)| std::env::var(var).ok().filter(|v| !v.trim().is_empty()).map(|v| format!("{setting}={}", v.trim())))
    .collect()
}

/// Builds `plat_dir`'s project into `out_dir`. Returns the `.app`, or for a device the `.xcarchive` (and `.ipa`).
pub fn build(
    plat_dir: &Path,
    out_dir: &Path,
    derived: &Path,
    macos: bool,
    device: bool,
    release: bool,
    export: bool,
    console: &mut Console,
) -> laravel::Result<Vec<PathBuf>> {
    let project = find_project(plat_dir)
        .ok_or_else(|| laravel::Error::msg(format!("No .xcodeproj in {}; run saola:platform:init", plat_dir.display())))?;
    let scheme = project.file_stem().and_then(|s| s.to_str()).unwrap_or("App").to_owned();
    let exec = product_name(plat_dir).unwrap_or_else(|| scheme.clone());
    let out_dir = std::path::absolute(out_dir)?;
    fs::create_dir_all(&out_dir)?;
    let configuration = if release { "Release" } else { "Debug" };
    let xcodebuild = || {
        let mut cmd = Command::new("xcodebuild");
        cmd.arg("-project").arg(&project).args(["-scheme", &scheme, "-configuration", configuration, "-quiet"]);
        cmd.arg("-derivedDataPath").arg(derived).args(signing_overrides());
        cmd
    };

    if device && !macos {
        let signed = has_team(plat_dir);
        let archive = out_dir.join(format!("{exec}.xcarchive"));
        console.step(format!("xcodebuild archive ({configuration})"));
        let mut cmd = xcodebuild();
        cmd.args(["-destination", "generic/platform=iOS", "-archivePath"]).arg(&archive).arg("archive");
        if signed {
            cmd.arg("-allowProvisioningUpdates");
        } else {
            console.warn(format!(
                "No Apple team: unsigned archive, no .ipa. Fill in SAOLA_APPLE_TEAM_ID in `.env` (or DEVELOPMENT_TEAM in {}/Signing.xcconfig).",
                plat_dir.display()
            ));
            cmd.arg("CODE_SIGNING_ALLOWED=NO");
        }
        run_checked(&mut cmd, "xcodebuild archive")?;
        let mut artifacts = vec![archive.clone()];
        if signed && export {
            console.step("xcodebuild -exportArchive");
            let mut cmd = Command::new("xcodebuild");
            cmd.arg("-exportArchive").arg("-archivePath").arg(&archive).arg("-exportPath").arg(&out_dir);
            cmd.arg("-exportOptionsPlist").arg(plat_dir.join("ExportOptions.plist")).arg("-allowProvisioningUpdates");
            run_checked(&mut cmd, "xcodebuild -exportArchive")?;
            artifacts.push(out_dir.join(format!("{exec}.ipa")));
        }
        return Ok(artifacts);
    }

    let (destination, products) = if macos {
        ("generic/platform=macOS", configuration.to_owned())
    } else {
        ("generic/platform=iOS Simulator", format!("{configuration}-iphonesimulator"))
    };
    console.step(format!("xcodebuild {configuration} ({destination})"));
    let mut cmd = xcodebuild();
    cmd.args(["-destination", destination]);
    if !release || !macos {
        // only the host's architecture: a release Mac app stays universal
        cmd.arg(format!("ARCHS={}", run_capture("uname", &["-m"], "uname -m")?));
    }
    cmd.arg("build");
    run_checked(&mut cmd, "xcodebuild")?;

    let built = derived.join("Build/Products").join(products).join(format!("{exec}.app"));
    let app = out_dir.join(format!("{exec}.app"));
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    // `cp -R` keeps the bundle's symlinks and signature
    run_checked(Command::new("cp").arg("-R").arg(&built).arg(&app), "copy .app")?;
    Ok(vec![app])
}
