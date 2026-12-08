use laravel::console::{Console, command};
use std::{fs, io, io::Write, path::Path};

const GUIDES: &[(&str, &str)] = &[
    ("README.md", include_str!("../.agents/saola/README.md")),
    (
        "architecture.md",
        include_str!("../.agents/saola/architecture.md"),
    ),
    (
        "presentation.md",
        include_str!("../.agents/saola/presentation.md"),
    ),
    ("delivery.md", include_str!("../.agents/saola/delivery.md")),
    (
        "urls-and-auth.md",
        include_str!("../.agents/saola/urls-and-auth.md"),
    ),
];
const LINK: &str = "For Saola application design and implementation, read [.agents/saola/README.md](.agents/saola/README.md).";

/// Install Saola architecture guides and link them from the project's AGENTS.md.
#[command("saola:agents")]
async fn install_agents(console: &mut Console) -> laravel::Result<()> {
    install(Path::new(".")).map_err(|e| laravel::Error::msg(e.to_string()))?;
    console.line("Saola guides ready in .agents/saola/");
    Ok(())
}

fn install(root: &Path) -> io::Result<()> {
    if !root.join("Cargo.toml").is_file() {
        return Err(io::Error::other(
            "Run saola:agents in the application directory containing Cargo.toml",
        ));
    }
    let dir = root.join(".agents/saola");
    fs::create_dir_all(&dir)?;
    for &(name, body) in GUIDES {
        let path = dir.join(name);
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
