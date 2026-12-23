//! Newer versions of the crates a project depends on, from crates.io's index (the
//! same files Cargo reads: only the names of the crates are sent). A version is shown
//! when Cargo.toml's requirement leaves it out, so `cargo update` alone cannot reach it.

use std::collections::HashMap;
use std::path::PathBuf;

use daedalus_ui::ide::{Ide, Tone};
use daedalus_ui::platform::process;

use crate::{cargo, window};

#[derive(Default)]
pub struct Newest {
    root: Option<PathBuf>,
    /// Checked once by itself for each project; then when asked.
    pub asked: bool,
    pub busy: bool,
    /// Name: the newest version that is out (not yanked, not a pre-release).
    pub latest: HashMap<String, String>,
    pub error: String,
}

impl Newest {
    /// This project's, and nothing of another one.
    pub fn of(ide: &mut Ide) -> &mut Self {
        let root = ide.project.as_ref().map(|p| p.root.clone());
        let n = ide.part::<Newest>();
        if n.root != root {
            *n = Newest {
                root,
                ..Newest::default()
            };
        }
        n
    }
}

/// Where crates.io's index keeps a crate's versions.
pub fn index_path(name: &str) -> String {
    let n = name.to_lowercase();
    match n.len() {
        1 => format!("1/{n}"),
        2 => format!("2/{n}"),
        3 => format!("3/{}/{n}", &n[..1]),
        _ => format!("{}/{}/{n}", &n[..2], &n[2..4]),
    }
}

/// Numbers of a version: "1.2.3" is [1, 2, 3]; a missing part is 0.
fn numbers(v: &str) -> Option<[u64; 3]> {
    let v = v.trim().split(['-', '+']).next()?;
    let mut out = [0; 3];
    let mut parts = v.split('.');
    for slot in &mut out {
        if let Some(p) = parts.next() {
            *slot = p.trim().parse().ok()?;
        }
    }
    Some(out)
}

/// Whether Cargo's requirement leaves `latest` out (it is above what it allows).
pub fn leaves_out(wanted: &str, latest: &str) -> bool {
    let Some(l) = numbers(latest) else { return false };
    // Only the first part of "a, b" is looked at: what is above it is what matters.
    let first = wanted.split(',').next().unwrap_or_default().trim();
    let (op, rest) = match first {
        s if s.starts_with(">=") || s.starts_with("<=") => (&s[..2], &s[2..]),
        s if s.starts_with(['^', '~', '=', '>', '<']) => (&s[..1], &s[1..]),
        s => ("^", s),
    };
    let rest = rest.trim();
    if rest == "*" || rest.is_empty() || matches!(op, ">" | ">=") {
        return false;
    }
    let given = rest.split('.').filter(|p| !p.is_empty()).count();
    let Some(v) = numbers(rest) else { return false };
    let above = |upper: [u64; 3]| l >= upper;
    match op {
        "=" => l > v,
        "<" => l >= v,
        "<=" => l > v,
        "~" => match given {
            1 => above([v[0] + 1, 0, 0]),
            _ => above([v[0], v[1] + 1, 0]),
        },
        // Caret, the default: the first number that is not 0 stays.
        _ => match (v, given) {
            ([0, 0, _], 3) => above([0, 0, v[2] + 1]),
            ([0, _, _], n) if n >= 2 => above([0, v[1] + 1, 0]),
            _ => above([v[0] + 1, 0, 0]),
        },
    }
}

/// The newest of a crate's lines in the index.
fn newest_in(lines: &str) -> HashMap<String, String> {
    let mut best: HashMap<String, ([u64; 3], String)> = HashMap::new();
    for l in lines.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else {
            continue;
        };
        let (Some(name), Some(vers)) = (v["name"].as_str(), v["vers"].as_str()) else {
            continue;
        };
        if v["yanked"] == true || vers.contains('-') {
            continue;
        }
        let Some(n) = numbers(vers) else { continue };
        let e = best.entry(name.to_lowercase()).or_insert((n, vers.to_string()));
        if n > e.0 {
            *e = (n, vers.to_string());
        }
    }
    best.into_iter().map(|(k, (_, v))| (k, v)).collect()
}

/// Looks for newer versions of every crate the packages take from crates.io.
pub fn check(ide: &mut Ide) {
    let Some(p) = ide.project.clone() else { return };
    if !ide.trusted {
        return;
    }
    let mut names: Vec<String> = cargo::packages(&p.root)
        .iter()
        .flat_map(|pk| window::dependencies(&p.root, pk))
        .filter(|d| d.registry)
        .map(|d| d.krate)
        .collect();
    names.sort();
    names.dedup();
    let n = Newest::of(ide);
    n.asked = true;
    if n.busy || names.is_empty() {
        return;
    }
    n.busy = true;
    ide.jobs.run(
        move || {
            let urls: Vec<String> = names
                .iter()
                .map(|n| format!("https://index.crates.io/{}", index_path(n)))
                .collect();
            // One after another on one connection: with --parallel the files come out
            // mixed, and a line of one crate is cut into another's. "-w \n" ends each
            // file, whose last line has no end of its own.
            let mut args: Vec<&std::ffi::OsStr> = ["-sL", "--max-time", "60", "-w", "\n", "-A", "DaedalusRust"]
                .iter()
                .map(std::ffi::OsStr::new)
                .collect();
            args.extend(urls.iter().map(std::ffi::OsStr::new));
            let out = process::tool("curl", &args)?;
            let found = newest_in(&out);
            if found.is_empty() {
                return Err("crates.io did not answer.".to_string());
            }
            // Names as Cargo.toml writes them.
            Ok(names
                .into_iter()
                .filter_map(|n| found.get(&n.to_lowercase()).map(|v| (n, v.clone())))
                .collect::<HashMap<_, _>>())
        },
        |ide, r| {
            let n = Newest::of(ide);
            n.busy = false;
            match r {
                Ok(m) => {
                    n.latest = m;
                    n.error.clear();
                }
                Err(e) => n.error = e,
            }
        },
    );
}

/// Asked from the window's button: says so when there is nothing newer.
pub fn check_now(ide: &mut Ide) {
    if !ide.trusted {
        ide.dialogs.push(Box::new(daedalus_ui::dialogs::Trust));
        return;
    }
    if ide.env.find("curl").is_none() {
        ide.note(Tone::Warning, "Newer crates were not looked for", "This needs curl.");
        return;
    }
    check(ide);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_paths() {
        assert_eq!(index_path("a"), "1/a");
        assert_eq!(index_path("cc"), "2/cc");
        assert_eq!(index_path("syn"), "3/s/syn");
        assert_eq!(index_path("Serde"), "se/rd/serde");
    }

    #[test]
    fn requirements() {
        // Caret, written plainly.
        assert!(!leaves_out("1", "1.9.0"));
        assert!(leaves_out("1", "2.0.0"));
        assert!(!leaves_out("1.0.90", "1.0.100"));
        assert!(leaves_out("0.7", "0.8.1"));
        assert!(!leaves_out("0.7.2", "0.7.9"));
        assert!(leaves_out("0.0.3", "0.0.4"));
        assert!(!leaves_out("^4.5", "4.6.0"));
        // Tilde and exact.
        assert!(leaves_out("~1.2", "1.3.0"));
        assert!(!leaves_out("~1.2", "1.2.9"));
        assert!(leaves_out("=1.2.3", "1.2.4"));
        // Open above: nothing is left out.
        assert!(!leaves_out(">=1", "9.0.0"));
        assert!(!leaves_out("*", "9.0.0"));
    }

    #[test]
    fn newest_skips_yanked_and_pre_releases() {
        let lines = r#"{"name":"serde","vers":"1.0.100","yanked":false}
{"name":"serde","vers":"1.0.250","yanked":false}
{"name":"serde","vers":"1.0.260","yanked":true}
{"name":"serde","vers":"2.0.0-alpha.1","yanked":false}
not json at all
{"name":"syn","vers":"2.0.90","yanked":false}"#;
        let n = newest_in(lines);
        assert_eq!(n.get("serde").map(String::as_str), Some("1.0.250"));
        assert_eq!(n.get("syn").map(String::as_str), Some("2.0.90"));
    }
}
