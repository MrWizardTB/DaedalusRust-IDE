//! Rust's tests for the Tests window: where they are written (the marks beside them),
//! and what the helper found when it ran them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use daedalus_ui::platform::ext::{Outcome, TestCase, TestMark, TestReport};
use serde_json::Value;

use crate::cargo;

/// The text with comments and the insides of strings and characters made spaces, so
/// that braces and words in them are not taken for code. Lines stay where they are.
fn code_only(text: &str) -> String {
    let b: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < b.len() && b[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < b.len() {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(b[i]));
                    i += 1;
                }
            }
        } else if c == 'r' && (next == Some('"') || (next == Some('#') && raw_start(&b, i + 1))) {
            // A raw string: r"…", r#"…"#.
            let mut hashes = 0;
            let mut j = i + 1;
            while b.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            out.push_str(&" ".repeat(j - i + 1));
            i = j + 1;
            while i < b.len() {
                if b[i] == '"' && (0..hashes).all(|h| b.get(i + 1 + h) == Some(&'#')) {
                    out.push_str(&" ".repeat(hashes + 1));
                    i += hashes + 1;
                    break;
                }
                out.push(blank(b[i]));
                i += 1;
            }
        } else if c == '"' {
            out.push(' ');
            i += 1;
            while i < b.len() && b[i] != '"' {
                if b[i] == '\\' && i + 1 < b.len() {
                    out.push(' ');
                    i += 1;
                }
                out.push(blank(b[i]));
                i += 1;
            }
            out.push(' ');
            i += 1;
        } else if c == '\'' && is_char(&b, i) {
            // 'x' or '\n'; a lifetime ('a) is code.
            let end = if b[i + 1] == '\\' {
                (i + 3..b.len().min(i + 12)).find(|&j| b[j] == '\'').unwrap_or(i + 2)
            } else {
                i + 2
            };
            out.push_str(&" ".repeat(end - i + 1));
            i = end + 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn raw_start(b: &[char], mut i: usize) -> bool {
    while b.get(i) == Some(&'#') {
        i += 1;
    }
    b.get(i) == Some(&'"')
}

fn is_char(b: &[char], i: usize) -> bool {
    matches!((b.get(i + 1), b.get(i + 2)), (Some('\\'), _) | (Some(_), Some('\'')))
}

fn ident_after<'a>(line: &'a str, word: &str) -> Option<(usize, &'a str)> {
    let mut from = 0;
    while let Some(at) = line[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        let before_ok = start == 0
            || !line[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let rest = &line[end..];
        if before_ok && rest.starts_with(char::is_whitespace) {
            let name = rest.trim_start();
            let len = name
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(name.len());
            if len > 0 {
                return Some((end + (rest.len() - name.len()), &name[..len]));
            }
        }
        from = end;
    }
    None
}

/// Whether an attribute (what is between `#[` and `]`) makes the next fn a test.
fn is_test_attribute(attr: &str) -> bool {
    let path = attr.split(['(', ' ', '=']).next().unwrap_or_default().trim();
    let last = path.rsplit("::").next().unwrap_or_default();
    last == "test"
        || matches!(
            path,
            "rstest" | "test_case" | "test_case::test_case" | "wasm_bindgen_test" | "quickcheck" | "proptest"
        )
}

/// The tests written in a file, and the modules that hold them.
pub fn marks(text: &str) -> Vec<TestMark> {
    let code = code_only(text);
    let mut out: Vec<TestMark> = Vec::new();
    // Open modules: name, the depth of braces inside them, and the line they start on.
    let mut mods: Vec<(String, i32, usize)> = Vec::new();
    let mut depth = 0i32;
    let mut pending = false;
    for (n, line) in code.lines().enumerate() {
        let mut rest = line;
        while let Some(at) = rest.find("#[") {
            let after = &rest[at + 2..];
            let end = after.find(']').unwrap_or(after.len());
            if is_test_attribute(&after[..end]) {
                pending = true;
            }
            rest = &after[end..];
        }
        let groups = || mods.iter().map(|m| m.0.clone()).collect::<Vec<_>>();
        if let Some((_, name)) = ident_after(line, "fn") {
            if pending {
                out.push(TestMark {
                    line: n,
                    groups: groups(),
                    name: name.to_string(),
                    group: false,
                    filled: false,
                });
            }
            pending = false;
        }
        let module = ident_after(line, "mod").map(|(at, name)| (at, name.to_string()));
        for (i, c) in line.char_indices() {
            match c {
                '{' => {
                    depth += 1;
                    if let Some((at, name)) = &module
                        && i > *at
                        && mods.last().is_none_or(|m| m.1 < depth)
                        && !mods.iter().any(|m| m.1 == depth)
                    {
                        mods.push((name.clone(), depth, n));
                    }
                }
                '}' => {
                    if mods.last().is_some_and(|m| m.1 == depth) {
                        mods.pop();
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        // A module opened on this line is known now; record it as a group with tests later.
        if let Some(m) = mods.last()
            && m.2 == n
        {
            out.push(TestMark {
                line: n,
                groups: mods[..mods.len() - 1].iter().map(|m| m.0.clone()).collect(),
                name: m.0.clone(),
                group: true,
                filled: false,
            });
        }
    }
    // Only the modules with tests in them.
    let tests: Vec<Vec<String>> = out.iter().filter(|m| !m.group).map(|m| m.groups.clone()).collect();
    out.retain(|m| {
        if !m.group {
            return true;
        }
        let mut path = m.groups.clone();
        path.push(m.name.clone());
        tests.iter().any(|g| g.starts_with(&path))
    });
    out.sort_by_key(|m| m.line);
    out
}

/// "src/store/mod.rs:52:9" in a panic's words: the place, from the project folder.
fn failed_at(root: &Path, message: &str) -> Option<(PathBuf, usize)> {
    let at = message.find("panicked at ")? + "panicked at ".len();
    let place = message[at..].split([':', '\n']).collect::<Vec<_>>();
    let (file, line) = (place.first()?, place.get(1)?.trim().parse::<usize>().ok()?);
    let path = PathBuf::from(file);
    let path = if path.is_absolute() { path } else { root.join(path) };
    path.starts_with(root).then(|| (path, line.saturating_sub(1)))
}

/// What the helper wrote of a run: every test it ran, in the file it is written in.
pub fn read(report: &Path, root: &Path) -> Option<Result<TestReport, String>> {
    let text = std::fs::read_to_string(report).ok()?;
    let v: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => return Some(Err(format!("The results could not be read: {e}"))),
    };
    let mut r = TestReport::default();
    if v["built"] == false {
        r.errors
            .push((None, "The tests did not build. The errors are in the output.".into()));
        return Some(Ok(r));
    }
    // The marks of each file, read once, for the line each test is written on.
    let mut marks_of: HashMap<PathBuf, Vec<TestMark>> = HashMap::new();
    for run in v["runs"].as_array().into_iter().flatten() {
        let src = PathBuf::from(run["src_path"].as_str().unwrap_or_default());
        let target_file = src.strip_prefix(root).map(Path::to_path_buf).unwrap_or(src);
        for e in run["events"].as_array().into_iter().flatten() {
            if e["type"] != "test" {
                continue;
            }
            let outcome = match e["event"].as_str() {
                Some("ok") => Outcome::Passed,
                Some("failed" | "timeout") => Outcome::Failed,
                Some("ignored") => Outcome::Skipped,
                _ => continue,
            };
            let full = e["name"].as_str().unwrap_or_default();
            let (file, groups, name) = cargo::file_of_test(root, &target_file, full);
            let file = root.join(file);
            let marks = marks_of
                .entry(file.clone())
                .or_insert_with(|| std::fs::read_to_string(&file).map(|t| marks(&t)).unwrap_or_default());
            let line = marks
                .iter()
                .find(|m| !m.group && m.name == name && m.groups == groups)
                .map(|m| m.line);
            let message = e["stdout"].as_str().unwrap_or_default().trim().to_string();
            r.cases.push(TestCase {
                failed_at: (outcome == Outcome::Failed)
                    .then(|| failed_at(root, &message))
                    .flatten(),
                file,
                groups,
                name,
                project: String::new(),
                line,
                outcome,
                millis: e["exec_time"].as_f64().map(|s| s * 1000.0),
                message,
            });
        }
    }
    Some(Ok(r))
}

/// libtest's filters for tests picked by hand: the full names, exact, or the
/// path of a module, which takes all inside it.
pub fn filters(module: &str, picks: &[(Vec<String>, String, bool)]) -> Vec<String> {
    let mut out = Vec::new();
    let mut exact = true;
    for (groups, name, group) in picks {
        let mut parts: Vec<&str> = Vec::new();
        if !module.is_empty() {
            parts.push(module);
        }
        parts.extend(groups.iter().map(String::as_str));
        parts.push(name);
        let full = parts.join("::");
        if *group {
            exact = false;
            out.push(format!("{full}::"));
        } else {
            out.push(full);
        }
    }
    if exact {
        out.push("--exact".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r##"
pub fn add(a: u32) -> u32 { a } // not a test: { braces } in comments

/// fn hidden() in a doc { comment
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds() {
        let s = "a } string { with fn fake()";
        assert_eq!(add(1), 1);
    }

    #[tokio::test]
    async fn waits() {}

    fn helper() -> char { '{' }

    mod deeper {
        #[test]
        #[should_panic(expected = "boom")]
        fn panics() { panic!("boom") }
    }

    mod empty {
        fn nothing() {}
    }
}

#[test] fn on_one_line() { let r = r#"}"#; }
"##;

    #[test]
    fn finds_tests_and_their_modules() {
        let m = marks(FILE);
        let seen: Vec<(usize, String, bool)> = m
            .iter()
            .map(|t| (t.line, format!("{}::{}", t.groups.join("::"), t.name), t.group))
            .collect();
        assert_eq!(
            seen,
            [
                (5, "::tests".into(), true),
                (9, "tests::adds".into(), false),
                (15, "tests::waits".into(), false),
                (19, "tests::deeper".into(), true),
                (22, "tests::deeper::panics".into(), false),
                (30, "::on_one_line".into(), false),
            ]
        );
    }

    #[test]
    fn code_only_keeps_lines() {
        let c = code_only(FILE);
        assert_eq!(c.lines().count(), FILE.lines().count());
        assert!(!c.contains("fake"));
        assert!(c.contains("fn adds"));
    }

    #[test]
    fn filters_for_picks() {
        let one = vec![(vec!["tests".to_string()], "adds".to_string(), false)];
        assert_eq!(filters("store", &one), ["store::tests::adds", "--exact"]);
        let group = vec![(Vec::new(), "tests".to_string(), true)];
        assert_eq!(filters("", &group), ["tests::"]);
    }

    #[test]
    fn reads_a_report() {
        let root = std::env::temp_dir().join(format!("daedalus-rust-report-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src/store")).unwrap();
        std::fs::write(
            root.join("src/lib.rs"),
            "pub mod store;\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn coins() {}\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/store/mod.rs"),
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds() {}\n}\n",
        )
        .unwrap();
        let report = root.join("report.json");
        let src = root.join("src/lib.rs");
        let panic = "\nthread 'store::tests::adds' panicked at src/store/mod.rs:4:9:\nassertion failed\n";
        std::fs::write(
            &report,
            serde_json::json!({"built": true, "runs": [{"kind": "lib", "name": "x", "src_path": src, "events": [
                {"type": "suite", "event": "started", "test_count": 2},
                {"type": "test", "event": "ok", "name": "tests::coins", "exec_time": 0.002},
                {"type": "test", "event": "failed", "name": "store::tests::adds", "stdout": panic},
            ]}]})
            .to_string(),
        )
        .unwrap();
        let r = read(&report, &root).expect("written").expect("read");
        assert_eq!(r.cases.len(), 2);
        let coins = &r.cases[0];
        assert_eq!(
            (coins.file.clone(), coins.line, coins.outcome),
            (src, Some(4), Outcome::Passed)
        );
        assert_eq!(coins.millis, Some(2.0));
        let adds = &r.cases[1];
        assert_eq!(adds.file, root.join("src/store/mod.rs"));
        assert_eq!(
            (adds.groups.clone(), adds.name.as_str()),
            (vec!["tests".to_string()], "adds")
        );
        assert_eq!(adds.failed_at, Some((root.join("src/store/mod.rs"), 3)));
        std::fs::write(&report, r#"{"built": false, "runs": []}"#).unwrap();
        assert_eq!(read(&report, &root).unwrap().unwrap().errors.len(), 1);
        std::fs::remove_dir_all(&root).ok();
    }
}
