//! Debugs a Rust program through gdb's Debug Adapter Protocol: JSON messages with a
//! `Content-Length` before each, over the socket the helper names.
//!
//! gdb 15 starts the program as soon as it is asked to `launch`, so the breakpoints are
//! set before (the program was named on gdb's command line, so they can be placed).

use std::collections::{BTreeMap, HashMap};
use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use daedalus_ui::platform::ext::{Breakpoint, DebugCommand, DebugEvent, Debugger, Frame, Step, Value};
use serde_json::{Value as Json, json};

use crate::helper::{LISTENING, read_message};

/// How long a build may take before the debugger stops waiting for it.
const BUILD_LIMIT: Duration = Duration::from_secs(30 * 60);

pub struct Gdb {
    /// The program's own arguments, and the folder it runs in.
    pub args: Vec<String>,
    pub cwd: PathBuf,
}

enum In {
    Message(Json),
    Command(DebugCommand),
    Closed,
}

/// What a reply answers.
enum Asked {
    Nothing,
    Stack,
    Scopes(usize),
    Children(String),
    Evaluate(String),
}

impl Debugger for Gdb {
    fn run(
        &self,
        breakpoints: Vec<Breakpoint>,
        output: Receiver<String>,
        commands: Receiver<DebugCommand>,
        events: Box<dyn Fn(DebugEvent) + Send>,
    ) {
        // Cargo builds first, which may take long; then the helper says where it listens.
        let started = Instant::now();
        let path = loop {
            match output.recv_timeout(Duration::from_secs(1)) {
                Ok(l) => {
                    if let Some(i) = l.find(LISTENING) {
                        break l[i + LISTENING.len()..].trim().to_string();
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if started.elapsed() < BUILD_LIMIT => {}
                Err(_) => {
                    return events(DebugEvent::Failed(
                        "The program was not built, so there is nothing to debug. See the output.".into(),
                    ));
                }
            }
        };
        match connect(&path) {
            Ok(socket) => talk(self, socket, breakpoints, commands, events),
            Err(e) => events(DebugEvent::Failed(e)),
        }
    }
}

#[cfg(unix)]
type Socket = std::os::unix::net::UnixStream;
#[cfg(not(unix))]
type Socket = std::net::TcpStream;

#[cfg(unix)]
fn connect(path: &str) -> Result<Socket, String> {
    Socket::connect(path).map_err(|e| format!("The debugger could not be reached: {e}"))
}

#[cfg(not(unix))]
fn connect(_: &str) -> Result<Socket, String> {
    Err("The debugger works on Linux and macOS only for now.".into())
}

fn talk(
    gdb: &Gdb,
    socket: Socket,
    breakpoints: Vec<Breakpoint>,
    commands: Receiver<DebugCommand>,
    events: Box<dyn Fn(DebugEvent) + Send>,
) {
    let (tx, rx) = channel();
    let Ok(reading) = socket.try_clone() else {
        return events(DebugEvent::Failed("The debugger could not be reached.".into()));
    };
    let messages = tx.clone();
    std::thread::spawn(move || {
        let mut r = BufReader::new(reading);
        while let Some(body) = read_message(&mut r) {
            if let Ok(m) = serde_json::from_slice::<Json>(&body)
                && messages.send(In::Message(m)).is_err()
            {
                return;
            }
        }
        messages.send(In::Closed).ok();
    });
    std::thread::spawn(move || {
        for c in commands {
            if tx.send(In::Command(c)).is_err() {
                return;
            }
        }
    });
    let mut s = Session {
        socket,
        next: 0,
        asked: HashMap::new(),
        files: Vec::new(),
        thread: 1,
        frames: Vec::new(),
        frame_ids: Vec::new(),
        scopes_left: 0,
        reason: String::new(),
        events,
    };
    s.start(gdb, &breakpoints, &rx);
    (s.events)(DebugEvent::Ended);
}

struct Session {
    socket: Socket,
    next: u64,
    asked: HashMap<u64, Asked>,
    /// Files that have breakpoints, so that taking the last one away is said too.
    files: Vec<PathBuf>,
    /// The thread that stopped, which steps and goes on.
    thread: i64,
    /// The frames of the stop being gathered, and the protocol's ids of them.
    frames: Vec<Frame>,
    frame_ids: Vec<i64>,
    scopes_left: usize,
    reason: String,
    events: Box<dyn Fn(DebugEvent) + Send>,
}

impl Session {
    fn send(&mut self, command: &str, arguments: Json, asked: Asked) -> u64 {
        self.next += 1;
        let body = json!({"seq": self.next, "type": "request", "command": command, "arguments": arguments}).to_string();
        let head = format!("Content-Length: {}\r\n\r\n", body.len());
        self.socket
            .write_all(head.as_bytes())
            .and_then(|()| self.socket.write_all(body.as_bytes()))
            .ok();
        self.asked.insert(self.next, asked);
        self.next
    }

    /// Waits for the reply to `seq`, keeping what else comes for later.
    fn wait(&mut self, seq: u64, rx: &Receiver<In>, later: &mut Vec<In>) -> Option<Json> {
        loop {
            match rx.recv_timeout(Duration::from_secs(60)).ok()? {
                In::Message(m) if m["type"] == "response" && m["request_seq"] == seq => {
                    self.asked.remove(&seq);
                    return Some(m);
                }
                In::Closed => return None,
                other => later.push(other),
            }
        }
    }

    fn breakpoints(&mut self, all: &[Breakpoint]) {
        let mut by_file: BTreeMap<PathBuf, Vec<&Breakpoint>> = BTreeMap::new();
        for b in all {
            by_file.entry(b.file.clone()).or_default().push(b);
        }
        // A file whose breakpoints are all gone is told so.
        for f in std::mem::take(&mut self.files) {
            by_file.entry(f).or_default();
        }
        for (file, list) in by_file {
            let lines: Vec<Json> = list
                .iter()
                .map(|b| {
                    let mut one = json!({"line": b.line + 1});
                    if !b.condition.trim().is_empty() {
                        one["condition"] = json!(b.condition);
                    }
                    one
                })
                .collect();
            if !lines.is_empty() {
                self.files.push(file.clone());
            }
            self.send(
                "setBreakpoints",
                json!({"source": {"path": file}, "breakpoints": lines}),
                Asked::Nothing,
            );
        }
    }

    fn start(&mut self, gdb: &Gdb, breakpoints: &[Breakpoint], rx: &Receiver<In>) {
        let mut later = Vec::new();
        let init = self.send(
            "initialize",
            json!({"clientID": "daedalus", "adapterID": "gdb", "linesStartAt1": true, "columnsStartAt1": true,
                   "pathFormat": "path", "supportsVariableType": true}),
            Asked::Nothing,
        );
        if self.wait(init, rx, &mut later).is_none_or(|r| r["success"] != true) {
            return (self.events)(DebugEvent::Failed("gdb did not answer as a debugger.".into()));
        }
        self.breakpoints(breakpoints);
        let launch = self.send(
            "launch",
            json!({"args": gdb.args, "cwd": gdb.cwd, "stopAtBeginningOfMain": false}),
            Asked::Nothing,
        );
        match self.wait(launch, rx, &mut later) {
            Some(r) if r["success"] == true => {}
            Some(r) => {
                let why = r["message"].as_str().unwrap_or("gdb could not start the program.");
                return (self.events)(DebugEvent::Failed(why.into()));
            }
            None => return (self.events)(DebugEvent::Failed("gdb did not start the program.".into())),
        }
        self.send("configurationDone", json!({}), Asked::Nothing);
        (self.events)(DebugEvent::Ready);
        let mut going = true;
        for m in later {
            if going && !self.handle(m) {
                going = false;
            }
        }
        if !going {
            self.send("disconnect", json!({"terminateDebuggee": true}), Asked::Nothing);
            return;
        }
        while let Ok(m) = rx.recv() {
            if !self.handle(m) {
                break;
            }
        }
        // gdb waits to be let go once the program has ended.
        self.send("disconnect", json!({"terminateDebuggee": true}), Asked::Nothing);
    }

    /// `false` when the program has ended.
    fn handle(&mut self, m: In) -> bool {
        match m {
            In::Closed => false,
            In::Command(c) => {
                self.command(c);
                true
            }
            In::Message(m) => self.message(&m),
        }
    }

    fn command(&mut self, c: DebugCommand) {
        let thread = json!({"threadId": self.thread});
        match c {
            DebugCommand::Breakpoints(b) => self.breakpoints(&b),
            DebugCommand::Resume => {
                self.send("continue", thread, Asked::Nothing);
                (self.events)(DebugEvent::Resumed);
            }
            DebugCommand::Pause => drop(self.send("pause", thread, Asked::Nothing)),
            DebugCommand::Step(s) => {
                let command = match s {
                    Step::Over => "next",
                    Step::Into => "stepIn",
                    Step::Out => "stepOut",
                };
                self.send(command, thread, Asked::Nothing);
                (self.events)(DebugEvent::Resumed);
            }
            DebugCommand::Expand(r) => {
                let Ok(n) = r.parse::<i64>() else { return };
                self.send("variables", json!({"variablesReference": n}), Asked::Children(r));
            }
            DebugCommand::Evaluate { frame, text } => {
                let mut args = json!({"expression": text, "context": "watch"});
                if let Some(id) = self.frame_ids.get(frame) {
                    args["frameId"] = json!(id);
                }
                self.send("evaluate", args, Asked::Evaluate(text));
            }
        }
    }

    fn message(&mut self, m: &Json) -> bool {
        match (m["type"].as_str(), m["event"].as_str()) {
            (Some("event"), Some("stopped")) => {
                self.thread = m["body"]["threadId"].as_i64().unwrap_or(self.thread);
                self.reason = reason(m["body"]["reason"].as_str().unwrap_or_default());
                self.send(
                    "stackTrace",
                    json!({"threadId": self.thread, "levels": 40}),
                    Asked::Stack,
                );
            }
            (Some("event"), Some("exited" | "terminated")) => return false,
            (Some("response"), _) => {
                let seq = m["request_seq"].as_u64().unwrap_or(0);
                if let Some(a) = self.asked.remove(&seq) {
                    self.reply(a, m);
                }
            }
            _ => {}
        }
        true
    }

    fn reply(&mut self, asked: Asked, m: &Json) {
        let ok = m["success"] == true;
        match asked {
            Asked::Nothing => {}
            Asked::Stack => {
                let list = m["body"]["stackFrames"].as_array().cloned().unwrap_or_default();
                self.frame_ids = list.iter().map(|f| f["id"].as_i64().unwrap_or(0)).collect();
                self.frames = list.iter().map(frame).collect();
                // The scopes of each frame, so each can be opened.
                self.scopes_left = self.frame_ids.len();
                for (i, id) in self.frame_ids.clone().into_iter().enumerate() {
                    self.send("scopes", json!({"frameId": id}), Asked::Scopes(i));
                }
                if self.scopes_left == 0 {
                    self.paused();
                }
            }
            Asked::Scopes(i) => {
                let scopes = m["body"]["scopes"].as_array().into_iter().flatten();
                if let Some(f) = self.frames.get_mut(i) {
                    f.scopes = scopes
                        .filter(|s| s["name"] != "Registers")
                        .map(|s| Value {
                            name: s["name"].as_str().unwrap_or("Locals").into(),
                            reference: reference(&s["variablesReference"]),
                            ..Value::default()
                        })
                        .collect();
                }
                self.scopes_left = self.scopes_left.saturating_sub(1);
                if self.scopes_left == 0 {
                    self.paused();
                }
            }
            Asked::Children(reference) => {
                let values = m["body"]["variables"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(500)
                    .map(|v| value(v["name"].as_str().unwrap_or_default(), v, "value"))
                    .collect();
                (self.events)(DebugEvent::Children { reference, values });
            }
            Asked::Evaluate(text) => {
                let result = if ok {
                    Ok(value(&text, &m["body"], "result"))
                } else {
                    Err(m["message"]
                        .as_str()
                        .unwrap_or("It cannot be worked out here.")
                        .to_string())
                };
                (self.events)(DebugEvent::Evaluated { text, result });
            }
        }
    }

    fn paused(&mut self) {
        (self.events)(DebugEvent::Paused {
            reason: std::mem::take(&mut self.reason),
            frames: std::mem::take(&mut self.frames),
        });
    }
}

fn reason(r: &str) -> String {
    match r {
        "breakpoint" | "function breakpoint" => "Breakpoint",
        "step" => "Step",
        "pause" => "Paused",
        "exception" => "Panic",
        "signal" => "Signal",
        "" => "Paused",
        other => other,
    }
    .into()
}

/// 0 means it has no children.
fn reference(r: &Json) -> Option<String> {
    r.as_i64().filter(|n| *n > 0).map(|n| n.to_string())
}

fn frame(f: &Json) -> Frame {
    Frame {
        name: f["name"].as_str().unwrap_or("?").into(),
        file: f["source"]["path"].as_str().map(PathBuf::from),
        line: f["line"].as_u64().unwrap_or(1).saturating_sub(1) as usize,
        scopes: Vec::new(),
    }
}

fn value(name: &str, v: &Json, field: &str) -> Value {
    Value {
        name: name.into(),
        text: v[field].as_str().unwrap_or_default().into(),
        kind: v["type"].as_str().unwrap_or_default().into(),
        reference: reference(&v["variablesReference"]),
    }
}
