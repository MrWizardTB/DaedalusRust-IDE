//! What a Cargo project is made of, read from its files alone (nothing is run): the
//! packages of the workspace, their targets, and which target and module a file is.
//! Cargo's own rules for where targets are found are followed (the "auto" targets of
//! src/main.rs, src/bin, examples, tests and benches, and those named in Cargo.toml).

use std::path::{Path, PathBuf};

use toml::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Lib,
    Bin,
    Example,
    Test,
    Bench,
}

impl Kind {
    /// Cargo's option that chooses a target of this kind.
    pub fn option(self) -> &'static str {
        match self {
            Kind::Lib => "--lib",
            Kind::Bin => "--bin",
            Kind::Example => "--example",
            Kind::Test => "--test",
            Kind::Bench => "--bench",
        }
    }

    fn table(self) -> &'static str {
        match self {
            Kind::Lib => "lib",
            Kind::Bin => "bin",
            Kind::Example => "example",
            Kind::Test => "test",
            Kind::Bench => "bench",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Kind::Lib | Kind::Bin => "src/bin",
            Kind::Example => "examples",
            Kind::Test => "tests",
            Kind::Bench => "benches",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub kind: Kind,
    pub name: String,
    /// Its first file, from the project folder.
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    /// From the project folder; empty for the project folder itself.
    pub dir: PathBuf,
    pub targets: Vec<Target>,
}

impl Package {
    pub fn lib(&self) -> Option<&Target> {
        self.targets.iter().find(|t| t.kind == Kind::Lib)
    }

    pub fn bins(&self) -> impl Iterator<Item = &Target> {
        self.targets.iter().filter(|t| t.kind == Kind::Bin)
    }
}

fn read(path: &Path) -> Option<Value> {
    std::fs::read_to_string(path)
        .ok()?
        .parse::<toml::Table>()
        .ok()
        .map(Value::Table)
}

/// The packages of the project at `root`: the one of its Cargo.toml, and the members of
/// its workspace. Empty when it is not a Cargo project.
pub fn packages(root: &Path) -> Vec<Package> {
    let Some(top) = read(&root.join("Cargo.toml")) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    if top.get("package").is_some() {
        dirs.push(PathBuf::new());
    }
    if let Some(ws) = top.get("workspace") {
        let excluded: Vec<PathBuf> = strings(ws.get("exclude")).into_iter().map(PathBuf::from).collect();
        for m in strings(ws.get("members")) {
            for d in expand(root, &m) {
                if !dirs.contains(&d) && !excluded.contains(&d) && root.join(&d).join("Cargo.toml").is_file() {
                    dirs.push(d);
                }
            }
        }
    }
    dirs.into_iter().filter_map(|d| package(root, &d)).collect()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// A member, which may end in a `*` of folders ("crates/*").
fn expand(root: &Path, member: &str) -> Vec<PathBuf> {
    let member = member.trim_end_matches('/');
    let Some(prefix) = member.strip_suffix("/*").or((member == "*").then_some("")) else {
        return vec![PathBuf::from(member)];
    };
    let mut out: Vec<PathBuf> = std::fs::read_dir(root.join(prefix))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| Path::new(prefix).join(e.file_name()))
        .collect();
    out.sort();
    out
}

fn package(root: &Path, dir: &Path) -> Option<Package> {
    let m = read(&root.join(dir).join("Cargo.toml"))?;
    let p = m.get("package")?;
    let name = p.get("name")?.as_str()?.to_string();
    let auto = |what: &str| p.get(what).and_then(Value::as_bool) != Some(false);
    let here = |rel: &str| root.join(dir).join(rel);
    let mut targets: Vec<Target> = Vec::new();
    let mut add = |t: Target| {
        // A file is one target: one named in Cargo.toml keeps it from being found again.
        if !targets
            .iter()
            .any(|o| (o.kind == t.kind && o.name == t.name) || o.path == t.path)
        {
            targets.push(t);
        }
    };
    // The targets named in Cargo.toml come first: they win over the found ones.
    if let Some(lib) = m.get("lib") {
        let path = lib.get("path").and_then(Value::as_str).unwrap_or("src/lib.rs");
        if here(path).is_file() {
            let n = lib
                .get("name")
                .and_then(Value::as_str)
                .map_or_else(|| name.replace('-', "_"), str::to_string);
            add(Target {
                kind: Kind::Lib,
                name: n,
                path: dir.join(path),
            });
        }
    }
    for kind in [Kind::Bin, Kind::Example, Kind::Test, Kind::Bench] {
        for t in m.get(kind.table()).and_then(Value::as_array).into_iter().flatten() {
            let Some(n) = t.get("name").and_then(Value::as_str) else {
                continue;
            };
            let path = t.get("path").and_then(Value::as_str).map(PathBuf::from).or_else(|| {
                let one = Path::new(kind.folder()).join(format!("{n}.rs"));
                let own = Path::new(kind.folder()).join(n).join("main.rs");
                [one, own].into_iter().find(|p| here(&p.to_string_lossy()).is_file())
            });
            // The package's own name for its main.rs.
            let path = path.or_else(|| (kind == Kind::Bin && n == name).then(|| PathBuf::from("src/main.rs")));
            if let Some(path) = path.filter(|p| root.join(dir).join(p).is_file()) {
                add(Target {
                    kind,
                    name: n.to_string(),
                    path: dir.join(path),
                });
            }
        }
    }
    if here("src/lib.rs").is_file() && m.get("lib").is_none() {
        add(Target {
            kind: Kind::Lib,
            name: name.replace('-', "_"),
            path: dir.join("src/lib.rs"),
        });
    }
    if auto("autobins") && here("src/main.rs").is_file() {
        add(Target {
            kind: Kind::Bin,
            name: name.clone(),
            path: dir.join("src/main.rs"),
        });
    }
    let found = [
        (Kind::Bin, "autobins"),
        (Kind::Example, "autoexamples"),
        (Kind::Test, "autotests"),
        (Kind::Bench, "autobenches"),
    ];
    for (kind, flag) in found {
        if !auto(flag) {
            continue;
        }
        let folder = here(kind.folder());
        let mut entries: Vec<_> = std::fs::read_dir(&folder).into_iter().flatten().flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            let path = e.path();
            let file_name = e.file_name().to_string_lossy().into_owned();
            let (n, file) = if path.is_dir() {
                (file_name.clone(), Path::new(&file_name).join("main.rs"))
            } else if let Some(stem) = file_name.strip_suffix(".rs") {
                (stem.to_string(), PathBuf::from(&file_name))
            } else {
                continue;
            };
            if folder.join(&file).is_file() {
                add(Target {
                    kind,
                    name: n,
                    path: dir.join(kind.folder()).join(file),
                });
            }
        }
    }
    targets.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
    Some(Package {
        name,
        dir: dir.to_path_buf(),
        targets,
    })
}

/// The package a file of the project (from the project folder) belongs to: the one in
/// the deepest folder that holds it.
pub fn package_of<'a>(packages: &'a [Package], file: &Path) -> Option<&'a Package> {
    packages
        .iter()
        .filter(|p| file.starts_with(&p.dir))
        .max_by_key(|p| p.dir.components().count())
}

/// The target a file is compiled in, and the path of its module there ("" for the
/// target's first file, "net::client" for src/net/client.rs).
pub fn target_of<'a>(package: &'a Package, file: &Path) -> Option<(&'a Target, String)> {
    if let Some(t) = package.targets.iter().find(|t| t.path == file) {
        return Some((t, String::new()));
    }
    let rel = file.strip_prefix(&package.dir).ok()?;
    // A file in the folder of a target of its own (src/bin/tool/, tests/api/).
    let owned = package
        .targets
        .iter()
        .filter(|t| t.path.file_name().is_some_and(|n| n == "main.rs"))
        .find(|t| {
            let folder = t.path.parent().unwrap_or(Path::new(""));
            t.kind != Kind::Lib && folder != package.dir.join("src") && file.starts_with(folder)
        });
    let target = match owned {
        Some(t) => t,
        None if rel.starts_with("src") => package
            .lib()
            .or_else(|| package.bins().find(|t| t.path == package.dir.join("src/main.rs")))?,
        None => return None,
    };
    let root = target.path.parent()?;
    let inside = file.strip_prefix(root).ok()?;
    Some((target, module_path(inside)))
}

/// `net/client.rs` and `net/client/mod.rs` are `net::client`.
fn module_path(inside: &Path) -> String {
    let mut parts: Vec<String> = inside
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if let Some(last) = parts.pop() {
        let stem = last.strip_suffix(".rs").unwrap_or(&last);
        if stem != "mod" {
            parts.push(stem.to_string());
        }
    }
    parts.join("::")
}

/// The file a test of a target is written in, found from its full name
/// ("net::client::tests::sends"): the module with the longest path that has a file.
/// Returns the file (from the project folder) and the groups and name inside it.
pub fn file_of_test(root: &Path, target_file: &Path, full: &str) -> (PathBuf, Vec<String>, String) {
    let parts: Vec<&str> = full.split("::").collect();
    let (name, modules) = parts.split_last().map_or((full, &[][..]), |(n, m)| (*n, m));
    let folder = target_file.parent().unwrap_or(Path::new(""));
    for k in (1..=modules.len()).rev() {
        let mut one = folder.to_path_buf();
        for m in &modules[..k] {
            one.push(m);
        }
        let own = one.join("mod.rs");
        one.set_extension("rs");
        for candidate in [one, own] {
            if root.join(&candidate).is_file() {
                let groups = modules[k..].iter().map(|s| (*s).to_string()).collect();
                return (candidate, groups, name.to_string());
            }
        }
    }
    let groups = modules.iter().map(|s| (*s).to_string()).collect();
    (target_file.to_path_buf(), groups, name.to_string())
}

/// What Cargo needs to build one target of a package: `-p name --bin x`.
pub fn select(packages: &[Package], package: &Package, target: &Target) -> Vec<String> {
    let mut out = Vec::new();
    if packages.len() > 1 {
        out.extend(["-p".to_string(), package.name.clone()]);
    }
    out.push(target.kind.option().to_string());
    if target.kind != Kind::Lib {
        out.push(target.name.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (p, text) in files {
            let to = root.join(p);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
        }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-rust-cargo-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        d
    }

    #[test]
    fn one_package_with_every_kind() {
        let root = temp("one");
        write(
            &root,
            &[
                ("Cargo.toml", "[package]\nname = \"shop-cart\"\nversion = \"0.1.0\"\n"),
                ("src/main.rs", "fn main() {}"),
                ("src/lib.rs", "pub mod net;"),
                ("src/net/mod.rs", "pub mod client;"),
                ("src/net/client.rs", ""),
                ("src/bin/tool.rs", "fn main() {}"),
                ("src/bin/big/main.rs", "mod part; fn main() {}"),
                ("src/bin/big/part.rs", ""),
                ("examples/demo.rs", "fn main() {}"),
                ("tests/api.rs", ""),
                ("benches/speed.rs", ""),
            ],
        );
        let ps = packages(&root);
        assert_eq!(ps.len(), 1);
        let p = &ps[0];
        let names: Vec<(Kind, &str)> = p.targets.iter().map(|t| (t.kind, t.name.as_str())).collect();
        assert_eq!(
            names,
            [
                (Kind::Lib, "shop_cart"),
                (Kind::Bin, "big"),
                (Kind::Bin, "shop-cart"),
                (Kind::Bin, "tool"),
                (Kind::Example, "demo"),
                (Kind::Test, "api"),
                (Kind::Bench, "speed"),
            ]
        );
        let of = |f: &str| target_of(p, Path::new(f)).map(|(t, m)| (t.name.clone(), m));
        assert_eq!(
            of("src/net/client.rs"),
            Some(("shop_cart".into(), "net::client".into()))
        );
        assert_eq!(of("src/net/mod.rs"), Some(("shop_cart".into(), "net".into())));
        assert_eq!(of("src/main.rs"), Some(("shop-cart".into(), String::new())));
        assert_eq!(of("src/bin/big/part.rs"), Some(("big".into(), "part".into())));
        assert_eq!(of("tests/api.rs"), Some(("api".into(), String::new())));
        assert_eq!(of("build.rs"), None);
        let lib = Path::new("src/lib.rs");
        assert_eq!(
            file_of_test(&root, lib, "net::client::tests::sends"),
            (
                PathBuf::from("src/net/client.rs"),
                vec!["tests".to_string()],
                "sends".into()
            )
        );
        assert_eq!(
            file_of_test(&root, lib, "tests::adds"),
            (PathBuf::from("src/lib.rs"), vec!["tests".to_string()], "adds".into())
        );
        assert_eq!(select(&ps, p, &p.targets[3]), ["--bin", "tool"]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_workspace_of_members() {
        let root = temp("ws");
        write(
            &root,
            &[
                (
                    "Cargo.toml",
                    "[workspace]\nmembers = [\"crates/*\", \"app\"]\nexclude = [\"crates/old\"]\n",
                ),
                (
                    "app/Cargo.toml",
                    "[package]\nname = \"app\"\n[[bin]]\nname = \"serve\"\npath = \"src/main.rs\"\n",
                ),
                ("app/src/main.rs", "fn main() {}"),
                (
                    "crates/core/Cargo.toml",
                    "[package]\nname = \"core-x\"\n[lib]\nname = \"corex\"\n",
                ),
                ("crates/core/src/lib.rs", ""),
                ("crates/old/Cargo.toml", "[package]\nname = \"old\"\n"),
                ("crates/notes/README.md", ""),
            ],
        );
        let ps = packages(&root);
        let names: Vec<&str> = ps.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["core-x", "app"]);
        assert_eq!(ps[0].targets[0].name, "corex");
        // The bin named in Cargo.toml takes main.rs: there is no second bin "app".
        let bins: Vec<&str> = ps[1].bins().map(|t| t.name.as_str()).collect();
        assert_eq!(bins, ["serve"]);
        let p = package_of(&ps, Path::new("app/src/main.rs")).unwrap();
        assert_eq!(select(&ps, p, &p.targets[0]), ["-p", "app", "--bin", "serve"]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn not_cargo() {
        assert!(packages(Path::new("/nowhere/at/all")).is_empty());
    }
}
