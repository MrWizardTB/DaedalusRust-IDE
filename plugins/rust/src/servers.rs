//! rust-analyzer: the user's own when it works (it matches their toolchain), else the
//! one that comes with the IDE.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{Launch, ServerSpec};
use daedalus_ui::platform::process;
use daedalus_ui::platform::settings::Settings;
use serde_json::{Value, json};

/// The setting that says what checks the code on save: "check" or "clippy".
pub const CHECK: &str = "rust.check";

pub const MISSING: &str = "rust-analyzer was not found. Install it with: rustup component add rust-analyzer rust-src";

/// rustup puts a `rust-analyzer` on the PATH even when the component is not installed;
/// it only says so when it is run. Whether each program answers, asked once.
static WORKS: LazyLock<Mutex<HashMap<PathBuf, bool>>> = LazyLock::new(Default::default);

fn works(env: &Env, program: &Path) -> bool {
    if let Some(w) = WORKS.lock().ok().and_then(|m| m.get(program).copied()) {
        return w;
    }
    let l = Launch::new(program, &["--version"]);
    let w = process::output(env, &l, &env.home, Duration::from_secs(10))
        .is_ok_and(|out| out.trim_start().starts_with("rust-analyzer"));
    if let Ok(mut m) = WORKS.lock() {
        m.insert(program.to_path_buf(), w);
    }
    w
}

/// The rust-analyzer to use, if there is one that runs.
pub fn analyzer(env: &Env) -> Option<PathBuf> {
    let own = env.bundled(if cfg!(windows) {
        "rust-analyzer/rust-analyzer.exe"
    } else {
        "rust-analyzer/rust-analyzer"
    });
    env.find("rust-analyzer")
        .filter(|p| works(env, p))
        .or_else(|| own.filter(|p| works(env, p)))
}

/// Where the rust-analyzer in use comes from, in words.
pub fn analyzer_found(env: &Env) -> String {
    match analyzer(env) {
        Some(p) if env.bundled("").is_some_and(|b| p.starts_with(b)) => "Comes with the IDE".into(),
        Some(p) => format!("Found: {}", env.short(&p)),
        None => MISSING.into(),
    }
}

/// rust-analyzer's settings, the same at the start and whenever it asks.
pub fn config(check: &str) -> Value {
    let clippy = check == "clippy";
    json!({
        "check": {"command": if clippy { "clippy" } else { "check" }, "allTargets": true},
        "checkOnSave": true,
        "cargo": {"buildScripts": {"enable": true}, "allTargets": true},
        "procMacro": {"enable": true},
        "completion": {"autoimport": {"enable": true}, "callable": {"snippets": "fill_arguments"}},
        "imports": {"granularity": {"group": "module"}, "prefix": "self"},
        "inlayHints": {
            "typeHints": {"enable": true},
            "parameterHints": {"enable": true},
            "chainingHints": {"enable": true},
            "closureReturnTypeHints": {"enable": "with_block"},
            "lifetimeElisionHints": {"enable": "never"},
            "maxLength": 25
        },
        "lens": {"enable": false},
        "diagnostics": {"enable": true, "experimental": {"enable": false}},
        "files": {"excludeDirs": [".git", "target", "node_modules"]},
        "rustfmt": {"rangeFormatting": {"enable": false}},
        "hover": {"actions": {"enable": false}}
    })
}

/// The check read when the server last started, for when it asks for its settings.
static CHECK_NOW: Mutex<String> = Mutex::new(String::new());

fn check_setting(env: &Env) -> String {
    let c = Settings::load(&env.config)
        .plugin
        .get(CHECK)
        .cloned()
        .unwrap_or_else(|| "check".into());
    if let Ok(mut now) = CHECK_NOW.lock() {
        now.clone_from(&c);
    }
    c
}

pub fn all() -> Vec<ServerSpec> {
    vec![ServerSpec {
        id: "rust-analyzer",
        name: "rust-analyzer",
        languages: &["rust"],
        launch: |e| analyzer(e).map(|p| Launch::new(p, &[])),
        options: |e, _| config(&check_setting(e)),
        settings: |section| match section {
            "rust-analyzer" | "" => config(&CHECK_NOW.lock().map(|c| c.clone()).unwrap_or_default()),
            _ => Value::Null,
        },
        missing: MISSING,
        ..ServerSpec::default()
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clippy_or_check() {
        assert_eq!(config("clippy")["check"]["command"], "clippy");
        assert_eq!(config("check")["check"]["command"], "check");
        assert_eq!(config("anything")["check"]["command"], "check");
    }

    #[test]
    fn a_proxy_without_the_component_does_not_count() {
        // rustup's proxy answers like this when rust-analyzer is not installed.
        let dir = std::env::temp_dir().join(format!("daedalus-ra-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("rust-analyzer");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho \"error: Unknown binary 'rust-analyzer' in official toolchain\" >&2\nexit 1\n",
        )
        .unwrap();
        let ok = dir.join("ra-ok");
        std::fs::write(&ok, "#!/bin/sh\necho 'rust-analyzer 1.99.1 (58cf8f9c 2026-10-13)'\n").unwrap();
        for f in [&fake, &ok] {
            let _ = std::process::Command::new("chmod").arg("+x").arg(f).status();
        }
        let env = Env::new("RustTest");
        assert!(!works(&env, &fake));
        assert!(works(&env, &ok));
        std::fs::remove_dir_all(&dir).ok();
    }
}
