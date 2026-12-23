//! The debugger, end to end: Daedalus Rust's own program builds a crate with Cargo and
//! serves gdb, and the plugin's debugger stops at a breakpoint, reads values, steps and
//! goes on to the end. Needs Cargo and gdb 14 or newer; without them it says so.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

use daedalus_plugin_rust::dap::Gdb;
use daedalus_plugin_rust::helper;
use daedalus_ui::platform::ext::{Breakpoint, DebugCommand, DebugEvent, Debugger, Step};

fn tools_here() -> bool {
    let ok = |p: &str| {
        Command::new(p)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    };
    ok("cargo") && ok("gdb")
}

#[test]
fn it_debugs_a_rust_program() {
    if !tools_here() {
        eprintln!("Cargo or gdb is not installed; not tested");
        return;
    }
    let dir = std::env::temp_dir().join(format!("daedalus-rust-dap-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"dbg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.rs"),
        "fn add(a: u32, b: u32) -> u32 {\n    let sum = a + b;\n    sum\n}\n\nfn main() {\n    let who = String::from(\"rust\");\n    println!(\"{} {}\", who, add(2, 40));\n}\n",
    )
    .unwrap();
    let dir = dir.canonicalize().unwrap();
    let main = dir.join("src/main.rs");
    // The IDE starts its own program as the helper.
    let mut helper = Command::new(env!("CARGO_BIN_EXE_daedalus-rust"))
        .args([helper::DEBUG, "build", "--bin", "dbg"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("starts");
    let (lines, output) = channel();
    let out = BufReader::new(helper.stdout.take().unwrap());
    let (printed, seen) = channel();
    std::thread::spawn(move || {
        for l in out.lines().map_while(Result::ok) {
            printed.send(l.clone()).ok();
            lines.send(l).ok();
        }
    });
    let (tell, orders) = channel();
    let (say, heard) = channel();
    let at = vec![Breakpoint {
        file: main.clone(),
        line: 1,
        condition: String::new(),
    }];
    let gdb = Gdb {
        args: Vec::new(),
        cwd: dir.clone(),
    };
    std::thread::spawn(move || gdb.run(at, output, orders, Box::new(move |e| drop(say.send(e)))));
    let next = || heard.recv_timeout(Duration::from_secs(180)).expect("something happens");
    let frames = loop {
        match next() {
            DebugEvent::Paused { frames, .. } => break frames,
            DebugEvent::Failed(e) => panic!("{e}"),
            _ => {}
        }
    };
    assert_eq!(frames[0].name, "dbg::add");
    assert_eq!((frames[0].line, frames[0].file.as_ref()), (1, Some(&main)));
    assert_eq!(frames[1].name, "dbg::main");
    tell.send(DebugCommand::Expand(
        frames[0].scopes[0].reference.clone().expect("has locals"),
    ))
    .unwrap();
    let DebugEvent::Children { values, .. } = next() else {
        panic!("no values")
    };
    assert!(values.iter().any(|v| v.name == "a" && v.text == "2"), "{values:?}");
    // Rust's printers make a String one value.
    tell.send(DebugCommand::Evaluate {
        frame: 1,
        text: "who".into(),
    })
    .unwrap();
    let DebugEvent::Evaluated { result, .. } = next() else {
        panic!("no answer")
    };
    assert_eq!(result.expect("worked out").text, "\"rust\"");
    tell.send(DebugCommand::Step(Step::Over)).unwrap();
    let line = loop {
        match next() {
            DebugEvent::Paused { frames, .. } => break frames[0].line,
            DebugEvent::Ended => panic!("ended"),
            _ => {}
        }
    };
    // On, inside add: `sum` alone may have no code of its own, so the brace is next.
    assert!(matches!(line, 2 | 3), "stopped at {line}");
    tell.send(DebugCommand::Resume).unwrap();
    while !matches!(next(), DebugEvent::Ended) {}
    assert!(helper.wait().expect("ends").success());
    // What the program printed was shown by the helper.
    let said: Vec<String> = seen.try_iter().collect();
    assert!(said.iter().any(|l| l == "rust 42"), "{said:?}");
    std::fs::remove_dir_all(&dir).ok();
}
