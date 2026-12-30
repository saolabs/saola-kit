use laravel::console::{Console, command};
use std::{fs, io, io::Write, path::Path};

/// (path relative to the project, content). Guides are agent-neutral; the skills are thin entries for Claude Code that point at them.
const FILES: &[(&str, &str)] = &[
    (".agents/saola/README.md", include_str!("../.agents/saola/README.md")),
    (".agents/saola/architecture.md", include_str!("../.agents/saola/architecture.md")),
    (".agents/saola/presentation.md", include_str!("../.agents/saola/presentation.md")),
    (".agents/saola/delivery.md", include_str!("../.agents/saola/delivery.md")),
    (".agents/saola/urls-and-auth.md", include_str!("../.agents/saola/urls-and-auth.md")),
    (".agents/saola/planning.md", include_str!("../.agents/saola/planning.md")),
    (".agents/saola/project-layout.md", include_str!("../.agents/saola/project-layout.md")),
    (".agents/saola/multi-platform-config.md", include_str!("../.agents/saola/multi-platform-config.md")),
    (".agents/saola/naming.md", include_str!("../.agents/saola/naming.md")),
    (".agents/saola/design-template.md", include_str!("../.agents/saola/design-template.md")),
    (".agents/saola/native.md", include_str!("../.agents/saola/native.md")),
    (".agents/saola/script.md", include_str!("../.agents/saola/script.md")),
    (".agents/saola/ui.md", include_str!("../.agents/saola/ui.md")),
    (".claude/skills/saola-ui/SKILL.md", include_str!("../.agents/skills/saola-ui/SKILL.md")),
    (".claude/skills/saola-script/SKILL.md", include_str!("../.agents/skills/saola-script/SKILL.md")),
    (".claude/skills/saola-native/SKILL.md", include_str!("../.agents/skills/saola-native/SKILL.md")),
    (".claude/skills/saola-plan/SKILL.md", include_str!("../.agents/skills/saola-plan/SKILL.md")),
    (".claude/skills/saola-name/SKILL.md", include_str!("../.agents/skills/saola-name/SKILL.md")),
    (".claude/skills/saola-urls-and-auth/SKILL.md", include_str!("../.agents/skills/saola-urls-and-auth/SKILL.md")),
    (".claude/skills/saola-config/SKILL.md", include_str!("../.agents/skills/saola-config/SKILL.md")),
];
const LINK: &str = "For Saola application design and implementation, read [.agents/saola/README.md](.agents/saola/README.md).";

/// Install Saola architecture guides and link them from the project's AGENTS.md.
#[command("saola:agents")]
async fn install_agents(console: &mut Console) -> laravel::Result<()> {
    install(Path::new(".")).map_err(|e| laravel::Error::msg(e.to_string()))?;
    console.line("Saola guides ready in .agents/saola/ and skills in .claude/skills/ (/saola-plan starts a design, /saola-name helps choose a name, /saola-config scaffolds sao.config.json)");
    Ok(())
}

fn install(root: &Path) -> io::Result<()> {
    if !root.join("Cargo.toml").is_file() {
        return Err(io::Error::other(
            "Run `saola agents` in the application directory containing Cargo.toml",
        ));
    }
    for &(name, body) in FILES {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        match fs::File::create_new(&path) {
            Ok(mut file) => file.write_all(body.as_bytes())?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read(&path)? != body.as_bytes() {
                    return Err(io::Error::other(format!(
                        "{} differs. Move it aside and rerun to install the bundled version.",
                        path.display()
                    )));
                }
            }
            Err(e) => return Err(e),
        }
    }
    let path = root.join("AGENTS.md");
    let existing = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if !existing.lines().any(|line| line == LINK) {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        if !existing.is_empty() {
            writeln!(file)?;
            writeln!(file)?;
        }
        writeln!(file, "{LINK}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_guides_and_skills_and_is_idempotent() {
        let root = std::env::temp_dir().join(format!("saola-agents-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        install(&root).unwrap();
        install(&root).unwrap();
        for (name, _) in FILES {
            assert!(root.join(name).is_file(), "{name}");
        }
        let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
        assert_eq!(agents.matches(LINK).count(), 1);
        let skill = fs::read_to_string(root.join(".claude/skills/saola-plan/SKILL.md")).unwrap();
        assert!(skill.starts_with("---\nname: saola-plan"));
        fs::write(root.join(".agents/saola/planning.md"), "edited").unwrap();
        assert!(install(&root).unwrap_err().to_string().contains("differs"));
        fs::remove_dir_all(root).ok();
    }
}
