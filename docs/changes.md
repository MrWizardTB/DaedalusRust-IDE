# What is new

## 1.0.1 (2026-12-27)

- The whole source in one repository: `core/` holds the Daedalus core (Platform 1.0.6, branch
  `fast-v1`, 3d327ca), so one clone builds the IDE, with nothing beside it.

## 1.0.0

The first Daedalus Rust: the Daedalus Platform with a Rust plugin and Daedalus AI.
The Database tools are not in it yet: they run on Node.js, which this edition does not bring.

- rust-analyzer for code help, the computer's own or the one that comes with the IDE.
- The Cargo window and the Build menu.
- Programs, examples and tests run from the margin, the run widget and the Cargo window;
  tests in the Tests window.
- A debugger on gdb. It starts the program without a shell, so a shell's own start-up does not get in the way.
- New projects: Binary, Library, Command-Line Tool, Web Server (Axum), Workspace.
- Settings › Languages & Frameworks › Rust: what was found of the toolchain, and
  `cargo check` or Clippy on save.
