//! The Cargo window (at the right, as in RustRover): the packages of the workspace with
//! their targets and dependencies, and Cargo's commands, also in the Build menu.

use std::path::PathBuf;
use std::time::SystemTime;

use daedalus_ui::egui::{Align2, ScrollArea, Ui, pos2, vec2};
use daedalus_ui::ext::{Action, Extensions, Side, ToolWindow};
use daedalus_ui::ide::{Ide, Tone};
use daedalus_ui::platform::ext::RunConfig;
use daedalus_ui::platform::project;
use daedalus_ui::widgets::{empty, icon_button, menu_item, row, text};
use daedalus_ui::{icons, run, theme};
use toml::Value;

use crate::cargo::{self, Kind, Package, Target};
use crate::runs;

/// A crate a package depends on, as Cargo.toml says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// As the package calls it.
    pub name: String,
    /// Its name on crates.io: another one when Cargo.toml renames it (`package = "…"`).
    pub krate: String,
    /// The version asked for; for a path or git one, where it comes from. One taken from
    /// the workspace says so after its version.
    pub wanted: String,
    /// "", "dev" or "build".
    pub kind: &'static str,
    /// From crates.io, so it can have a newer version there.
    pub registry: bool,
}

/// What an entry of a dependency table asks for: the version (or where it comes from),
/// whether it is from crates.io, and its name there when renamed.
fn describe(v: &Value) -> Option<(String, bool, Option<String>)> {
    match v {
        Value::String(s) => Some((s.clone(), true, None)),
        Value::Table(t) => {
            let package = t.get("package").and_then(Value::as_str).map(str::to_string);
            Some(if let Some(p) = t.get("path").and_then(Value::as_str) {
                (format!("path {p}"), false, package)
            } else if let Some(g) = t.get("git").and_then(Value::as_str) {
                (format!("git {g}"), false, package)
            } else {
                let v = t.get("version").and_then(Value::as_str).unwrap_or("*");
                (v.to_string(), t.get("registry").is_none(), package)
            })
        }
        _ => None,
    }
}

fn manifest(file: &std::path::Path) -> Option<toml::Table> {
    std::fs::read_to_string(file).ok()?.parse().ok()
}

/// The dependencies written in a package's Cargo.toml, those for some targets only
/// (`[target.'cfg(…)'.dependencies]`) too. One taken from the workspace
/// (`workspace = true`) is read from the root's `[workspace.dependencies]`.
pub fn dependencies(root: &std::path::Path, p: &Package) -> Vec<Dependency> {
    let Some(m) = manifest(&root.join(&p.dir).join("Cargo.toml")) else {
        return Vec::new();
    };
    let shared = manifest(&root.join("Cargo.toml"));
    let shared = shared
        .as_ref()
        .and_then(|r| r.get("workspace"))
        .and_then(|w| w.get("dependencies"))
        .and_then(Value::as_table);
    // The package's own tables, then each target's.
    let mut places: Vec<&toml::Table> = vec![&m];
    if let Some(targets) = m.get("target").and_then(Value::as_table) {
        places.extend(targets.values().filter_map(Value::as_table));
    }
    let mut out: Vec<Dependency> = Vec::new();
    for (table, kind) in [
        ("dependencies", ""),
        ("dev-dependencies", "dev"),
        ("build-dependencies", "build"),
    ] {
        for place in &places {
            let Some(list) = place.get(table).and_then(Value::as_table) else {
                continue;
            };
            for (name, v) in list {
                let inherited = v.get("workspace").and_then(Value::as_bool) == Some(true);
                let found = if inherited {
                    shared.and_then(|s| s.get(name)).and_then(describe).map(|(w, r, k)| {
                        // A rename can be in either place.
                        let k = k.or_else(|| v.get("package").and_then(Value::as_str).map(str::to_string));
                        (format!("{w} (workspace)"), r, k)
                    })
                } else {
                    describe(v)
                };
                let (wanted, registry, krate) = found.unwrap_or_else(|| ("workspace".into(), false, None));
                if out.iter().any(|d| d.name == *name && d.kind == kind) {
                    continue;
                }
                out.push(Dependency {
                    name: name.clone(),
                    krate: krate.unwrap_or_else(|| name.clone()),
                    wanted,
                    kind,
                    registry,
                });
            }
        }
    }
    out
}

/// Runs a Cargo command in the Run window.
pub fn command(ide: &mut Ide, title: &str, args: &[&str]) {
    if ide.project.is_none() {
        return;
    }
    if !ide.trusted {
        ide.dialogs.push(Box::new(daedalus_ui::dialogs::Trust));
        return;
    }
    let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    match runs::cargo_launch(&ide.env, &args) {
        Ok(l) => run::start_launch(
            ide,
            RunConfig {
                name: title.into(),
                kind: "cargo".into(),
                target: args.join(" "),
                ..RunConfig::default()
            },
            l,
        ),
        Err(e) => ide.note(Tone::Error, &format!("{title} did not start"), &e),
    }
}

fn is_cargo(ide: &Ide) -> bool {
    ide.project.as_ref().is_some_and(|p| p.has("Cargo.toml"))
}

#[derive(Default)]
pub struct CargoWindow {
    packages: Vec<Package>,
    deps: Vec<Vec<Dependency>>,
    /// The state of the manifests the list was read from.
    read: Option<Vec<Option<SystemTime>>>,
    closed: Vec<String>,
}

impl CargoWindow {
    fn refresh(&mut self, root: &std::path::Path, force: bool) {
        let mut files = vec![root.join("Cargo.toml")];
        files.extend(self.packages.iter().map(|p| root.join(&p.dir).join("Cargo.toml")));
        let state: Vec<Option<SystemTime>> = files.iter().map(|f| project::modified(f)).collect();
        if !force && self.read.as_ref() == Some(&state) {
            return;
        }
        self.packages = cargo::packages(root);
        self.deps = self.packages.iter().map(|p| dependencies(root, p)).collect();
        // Read again with the members now known, so a change to any of them is seen.
        let mut files = vec![root.join("Cargo.toml")];
        files.extend(self.packages.iter().map(|p| root.join(&p.dir).join("Cargo.toml")));
        self.read = Some(files.iter().map(|f| project::modified(f)).collect());
    }

    fn toggle(&mut self, key: &str) {
        match self.closed.iter().position(|k| k == key) {
            Some(i) => {
                self.closed.remove(i);
            }
            None => self.closed.push(key.to_string()),
        }
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Lib => "Library",
        Kind::Bin => "Binaries",
        Kind::Example => "Examples",
        Kind::Test => "Tests",
        Kind::Bench => "Benchmarks",
    }
}

fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Lib => "package",
        Kind::Bin => "run",
        Kind::Example => "file",
        Kind::Test => "test-file",
        Kind::Bench => "profiler",
    }
}

/// What a double click on a target does: run a program, or the tests of a test target.
fn start(ide: &mut Ide, packages: &[Package], p: &Package, t: &Target, debug: bool) {
    let c = match t.kind {
        Kind::Bin | Kind::Example => {
            let mut args = vec!["run".to_string()];
            args.extend(cargo::select(packages, p, t));
            RunConfig {
                name: match t.kind {
                    Kind::Example => format!("Run example {}", t.name),
                    _ => format!("Run {}", t.name),
                },
                kind: "cargo".into(),
                target: args.join(" "),
                ..RunConfig::default()
            }
        }
        _ => RunConfig {
            name: format!("Tests of {}", t.name),
            kind: "cargo-test".into(),
            target: t.path.to_string_lossy().into_owned(),
            ..RunConfig::default()
        },
    };
    run::start_temporary(ide, c, debug);
}

impl ToolWindow for CargoWindow {
    fn id(&self) -> &'static str {
        "cargo"
    }
    fn title(&self) -> &'static str {
        "Cargo"
    }
    fn icon(&self) -> &'static str {
        "package"
    }
    fn side(&self) -> Side {
        Side::Right
    }
    fn available(&self, ide: &Ide) -> bool {
        is_cargo(ide)
    }

    fn header(&mut self, ui: &mut Ui, ide: &mut Ide) {
        let busy = crate::crates::Newest::of(ide).busy;
        let tip = if busy {
            "Looking for newer versions on crates.io…"
        } else {
            "Look for newer versions on crates.io"
        };
        if icon_button(ui, "search", tip, busy).clicked() && !busy {
            crate::crates::check_now(ide);
        }
        if icon_button(ui, "refresh", "Read Cargo.toml again", false).clicked()
            && let Some(p) = ide.project.clone()
        {
            self.refresh(&p.root, true);
        }
        if icon_button(ui, "test-file", "Run all tests", false).clicked() {
            run::start_temporary(
                ide,
                RunConfig {
                    name: "All tests".into(),
                    kind: "cargo-test".into(),
                    ..RunConfig::default()
                },
                false,
            );
        }
        if icon_button(ui, "build", "Build (cargo build)", false).clicked() {
            command(ide, "cargo build", &["build"]);
        }
        let r = icon_button(ui, "more", "More Cargo commands", false);
        daedalus_ui::egui::Popup::menu(&r)
            .frame(daedalus_ui::widgets::popup_frame())
            .show(|ui| {
                for (icon, name, args) in COMMANDS {
                    if menu_item(ui, icon, name, "", true).clicked() {
                        command(ide, &format!("cargo {}", args.join(" ")), args);
                        ui.close();
                    }
                }
            });
    }

    fn ui(&mut self, ui: &mut Ui, ide: &mut Ide) {
        let p = theme::p();
        let Some(proj) = ide.project.clone() else { return };
        self.refresh(&proj.root, false);
        // Newer versions are looked for once by themselves, when the window is first seen.
        if ide.trusted && !crate::crates::Newest::of(ide).asked && ide.env.find("curl").is_some() {
            crate::crates::check(ide);
        }
        let error = crate::crates::Newest::of(ide).error.clone();
        if !error.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(13.0);
                ui.label(
                    daedalus_ui::egui::RichText::new(format!("Newer versions were not found: {error}")).color(p.dim),
                );
            });
        }
        if self.packages.is_empty() {
            empty(
                ui,
                "No Cargo package here",
                "Cargo.toml names a package or the members of a workspace.",
            );
            return;
        }
        let latest = crate::crates::Newest::of(ide).latest.clone();
        let mut go: Option<(usize, usize, bool)> = None;
        let mut open_file: Option<PathBuf> = None;
        let mut toggle: Option<String> = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (pi, pk) in self.packages.iter().enumerate() {
                let key = pk.name.clone();
                let open = !self.closed.contains(&key);
                let (r, resp) = row(ui, 26.0, false, &pk.name);
                icons::mono(
                    ui.painter(),
                    if open { "chevron-down" } else { "chevron-right" },
                    pos2(r.left() + 12.0, r.center().y),
                    12.0,
                    p.dim,
                );
                icons::color(ui.painter(), "cargo", pos2(r.left() + 28.0, r.center().y), 15.0, p.dim);
                let dir = if pk.dir.as_os_str().is_empty() {
                    String::new()
                } else {
                    pk.dir.to_string_lossy().into_owned()
                };
                let shown = text(
                    ui.painter(),
                    pos2(r.left() + 42.0, r.center().y),
                    Align2::LEFT_CENTER,
                    &pk.name,
                    theme::ui(13.0),
                    p.text,
                    r.width() - 60.0,
                );
                text(
                    ui.painter(),
                    pos2(shown.right() + 8.0, r.center().y),
                    Align2::LEFT_CENTER,
                    &dir,
                    theme::ui(12.0),
                    p.dim,
                    (r.right() - shown.right() - 16.0).max(0.0),
                );
                if resp.clicked() {
                    toggle = Some(key.clone());
                }
                if resp.double_clicked() {
                    open_file = Some(proj.root.join(&pk.dir).join("Cargo.toml"));
                }
                if !open {
                    continue;
                }
                for kind in [Kind::Lib, Kind::Bin, Kind::Example, Kind::Test, Kind::Bench] {
                    let list: Vec<(usize, &Target)> =
                        pk.targets.iter().enumerate().filter(|(_, t)| t.kind == kind).collect();
                    if list.is_empty() {
                        continue;
                    }
                    let gk = format!("{key}/{}", kind_name(kind));
                    let gopen = !self.closed.contains(&gk);
                    let (r, resp) = row(ui, 24.0, false, kind_name(kind));
                    icons::mono(
                        ui.painter(),
                        if gopen { "chevron-down" } else { "chevron-right" },
                        pos2(r.left() + 30.0, r.center().y),
                        12.0,
                        p.dim,
                    );
                    text(
                        ui.painter(),
                        pos2(r.left() + 42.0, r.center().y),
                        Align2::LEFT_CENTER,
                        kind_name(kind),
                        theme::ui(13.0),
                        p.dim,
                        r.width() - 50.0,
                    );
                    if resp.clicked() {
                        toggle = Some(gk.clone());
                    }
                    if !gopen {
                        continue;
                    }
                    for (ti, t) in list {
                        let (r, resp) = row(ui, 24.0, false, &t.name);
                        icons::mono(
                            ui.painter(),
                            kind_icon(kind),
                            pos2(r.left() + 50.0, r.center().y),
                            14.0,
                            p.dim,
                        );
                        text(
                            ui.painter(),
                            pos2(r.left() + 64.0, r.center().y),
                            Align2::LEFT_CENTER,
                            &t.name,
                            theme::ui(13.0),
                            p.text,
                            r.width() - 72.0,
                        );
                        let runs = kind != Kind::Lib || pk.lib().is_some();
                        let resp = resp.on_hover_text(t.path.to_string_lossy());
                        if resp.double_clicked() && runs {
                            go = Some((pi, ti, false));
                        }
                        resp.context_menu(|ui| {
                            let (run_name, debug_name) = match kind {
                                Kind::Bin | Kind::Example => ("Run", "Debug"),
                                _ => ("Run Tests", "Debug Tests"),
                            };
                            if menu_item(ui, "run", run_name, "", true).clicked() {
                                go = Some((pi, ti, false));
                                ui.close();
                            }
                            if menu_item(ui, "debug", debug_name, "", true).clicked() {
                                go = Some((pi, ti, true));
                                ui.close();
                            }
                            if menu_item(ui, "file", "Open File", "", true).clicked() {
                                open_file = Some(proj.root.join(&t.path));
                                ui.close();
                            }
                        });
                    }
                }
                let deps = &self.deps[pi];
                if !deps.is_empty() {
                    let gk = format!("{key}/Dependencies");
                    let gopen = !self.closed.contains(&gk);
                    let (r, resp) = row(ui, 24.0, false, "Dependencies");
                    icons::mono(
                        ui.painter(),
                        if gopen { "chevron-down" } else { "chevron-right" },
                        pos2(r.left() + 30.0, r.center().y),
                        12.0,
                        p.dim,
                    );
                    text(
                        ui.painter(),
                        pos2(r.left() + 42.0, r.center().y),
                        Align2::LEFT_CENTER,
                        "Dependencies",
                        theme::ui(13.0),
                        p.dim,
                        r.width() - 50.0,
                    );
                    if resp.clicked() {
                        toggle = Some(gk.clone());
                    }
                    if gopen {
                        for d in deps {
                            let (r, resp) = row(ui, 24.0, false, &d.name);
                            icons::mono(
                                ui.painter(),
                                "package",
                                pos2(r.left() + 50.0, r.center().y),
                                14.0,
                                p.dim,
                            );
                            let n = latest
                                .get(&d.krate)
                                .filter(|l| crate::crates::leaves_out(d.wanted.trim_end_matches(" (workspace)"), l))
                                .cloned();
                            let right = match &n {
                                Some(n) => {
                                    text(
                                        ui.painter(),
                                        r.right_center() - vec2(12.0, 0.0),
                                        Align2::RIGHT_CENTER,
                                        &format!("→ {n}"),
                                        theme::ui(12.0),
                                        p.link,
                                        90.0,
                                    )
                                    .left()
                                        - 6.0
                                }
                                None => r.right() - 12.0,
                            };
                            let shown = if d.kind.is_empty() {
                                d.wanted.clone()
                            } else {
                                format!("{} · {}", d.wanted, d.kind)
                            };
                            let v = text(
                                ui.painter(),
                                pos2(right, r.center().y),
                                Align2::RIGHT_CENTER,
                                &shown,
                                theme::ui(12.0),
                                p.dim,
                                120.0,
                            );
                            text(
                                ui.painter(),
                                pos2(r.left() + 64.0, r.center().y),
                                Align2::LEFT_CENTER,
                                &d.name,
                                theme::ui(13.0),
                                p.text,
                                (v.left() - r.left() - 72.0).max(0.0),
                            );
                            let resp = match &n {
                                Some(n) => resp.on_hover_text(format!("{} wants {}; {n} is out", d.krate, d.wanted)),
                                None => resp,
                            };
                            resp.context_menu(|ui| {
                                if d.registry && menu_item(ui, "globe", "Show on crates.io", "", true).clicked() {
                                    ide.open_url(&format!("https://crates.io/crates/{}", d.krate));
                                    ui.close();
                                }
                                if d.registry && menu_item(ui, "globe", "Documentation on docs.rs", "", true).clicked()
                                {
                                    ide.open_url(&format!("https://docs.rs/{}", d.krate));
                                    ui.close();
                                }
                            });
                        }
                    }
                }
                ui.add_space(6.0);
            }
        });
        if let Some(k) = toggle {
            self.toggle(&k);
        }
        if let Some(f) = open_file {
            ide.open(&f);
        }
        if let Some((pi, ti, debug)) = go {
            let packages = self.packages.clone();
            if let Some(pk) = packages.get(pi)
                && let Some(t) = pk.targets.get(ti)
            {
                start(ide, &packages, pk, t, debug);
            }
        }
    }
}

/// Cargo's commands in the window's menu and the Build menu.
const COMMANDS: [(&str, &str, &[&str]); 7] = [
    ("check", "Check (cargo check)", &["check", "--all-targets"]),
    (
        "intellisense",
        "Lint with Clippy (cargo clippy)",
        &["clippy", "--all-targets"],
    ),
    ("text", "Format All (cargo fmt)", &["fmt", "--all"]),
    ("file", "Build Documentation (cargo doc)", &["doc", "--no-deps"]),
    ("refresh", "Update Dependencies (cargo update)", &["update"]),
    (
        "rocket",
        "Build for Release (cargo build --release)",
        &["build", "--release"],
    ),
    ("delete", "Clean (cargo clean)", &["clean"]),
];

pub fn register(x: &mut Extensions) {
    x.windows.push(Box::<CargoWindow>::default());
    x.actions.push(
        Action::new("cargo-build", "Build Project", "Build", "Ctrl+F9", |i| {
            command(i, "cargo build", &["build"])
        })
        .icon("build")
        .when(is_cargo),
    );
    for (n, (icon, name, args)) in COMMANDS.into_iter().enumerate() {
        let shown = if n == 0 { format!("-{name}") } else { name.to_string() };
        x.actions.push(
            Action::new(&format!("cargo-{}", args.join("-")), &shown, "Build", "", move |i| {
                command(i, &format!("cargo {}", args.join(" ")), args)
            })
            .icon(icon)
            .when(is_cargo),
        );
    }
    x.actions.push(
        Action::new("cargo-test-all", "-Run All Tests", "Build", "", |i| {
            run::start_temporary(
                i,
                RunConfig {
                    name: "All tests".into(),
                    kind: "cargo-test".into(),
                    ..RunConfig::default()
                },
                false,
            )
        })
        .icon("test-file")
        .when(is_cargo),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_kind_of_dependency() {
        let root = std::env::temp_dir().join(format!("daedalus-rust-deps-{}", std::process::id()));
        std::fs::create_dir_all(root.join("app/src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"app\"]\n\n[workspace.dependencies]\nshared = \"2.1\"\nhttp = { version = \"0.4\", package = \"ureq\" }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("app/Cargo.toml"),
            "[package]\nname = \"a\"\n\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\nlocal = { path = \"../local\" }\nanyhow = \"1.0.90\"\nshared = { workspace = true }\nhttp.workspace = true\nrng = { package = \"rand\", version = \"0.7\" }\n\n[dev-dependencies]\ninsta = \"1\"\n\n[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n",
        )
        .unwrap();
        std::fs::write(root.join("app/src/lib.rs"), "").unwrap();
        let p = &cargo::packages(&root)[0];
        let d = dependencies(&root, p);
        let seen: Vec<(&str, &str, &str, &str, bool)> = d
            .iter()
            .map(|d| (d.name.as_str(), d.krate.as_str(), d.wanted.as_str(), d.kind, d.registry))
            .collect();
        assert_eq!(
            seen,
            [
                ("anyhow", "anyhow", "1.0.90", "", true),
                ("http", "ureq", "0.4 (workspace)", "", true),
                ("local", "local", "path ../local", "", false),
                ("rng", "rand", "0.7", "", true),
                ("serde", "serde", "1", "", true),
                ("shared", "shared", "2.1 (workspace)", "", true),
                ("libc", "libc", "0.2", "", true),
                ("insta", "insta", "1", "dev", true),
            ]
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
