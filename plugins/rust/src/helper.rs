//! What this program does for the IDE when it is started for it, in the Run or Debug
//! window: it builds with Cargo (whose words show as they come), then
//!
//! - `--daedalus-rust-tests REPORT CARGO_ARGS… -- TEST_ARGS…` runs each test program
//!   that was built, writes what libtest says of each test into REPORT (for the
//!   Tests window) and shows it as `cargo test` would;
//! - `--daedalus-rust-debug CARGO_ARGS… -- PROGRAM_ARGS…` starts gdb on the program
//!   that was built and lets the IDE speak the Debug Adapter Protocol to it through a
//!   socket it names in a line of its own (`Daedalus debugger: PATH`); what the program
//!   prints is shown here.
//!
//! Everything it starts stays in its process group, so stopping the run ends them all.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

pub const TESTS: &str = "--daedalus-rust-tests";
pub const DEBUG: &str = "--daedalus-rust-debug";
/// The line that says where the debugger listens.
pub const LISTENING: &str = "Daedalus debugger: ";

pub fn main(args: &[String]) -> Option<i32> {
    match args.first().map(String::as_str) {
        Some(TESTS) => Some(tests(&args[1..])),
        Some(DEBUG) => Some(debug(&args[1..])),
        _ => None,
    }
}

fn split(args: &[String]) -> (&[String], &[String]) {
    match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[]),
    }
}

/// A program that Cargo built.
#[derive(Debug)]
struct Built {
    executable: PathBuf,
    kind: String,
    name: String,
    src_path: PathBuf,
    manifest_dir: PathBuf,
    test: bool,
}

/// Runs Cargo with `args`, its messages as JSON on its output (the errors are written
/// for people, on its errors, which go straight to the window), and returns the
/// programs it made, or `None` when the build failed.
fn build(args: &[String]) -> Option<Vec<Built>> {
    let mut c = Command::new("cargo");
    c.args(args)
        .arg("--message-format=json-render-diagnostics")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Cargo did not start: {e}. Install Rust from rustup.rs.");
            return None;
        }
    };
    let mut built = Vec::new();
    let out = BufReader::new(child.stdout.take()?);
    for line in out.lines().map_while(Result::ok) {
        let Ok(m) = serde_json::from_str::<Value>(&line) else {
            // A build script's own words.
            println!("{line}");
            continue;
        };
        if m["reason"] == "compiler-artifact"
            && let Some(exe) = m["executable"].as_str()
        {
            let kinds: Vec<String> = m["target"]["kind"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|k| k.as_str().map(str::to_string))
                .collect();
            let manifest = PathBuf::from(m["manifest_path"].as_str().unwrap_or_default());
            built.push(Built {
                executable: exe.into(),
                kind: kinds.first().cloned().unwrap_or_default(),
                name: m["target"]["name"].as_str().unwrap_or_default().into(),
                src_path: m["target"]["src_path"].as_str().unwrap_or_default().into(),
                manifest_dir: manifest.parent().map(Path::to_path_buf).unwrap_or_default(),
                test: m["profile"]["test"] == true,
            });
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    ok.then_some(built)
}

// ---- tests ------------------------------------------------------------------

fn tests(args: &[String]) -> i32 {
    let Some((report, rest)) = args.split_first() else {
        return 2;
    };
    let report = PathBuf::from(report);
    let (cargo_args, test_args) = split(rest);
    let mut all = vec!["test".to_string(), "--no-run".to_string()];
    all.extend(cargo_args.iter().cloned());
    let Some(built) = build(&all) else {
        write_report(&report, &json!({"built": false, "runs": []}));
        return 101;
    };
    let mut runs = Vec::new();
    let mut failed = false;
    for b in built.iter().filter(|b| b.test) {
        let (events, ok) = run_tests(b, test_args);
        failed |= !ok;
        runs.push(json!({
            "kind": b.kind,
            "name": b.name,
            "src_path": b.src_path,
            "events": events,
        }));
    }
    if runs.is_empty() {
        println!("There are no tests to run here.");
    }
    write_report(&report, &json!({"built": true, "runs": runs}));
    if failed { 101 } else { 0 }
}

fn write_report(to: &Path, report: &Value) {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).ok();
    }
    if let Err(e) = std::fs::write(to, report.to_string()) {
        eprintln!("The results could not be kept: {}: {e}", to.display());
    }
}

/// Runs one test program as Cargo does (in its package's folder), with libtest's
/// results as JSON, and says them as `cargo test` would.
fn run_tests(b: &Built, test_args: &[String]) -> (Vec<Value>, bool) {
    let what = match b.kind.as_str() {
        "lib" | "bin" | "proc-macro" => "unittests",
        _ => "tests",
    };
    let shown = b.src_path.strip_prefix(&b.manifest_dir).unwrap_or(&b.src_path);
    println!(
        "\n     \x1b[1;32mRunning\x1b[0m {what} {} ({})",
        shown.display(),
        b.executable.display()
    );
    let mut c = Command::new(&b.executable);
    c.args(["-Z", "unstable-options", "--format", "json", "--report-time"])
        .args(test_args)
        // libtest's JSON is for nightly; this lets a stable test program give it.
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_MANIFEST_DIR", &b.manifest_dir)
        .current_dir(&b.manifest_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => {
            println!("It did not start: {e}");
            return (Vec::new(), false);
        }
    };
    let mut events = Vec::new();
    let mut failures = Vec::new();
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let Ok(e) = serde_json::from_str::<Value>(&line) else {
                println!("{line}");
                continue;
            };
            say(&e, &mut failures);
            events.push(e);
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    (events, ok)
}

fn say(e: &Value, failures: &mut Vec<(String, String)>) {
    let name = e["name"].as_str().unwrap_or_default();
    match (e["type"].as_str(), e["event"].as_str()) {
        (Some("suite"), Some("started")) => {
            let n = e["test_count"].as_u64().unwrap_or(0);
            println!("\nrunning {n} test{}", if n == 1 { "" } else { "s" });
        }
        (Some("test"), Some("ok")) => println!("test {name} ... \x1b[32mok\x1b[0m"),
        (Some("test"), Some("ignored")) => println!("test {name} ... \x1b[33mignored\x1b[0m"),
        (Some("test"), Some("failed" | "timeout")) => {
            println!("test {name} ... \x1b[31mFAILED\x1b[0m");
            failures.push((name.into(), e["stdout"].as_str().unwrap_or_default().into()));
        }
        (Some("bench"), _) => println!("test {name} ... bench: {}", e["median"]),
        (Some("suite"), Some(end @ ("ok" | "failed"))) => {
            if !failures.is_empty() {
                println!("\nfailures:");
                for (n, out) in failures.drain(..) {
                    println!("\n---- {n} stdout ----\n{}", out.trim_end());
                }
            }
            let word = if end == "ok" {
                "\x1b[32mok\x1b[0m"
            } else {
                "\x1b[31mFAILED\x1b[0m"
            };
            println!(
                "\ntest result: {word}. {} passed; {} failed; {} ignored; {} measured; {} filtered out",
                e["passed"], e["failed"], e["ignored"], e["measured"], e["filtered_out"]
            );
        }
        _ => {}
    }
}

// ---- the debugger -------------------------------------------------------------

/// gdb with Rust's own printers, which show a `String` or a `Vec` as one: the
/// toolchain's `rust-gdb` if there is one.
fn gdb() -> Command {
    let found = |name: &str| {
        std::env::var_os("PATH")
            .into_iter()
            .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    };
    let mut c = Command::new(found("rust-gdb").unwrap_or_else(|| PathBuf::from("gdb")));
    // No questions on its own terminal: the protocol is all it speaks.
    c.args([
        "-q",
        "-nx",
        "-iex",
        "set debuginfod enabled off",
        "-iex",
        "set pagination off",
        // The program starts by itself, not through $SHELL: a shell that is missing,
        // slow or says things at start would keep it from starting. Its arguments are
        // given as they are, with nothing expanded.
        "-iex",
        "set startup-with-shell off",
    ]);
    c
}

/// gdb speaks the protocol from version 14.
fn gdb_version_ok() -> Result<(), String> {
    let out = Command::new("gdb")
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "gdb was not found. Install it (sudo apt install gdb) to debug Rust programs.".to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let major = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().last())
        .and_then(|v| v.split('.').next())
        .and_then(|m| m.parse::<u32>().ok())
        .unwrap_or(0);
    if major >= 14 {
        Ok(())
    } else {
        Err(format!(
            "The debugger needs gdb 14 or newer; this one is: {}",
            text.lines().next().unwrap_or("unknown")
        ))
    }
}

/// Where the socket goes: the user's own runtime folder when there is one.
fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    dir.join(format!("daedalus-rust-debug-{}.sock", std::process::id()))
}

fn debug(args: &[String]) -> i32 {
    let (cargo_args, _program_args) = split(args);
    if let Err(e) = gdb_version_ok() {
        eprintln!("{e}");
        return 1;
    }
    let Some(built) = build(cargo_args) else {
        return 101;
    };
    let tests = cargo_args.first().is_some_and(|a| a == "test");
    let Some(program) = built
        .iter()
        .rev()
        .find(|b| b.test == tests && !b.executable.as_os_str().is_empty())
    else {
        eprintln!("Nothing that can be debugged was built.");
        return 1;
    };
    serve(&program.executable)
}

#[cfg(unix)]
fn serve(program: &Path) -> i32 {
    use std::os::unix::net::UnixListener;
    let path = socket_path();
    std::fs::remove_file(&path).ok();
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("The debugger could not listen at {}: {e}", path.display());
            return 1;
        }
    };
    println!("{LISTENING}{}", path.display());
    std::io::stdout().flush().ok();
    let accepted = listener.accept();
    std::fs::remove_file(&path).ok();
    let Ok((socket, _)) = accepted else {
        return 1;
    };
    let mut gdb = gdb();
    // In the Run window the program gets its terminal: it prints there as it would
    // anywhere, and can be typed to.
    let tty = own_terminal();
    if let Some(t) = &tty {
        gdb.arg("-iex").arg(format!("set inferior-tty {}", t.display()));
    }
    let mut gdb = match gdb
        .arg("-i=dap")
        .arg(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(g) => g,
        Err(e) => {
            eprintln!("gdb did not start: {e}");
            return 1;
        }
    };
    let (Some(mut to_gdb), Some(from_gdb)) = (gdb.stdin.take(), gdb.stdout.take()) else {
        return 1;
    };
    let mut from_ide = match socket.try_clone() {
        Ok(s) => s,
        Err(_) => return 1,
    };
    let gdb = std::sync::Arc::new(std::sync::Mutex::new(gdb));
    let ends = gdb.clone();
    // What the IDE asks goes to gdb as it is. (Not io::copy: from a socket to a pipe
    // it may hand the bytes to the kernel to move, which held them back.)
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        loop {
            match from_ide.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if to_gdb.write_all(&buf[..n]).and_then(|()| to_gdb.flush()).is_err() {
                        break;
                    }
                }
            }
        }
        // The IDE is gone: gdb would wait for it for ever.
        if let Ok(mut g) = ends.lock() {
            g.kill().ok();
        }
    });
    // What gdb answers goes to the IDE, and what the program prints is shown here.
    let mut to_ide = socket;
    let mut reader = BufReader::new(from_gdb);
    while let Some(body) = read_message(&mut reader) {
        if tty.is_none()
            && let Ok(m) = serde_json::from_slice::<Value>(&body)
            && m["event"] == "output"
            && matches!(m["body"]["category"].as_str(), Some("stdout" | "stderr"))
        {
            let text = m["body"]["output"].as_str().unwrap_or_default();
            if !gdb_note(text) {
                print!("{text}");
                std::io::stdout().flush().ok();
            }
        }
        let head = format!("Content-Length: {}\r\n\r\n", body.len());
        if to_ide
            .write_all(head.as_bytes())
            .and_then(|()| to_ide.write_all(&body))
            .is_err()
        {
            break;
        }
    }
    if let Ok(mut g) = gdb.lock() {
        g.kill().ok();
        g.wait().ok();
    }
    0
}

/// The terminal this program writes to, when it is one (the Run window's).
fn own_terminal() -> Option<PathBuf> {
    std::fs::read_link("/proc/self/fd/1")
        .ok()
        .filter(|p| p.starts_with("/dev/pts") || p.starts_with("/dev/tty"))
}

/// What gdb says of itself, which it sends as the program's output does.
fn gdb_note(text: &str) -> bool {
    [
        "Reading symbols from ",
        "Breakpoint ",
        "warning: ",
        "Using host libthread_db",
        "[Inferior ",
        "[Thread ",
        "[New Thread",
        "[Switching to",
        "Download failed",
    ]
    .iter()
    .any(|n| text.starts_with(n))
}

#[cfg(not(unix))]
fn serve(_: &Path) -> i32 {
    eprintln!("The debugger works on Linux and macOS only for now.");
    1
}

/// One message of the protocol: `Content-Length: N`, a blank line, N bytes.
pub fn read_message(r: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            if length.is_some() {
                break;
            }
            continue;
        }
        if let Some(n) = line.strip_prefix("Content-Length:") {
            length = n.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; length?];
    r.read_exact(&mut body).ok()?;
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_split_at_the_dashes() {
        let a: Vec<String> = ["test", "--lib", "--", "--exact", "x"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let (c, t) = split(&a);
        assert_eq!(c, ["test", "--lib"]);
        assert_eq!(t, ["--exact", "x"]);
        assert_eq!(split(&a[..2]).1.len(), 0);
    }

    #[test]
    fn gdb_notes_are_not_the_program() {
        assert!(gdb_note("Reading symbols from /x/hello...\n"));
        assert!(gdb_note("Breakpoint 1 at 0x15f87: file src/main.rs, line 9.\n"));
        assert!(!gdb_note("hello rust 3\n"));
    }

    #[test]
    fn messages_are_read_whole() {
        let text = b"Content-Length: 2\r\n\r\n{}Content-Length: 7\r\n\r\n{\"a\":1}";
        let mut r = BufReader::new(&text[..]);
        assert_eq!(read_message(&mut r).as_deref(), Some(&b"{}"[..]));
        assert_eq!(read_message(&mut r).as_deref(), Some(&b"{\"a\":1}"[..]));
        assert_eq!(read_message(&mut r), None);
    }
}
