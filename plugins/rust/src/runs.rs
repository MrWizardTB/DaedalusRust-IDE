//! What can be run in a Rust project: Cargo's commands (each binary and example is
//! found), and tests, which show in the Tests window.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{DebugLaunch, Launch, RunConfig, RunType, TestMark, TestPick, TestReport};
use daedalus_ui::platform::project::Project;

use crate::cargo::{self, Kind, Package, Target};
use crate::{dap, helper, testing};

pub fn all() -> [Arc<dyn RunType>; 2] {
    // Tests first: a file with tests is run as tests.
    [Arc::new(Tests), Arc::new(Cargo)]
}

pub const NO_CARGO: &str = "Cargo was not found. Install Rust from rustup.rs, then start the IDE again.";

/// Words of a command line, with quotes for those that have spaces.
pub fn words(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut quote = None;
    let mut open = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                if !open {
                    out.push(String::new());
                    open = true;
                }
            }
            (None, c) if c.is_whitespace() => open = false,
            (_, c) => {
                if !open {
                    out.push(String::new());
                    open = true;
                }
                if let Some(w) = out.last_mut() {
                    w.push(c);
                }
            }
        }
    }
    out
}

pub fn cargo_launch(env: &Env, args: &[String]) -> Result<Launch, String> {
    let cargo = env.find("cargo").ok_or(NO_CARGO)?;
    let mut l = Launch::new(cargo, &[]);
    l.args.extend(args.iter().cloned());
    // Colours in the Run window, which is a terminal.
    l.env.push(("CARGO_TERM_COLOR".into(), "always".into()));
    Ok(l)
}

/// This program, started for its helper (see `helper.rs`).
fn helper_launch(env: &Env, args: Vec<String>) -> Result<Launch, String> {
    env.find("cargo").ok_or(NO_CARGO)?;
    let me = std::env::current_exe().map_err(|e| format!("This program cannot find itself: {e}"))?;
    let mut l = Launch::new(me, &[]);
    l.args = args;
    l.env.push(("CARGO_TERM_COLOR".into(), "always".into()));
    Ok(l)
}

/// A run of each binary and example, by its name.
fn run_config(packages: &[Package], p: &Package, t: &Target) -> RunConfig {
    let mut args = vec!["run".to_string()];
    args.extend(cargo::select(packages, p, t));
    let name = match t.kind {
        Kind::Example => format!("Run example {}", t.name),
        _ => format!("Run {}", t.name),
    };
    RunConfig {
        name,
        kind: "cargo".into(),
        target: args.join(" "),
        ..RunConfig::default()
    }
}

/// A command of Cargo.
struct Cargo;

impl RunType for Cargo {
    fn id(&self) -> &'static str {
        "cargo"
    }
    fn name(&self) -> &'static str {
        "Cargo"
    }
    fn icon(&self) -> &'static str {
        "rust"
    }
    fn target_label(&self) -> &'static str {
        "Cargo command, such as run --bin app"
    }
    fn debugs(&self) -> bool {
        true
    }

    fn detect(&self, p: &Project) -> Vec<RunConfig> {
        let packages = cargo::packages(&p.root);
        let mut out = Vec::new();
        for pk in &packages {
            for t in pk
                .targets
                .iter()
                .filter(|t| matches!(t.kind, Kind::Bin | Kind::Example))
            {
                out.push(run_config(&packages, pk, t));
            }
        }
        out
    }

    fn for_file(&self, p: &Project, file: &Path) -> Option<RunConfig> {
        let packages = cargo::packages(&p.root);
        let rel = p.relative(file);
        let pk = cargo::package_of(&packages, rel)?;
        let t = pk
            .targets
            .iter()
            .find(|t| t.path == rel && matches!(t.kind, Kind::Bin | Kind::Example))?;
        Some(run_config(&packages, pk, t))
    }

    fn launch(&self, c: &RunConfig, _: &Project, env: &Env) -> Result<Launch, String> {
        let mut args = words(&c.target);
        if args.is_empty() {
            return Err("Say which Cargo command to run, such as: run".into());
        }
        let extra = words(&c.args);
        if !extra.is_empty() {
            args.push("--".into());
            args.extend(extra);
        }
        cargo_launch(env, &args)
    }

    fn debug(&self, c: &RunConfig, p: &Project, env: &Env) -> Option<Result<DebugLaunch, String>> {
        let mut args = words(&c.target);
        if args.first().map(String::as_str) != Some("run") {
            return Some(Err("Only a program that cargo run starts can be debugged.".into()));
        }
        args[0] = "build".into();
        let mut all = vec![helper::DEBUG.to_string()];
        all.extend(args);
        let cwd = if c.dir.is_empty() {
            p.root.clone()
        } else {
            p.root.join(&c.dir)
        };
        Some(helper_launch(env, all).map(|launch| DebugLaunch {
            launch,
            debugger: Arc::new(dap::Gdb {
                args: words(&c.args),
                cwd,
            }),
        }))
    }
}

/// The tests of a file (the module it is), or of the whole project when no file is given.
struct Tests;

/// The target of a test file and its module path, with what Cargo needs to build it.
fn test_target(p: &Project, file: &str) -> Option<(Vec<String>, String)> {
    let packages = cargo::packages(&p.root);
    let rel = PathBuf::from(file);
    let pk = cargo::package_of(&packages, &rel)?;
    let (t, module) = cargo::target_of(pk, &rel)?;
    Some((cargo::select(&packages, pk, t), module))
}

fn report_file(env: &Env, c: &RunConfig) -> PathBuf {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("{}\0{}\0{}", c.name, c.target, c.args).bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    env.cache
        .join("tests")
        .join(format!("{}-{h:016x}.json", std::process::id()))
}

fn has_tests(text: &str) -> bool {
    text.contains("#[test]") || text.contains("::test]") || text.contains("::test(") || text.contains("#[rstest")
}

impl RunType for Tests {
    fn id(&self) -> &'static str {
        "cargo-test"
    }
    fn name(&self) -> &'static str {
        "Cargo tests"
    }
    fn icon(&self) -> &'static str {
        "rust"
    }
    fn target_label(&self) -> &'static str {
        "Test file, from the project folder; empty for all"
    }
    fn debugs(&self) -> bool {
        true
    }

    fn detect(&self, p: &Project) -> Vec<RunConfig> {
        if cargo::packages(&p.root).is_empty() {
            return Vec::new();
        }
        vec![RunConfig {
            name: "All tests".into(),
            kind: "cargo-test".into(),
            ..RunConfig::default()
        }]
    }

    fn for_file(&self, p: &Project, file: &Path) -> Option<RunConfig> {
        if file.extension().is_none_or(|e| e != "rs") {
            return None;
        }
        let rel = p.relative(file).to_string_lossy().into_owned();
        test_target(p, &rel)?;
        let text = std::fs::read_to_string(file).ok()?;
        let shown = file.file_name()?.to_string_lossy().into_owned();
        has_tests(&text).then(|| RunConfig {
            name: format!("Tests in {shown}"),
            kind: "cargo-test".into(),
            target: rel,
            ..RunConfig::default()
        })
    }

    fn launch(&self, c: &RunConfig, p: &Project, env: &Env) -> Result<Launch, String> {
        let report = report_file(env, c);
        // The results of a run before are gone first, so they are never shown again.
        std::fs::remove_file(&report).ok();
        let mut args = vec![helper::TESTS.to_string(), report.to_string_lossy().into_owned()];
        let target = c.target.trim();
        let mut filters = words(&c.args);
        if !target.is_empty() {
            let (select, module) =
                test_target(p, target).ok_or_else(|| format!("{target} is not part of a Cargo target."))?;
            args.extend(select);
            // The tests of this file only, when none were picked by hand.
            if filters.is_empty() && !module.is_empty() {
                filters.push(format!("{module}::"));
            }
        } else if cargo::packages(&p.root).len() > 1 {
            args.push("--workspace".into());
        }
        if !filters.is_empty() {
            args.push("--".into());
            args.extend(filters);
        }
        helper_launch(env, args)
    }

    fn tests(&self, _: &RunConfig, _: &Project) -> bool {
        true
    }

    fn report(&self, c: &RunConfig, p: &Project, env: &Env) -> Option<Result<TestReport, String>> {
        testing::read(&report_file(env, c), &p.root)
    }

    fn tests_in(&self, p: &Project, file: &Path, text: &str) -> Vec<TestMark> {
        if file.extension().is_none_or(|e| e != "rs") || !has_tests(text) {
            return Vec::new();
        }
        let rel = p.relative(file).to_string_lossy().into_owned();
        if test_target(p, &rel).is_none() {
            return Vec::new();
        }
        testing::marks(text)
    }

    fn only(&self, c: &RunConfig, p: &Project, tests: &[TestPick]) -> Option<RunConfig> {
        let first = tests.first()?;
        let rel = p.relative(&first.file).to_string_lossy().into_owned();
        let (_, module) = test_target(p, &rel)?;
        // All picks from one file: they share its target and module.
        let picks: Vec<(Vec<String>, String, bool)> = tests
            .iter()
            .filter(|t| t.file == first.file)
            .map(|t| (t.groups.clone(), t.name.clone(), t.group))
            .collect();
        let filters = testing::filters(&module, &picks);
        let name = match tests {
            [one] => one.name.clone(),
            _ => format!("{} tests in {}", picks.len(), first.file.file_name()?.to_string_lossy()),
        };
        Some(RunConfig {
            name,
            kind: c.kind.clone(),
            target: rel,
            args: filters
                .iter()
                .map(|f| if f.contains(' ') { format!("\"{f}\"") } else { f.clone() })
                .collect::<Vec<_>>()
                .join(" "),
            dir: c.dir.clone(),
            env: c.env.clone(),
            found: false,
            // The rest as the configuration has it: its options, variables and file of them.
            ..c.clone()
        })
    }

    fn debug(&self, c: &RunConfig, p: &Project, env: &Env) -> Option<Result<DebugLaunch, String>> {
        let target = c.target.trim();
        if target.is_empty() {
            return Some(Err(
                "Debug the tests of one file: open it and use the mark beside a test.".into(),
            ));
        }
        let Some((select, module)) = test_target(p, target) else {
            return Some(Err(format!("{target} is not part of a Cargo target.")));
        };
        let mut all = vec![helper::DEBUG.to_string(), "test".into(), "--no-run".into()];
        all.extend(select);
        let mut filters = words(&c.args);
        if filters.is_empty() && !module.is_empty() {
            filters.push(format!("{module}::"));
        }
        // One test at a time, its output not kept back, so a breakpoint is met as written.
        filters.extend(["--nocapture".into(), "--test-threads=1".into()]);
        let pk_dir = cargo::package_of(&cargo::packages(&p.root), Path::new(target)).map(|k| p.root.join(&k.dir));
        Some(helper_launch(env, all).map(|launch| DebugLaunch {
            launch,
            debugger: Arc::new(dap::Gdb {
                args: filters,
                cwd: pk_dir.unwrap_or_else(|| p.root.clone()),
            }),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_quoted_spaces() {
        assert_eq!(
            words("run --bin app -- \"a b\" c"),
            ["run", "--bin", "app", "--", "a b", "c"]
        );
    }

    fn project(name: &str, files: &[(&str, &str)]) -> Project {
        let root = std::env::temp_dir().join(format!("daedalus-rust-runs-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        for (p, text) in files {
            let to = root.join(p);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
        }
        Project::open(&root).expect("opens")
    }

    #[test]
    fn finds_what_runs() {
        let p = project(
            "detect",
            &[
                ("Cargo.toml", "[package]\nname = \"shelf\"\n"),
                ("src/main.rs", "fn main() {}"),
                (
                    "src/lib.rs",
                    "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {}\n}\n",
                ),
                ("src/store.rs", "pub fn x() {}"),
                ("examples/demo.rs", "fn main() {}"),
            ],
        );
        let names: Vec<(String, String)> = Cargo.detect(&p).into_iter().map(|c| (c.name, c.target)).collect();
        assert_eq!(
            names,
            [
                ("Run shelf".to_string(), "run --bin shelf".to_string()),
                ("Run example demo".to_string(), "run --example demo".to_string()),
            ]
        );
        let main = p.root.join("src/main.rs");
        assert_eq!(
            Cargo.for_file(&p, &main).map(|c| c.target),
            Some("run --bin shelf".into())
        );
        let lib = p.root.join("src/lib.rs");
        assert_eq!(Tests.for_file(&p, &lib).map(|c| c.name), Some("Tests in lib.rs".into()));
        assert!(Tests.for_file(&p, &p.root.join("src/store.rs")).is_none());
        let marks = Tests.tests_in(&p, &lib, &std::fs::read_to_string(&lib).unwrap());
        assert_eq!(marks.len(), 2);
        let one = Tests
            .only(
                &Tests.for_file(&p, &lib).unwrap(),
                &p,
                &[TestPick {
                    file: lib.clone(),
                    groups: vec!["tests".into()],
                    name: "a".into(),
                    line: Some(3),
                    group: false,
                }],
            )
            .expect("runs alone");
        assert_eq!((one.name.as_str(), one.args.as_str()), ("a", "tests::a --exact"));
        std::fs::remove_dir_all(&p.root).ok();
    }
}
