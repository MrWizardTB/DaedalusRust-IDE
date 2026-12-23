//! New Rust projects: a binary or a library made by `cargo init`, and three to start
//! from that Daedalus writes itself (a command-line tool, a web server, a workspace).
//! Also the Rust page of Settings.

use std::time::Duration;

use daedalus_ui::dialogs::{choice, name_label};
use daedalus_ui::egui::{self, RichText, Ui};
use daedalus_ui::ext::SettingsPage;
use daedalus_ui::ide::Ide;
use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{Generator, Launch, PackageManager, ProjectInfo, Starter, Template};
use daedalus_ui::platform::process;
use daedalus_ui::theme;

use crate::servers;

pub fn managers() -> Vec<PackageManager> {
    vec![PackageManager {
        id: "cargo",
        name: "Cargo",
        get: "Cargo comes with Rust: install it from rustup.rs",
    }]
}

/// `cargo init`, with a name Cargo takes: "My App" would be refused.
fn cargo_init(manager: &str, name: &str, kind: &str) -> Option<Vec<String>> {
    let name = crate_name(name);
    (manager == "cargo").then(|| {
        ["init", kind, "--vcs", "none", "--name", &name]
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    })
}

pub fn generators() -> Vec<Generator> {
    vec![
        Generator {
            id: "rust-bin",
            name: "Binary",
            description: "A program to run, with src/main.rs: what cargo new makes.",
            icon: "rust",
            site: "https://doc.rust-lang.org/cargo/getting-started/first-steps.html",
            command: |m, n| cargo_init(m, n, "--bin"),
            starter: Some(Starter {
                about: "Cargo.toml, src/main.rs and .gitignore, as cargo new writes them",
                generator: "cargo init, which writes no .gitignore here",
                files: |i, _| binary(i),
                open: "src/main.rs",
            }),
            made: "Cargo.toml",
        },
        Generator {
            id: "rust-lib",
            name: "Library",
            description: "A crate for others to use, with src/lib.rs and a test.",
            icon: "rust",
            site: "https://doc.rust-lang.org/cargo/reference/cargo-targets.html#library",
            command: |m, n| cargo_init(m, n, "--lib"),
            starter: Some(Starter {
                about: "Cargo.toml, src/lib.rs with a test and .gitignore, as cargo new writes them",
                generator: "cargo init, which writes no .gitignore here",
                files: |i, _| library(i),
                open: "src/lib.rs",
            }),
            made: "Cargo.toml",
        },
    ]
}

/// A package name from the project's: small letters, digits, `-` and `_`.
pub fn crate_name(name: &str) -> String {
    let mut s: String = name
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    s = s.trim_matches('-').to_string();
    if s.is_empty() {
        s = "app".into();
    }
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s = format!("app-{s}");
    }
    s
}

fn manifest(i: &ProjectInfo, deps: &str) -> String {
    let name = crate_name(&i.name);
    let description = if i.description.trim().is_empty() {
        String::new()
    } else {
        format!("description = \"{}\"\n", i.description.replace('"', "'"))
    };
    let authors = if i.author.trim().is_empty() {
        String::new()
    } else {
        format!("authors = [\"{}\"]\n", i.author.replace('"', "'"))
    };
    format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{description}{authors}\n[dependencies]\n{deps}"
    )
}

fn readme(i: &ProjectInfo, how: &str) -> String {
    let about = if i.description.trim().is_empty() {
        String::new()
    } else {
        format!("{}\n\n", i.description.trim())
    };
    format!("# {}\n\n{about}{how}\n", i.title)
}

const GITIGNORE: &str = "/target\n";

fn binary(i: &ProjectInfo) -> Vec<(String, String)> {
    vec![
        ("Cargo.toml".into(), manifest(i, "")),
        (
            "src/main.rs".into(),
            "fn main() {\n    println!(\"Hello, world!\");\n}\n".into(),
        ),
        (".gitignore".into(), GITIGNORE.into()),
    ]
}

fn library(i: &ProjectInfo) -> Vec<(String, String)> {
    vec![
        ("Cargo.toml".into(), manifest(i, "")),
        (
            "src/lib.rs".into(),
            "pub fn add(left: u64, right: u64) -> u64 {\n    left + right\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn it_works() {\n        let result = add(2, 2);\n        assert_eq!(result, 4);\n    }\n}\n".into(),
        ),
        (".gitignore".into(), GITIGNORE.into()),
    ]
}

fn cli(i: &ProjectInfo) -> Vec<(String, String)> {
    let name = crate_name(&i.name);
    vec![
        (
            "Cargo.toml".into(),
            manifest(
                i,
                "anyhow = \"1.0\"\nclap = { version = \"4.6\", features = [\"derive\"] }\n",
            ),
        ),
        (
            "src/main.rs".into(),
            format!(
                r#"//! {title}: a command-line tool.

use anyhow::Result;
use clap::Parser;

/// Says hello, as many times as asked.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {{
    /// Who to greet.
    name: String,

    /// How many times.
    #[arg(short, long, default_value_t = 1)]
    count: u8,
}}

fn greeting(name: &str) -> String {{
    format!("Hello, {{name}}!")
}}

fn main() -> Result<()> {{
    let args = Args::parse();
    for _ in 0..args.count {{
        println!("{{}}", greeting(&args.name));
    }}
    Ok(())
}}

#[cfg(test)]
mod tests {{
    use super::*;

    #[test]
    fn greets_by_name() {{
        assert_eq!(greeting("Ferris"), "Hello, Ferris!");
    }}
}}
"#,
                title = i.title
            ),
        ),
        (
            "README.md".into(),
            readme(
                i,
                &format!("Run it with `cargo run -- Ferris --count 2`, or `{name} --help` once installed."),
            ),
        ),
        (".gitignore".into(), GITIGNORE.into()),
    ]
}

fn web(i: &ProjectInfo) -> Vec<(String, String)> {
    vec![
        (
            "Cargo.toml".into(),
            manifest(
                i,
                "axum = \"0.8\"\nserde = { version = \"1.0\", features = [\"derive\"] }\ntokio = { version = \"1.55\", features = [\"macros\", \"rt-multi-thread\", \"net\"] }\n",
            ),
        ),
        (
            "src/main.rs".into(),
            format!(
                r#"//! {title}: a web server with Axum.

use axum::{{Json, Router, routing::get}};
use serde::Serialize;

#[derive(Serialize)]
struct Health {{
    ok: bool,
    name: &'static str,
}}

async fn hello() -> &'static str {{
    "Hello from {title}!"
}}

async fn health() -> Json<Health> {{
    Json(Health {{
        ok: true,
        name: env!("CARGO_PKG_NAME"),
    }})
}}

fn app() -> Router {{
    Router::new().route("/", get(hello)).route("/health", get(health))
}}

#[tokio::main]
async fn main() {{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.expect("port 3000 is free");
    println!("Listening on http://127.0.0.1:3000");
    axum::serve(listener, app()).await.expect("serves");
}}

#[cfg(test)]
mod tests {{
    use super::*;

    #[tokio::test]
    async fn says_hello() {{
        assert_eq!(hello().await, "Hello from {title}!");
    }}
}}
"#,
                title = i.title
            ),
        ),
        (
            "README.md".into(),
            readme(
                i,
                "Run it with `cargo run`, then open http://127.0.0.1:3000 and /health.",
            ),
        ),
        (".gitignore".into(), GITIGNORE.into()),
    ]
}

fn workspace(i: &ProjectInfo) -> Vec<(String, String)> {
    let name = crate_name(&i.name);
    let core = format!("{name}-core");
    let core_ident = core.replace('-', "_");
    vec![
        (
            "Cargo.toml".into(),
            format!(
                "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace.dependencies]\n{core} = {{ path = \"crates/core\" }}\n"
            ),
        ),
        (
            "crates/core/Cargo.toml".into(),
            format!("[package]\nname = \"{core}\"\nversion.workspace = true\nedition.workspace = true\n\n[dependencies]\n"),
        ),
        (
            "crates/core/src/lib.rs".into(),
            "//! What the programs of the workspace share.\n\n/// Adds two numbers.\npub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn adds() {\n        assert_eq!(add(2, 40), 42);\n    }\n}\n".into(),
        ),
        (
            "crates/app/Cargo.toml".into(),
            format!("[package]\nname = \"{name}\"\nversion.workspace = true\nedition.workspace = true\n\n[dependencies]\n{core}.workspace = true\n"),
        ),
        (
            "crates/app/src/main.rs".into(),
            format!("fn main() {{\n    println!(\"2 + 40 = {{}}\", {core_ident}::add(2, 40));\n}}\n"),
        ),
        (
            "README.md".into(),
            readme(i, "A workspace: `crates/core` is a library, `crates/app` a program that uses it. Run it with `cargo run`."),
        ),
        (".gitignore".into(), GITIGNORE.into()),
    ]
}

pub fn templates() -> Vec<Template> {
    vec![
        Template {
            id: "rust-cli",
            name: "Command-Line Tool",
            description: "A program with arguments (clap) and errors (anyhow), with a test.",
            icon: "terminal",
            files: cli,
            open: "src/main.rs",
        },
        Template {
            id: "rust-axum",
            name: "Web Server (Axum)",
            description: "An Axum server on Tokio with two routes and a test.",
            icon: "globe",
            files: web,
            open: "src/main.rs",
        },
        Template {
            id: "rust-workspace",
            name: "Workspace",
            description: "Several crates that build together: a library and a program.",
            icon: "package",
            files: workspace,
            open: "crates/app/src/main.rs",
        },
    ]
}

// ---- Settings › Languages & Frameworks › Rust -----------------------------------------

pub fn settings_page() -> SettingsPage {
    SettingsPage {
        group: "Languages & Frameworks",
        name: "Rust",
        words: "rust cargo rustc rustup rust-analyzer clippy check toolchain gdb debugger",
        ui: rust_page,
    }
}

/// What a program says of its version, first line; asked once a run.
fn version_of(env: &Env, program: &str, args: &[&str]) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static SEEN: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Default::default);
    let key = format!("{program} {}", args.join(" "));
    if let Some(v) = SEEN.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return v;
    }
    let found = env.find(program).and_then(|p| {
        let l = Launch::new(p, args);
        process::output(env, &l, &env.home, Duration::from_secs(10))
            .ok()
            .and_then(|o| o.lines().next().map(|l| l.trim().to_string()))
    });
    if let Ok(mut m) = SEEN.lock() {
        m.insert(key, found.clone());
    }
    found
}

fn status(ui: &mut Ui, name: &str, found: Option<String>, missing: &str) {
    let p = theme::p();
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 18.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(r.center(), 3.5, if found.is_some() { p.green } else { p.faint });
        ui.label(RichText::new(name).color(p.text));
        let state = found.unwrap_or_else(|| missing.to_string());
        ui.add(egui::Label::new(RichText::new(state).color(p.dim).font(theme::ui(12.5))).wrap());
    });
}

fn rust_page(ui: &mut Ui, ide: &mut Ide) {
    let env = ide.env.clone();
    name_label(ui, "Toolchain");
    status(
        ui,
        "rustc",
        version_of(&env, "rustc", &["--version"]),
        "Not installed. Install Rust from rustup.rs",
    );
    status(
        ui,
        "Cargo",
        version_of(&env, "cargo", &["--version"]),
        "Not installed. Install Rust from rustup.rs",
    );
    let ra = servers::analyzer(&env).map(|_| servers::analyzer_found(&env));
    status(ui, "rust-analyzer", ra, servers::MISSING);
    status(
        ui,
        "gdb",
        version_of(&env, "gdb", &["--version"]),
        "Not installed: the debugger needs gdb 14 or newer (sudo apt install gdb).",
    );
    ui.add_space(10.0);
    name_label(ui, "Check the code on save with");
    let mut now = if ide.settings.plugin.get(servers::CHECK).map(String::as_str) == Some("clippy") {
        "clippy"
    } else {
        "check"
    };
    let was = now;
    choice(
        ui,
        &mut now,
        &[
            ("check", "cargo check"),
            ("clippy", "cargo clippy (more advice, slower)"),
        ],
    );
    if now != was {
        ide.settings.plugin.insert(servers::CHECK.into(), now.into());
    }
    ui.add_space(4.0);
    let p = theme::p();
    ui.add(
        egui::Label::new(
            RichText::new("rust-analyzer runs it each time a file is saved; a change here counts from its next start.")
                .color(p.dim)
                .font(theme::ui(12.5)),
        )
        .wrap(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_names() {
        assert_eq!(crate_name("My Tool"), "my-tool");
        assert_eq!(crate_name("2048"), "app-2048");
        assert_eq!(crate_name("--"), "app");
        assert_eq!(crate_name("shelf_v2"), "shelf_v2");
    }

    #[test]
    fn every_template_is_toml_that_cargo_reads() {
        let info = ProjectInfo::new("Book Shelf", "Keeps \"books\"", "Ada");
        for t in templates() {
            let files = (t.files)(&info);
            assert!(files.iter().any(|(p, _)| p == t.open), "{} opens {}", t.id, t.open);
            for (path, text) in files.iter().filter(|(p, _)| p.ends_with(".toml")) {
                text.parse::<toml::Table>()
                    .unwrap_or_else(|e| panic!("{} {path}: {e}", t.id));
            }
        }
    }

    /// Writes each template into $DAEDALUS_TEMPLATES, to build them by hand:
    /// `DAEDALUS_TEMPLATES=/tmp/t cargo test -p daedalus-plugin-rust -- --ignored write_templates`.
    #[test]
    #[ignore]
    fn write_templates() {
        let Some(out) = std::env::var_os("DAEDALUS_TEMPLATES") else {
            return;
        };
        let info = ProjectInfo::new("demo", "", "");
        for t in templates() {
            for (path, text) in (t.files)(&info) {
                let to = std::path::Path::new(&out).join(t.id).join(path);
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, text).unwrap();
            }
        }
    }

    #[test]
    fn starters_write_what_they_open() {
        let info = ProjectInfo::new("My App", "", "");
        for g in generators() {
            let st = g.starter.expect("each has a starter");
            let files = (st.files)(&info, "cargo");
            assert!(files.iter().any(|(p, _)| p == st.open), "{}", g.id);
            assert!(files.iter().any(|(p, t)| p == ".gitignore" && t.contains("/target")));
            let m: toml::Table = files[0].1.parse().unwrap();
            assert_eq!(m["package"]["name"].as_str(), Some("my-app"));
        }
    }

    #[test]
    fn cargo_init_only_with_cargo() {
        assert_eq!(cargo_init("npm", "x", "--bin"), None);
        assert_eq!(
            cargo_init("cargo", "x", "--lib").unwrap(),
            ["init", "--lib", "--vcs", "none", "--name", "x"]
        );
        assert_eq!(
            cargo_init("cargo", "My App", "--bin").unwrap(),
            ["init", "--bin", "--vcs", "none", "--name", "my-app"]
        );
    }
}
