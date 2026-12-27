# Daedalus Rust 1.0.1

An IDE for Rust, on the [Daedalus Platform](https://github.com/MrWizardTB/DaedalusPlatform).
Free and open source, under the [MIT licence](LICENSE). What is supported, and what is not
yet, is in [docs/scope.md](docs/scope.md); what is new in [docs/changes.md](docs/changes.md).

- **Code help** from rust-analyzer: completion, errors as you type and on save
  (`cargo check`, or Clippy), quick fixes, rename, usages, go to definition, inlay hints.
  The IDE brings its own rust-analyzer for a computer whose Rust has none.
- **Cargo**: the Cargo window lists the packages of the project or workspace, their
  library, programs, examples, tests and benchmarks, and their dependencies, with the
  newer versions on crates.io that `Cargo.toml` leaves out. The Build menu builds
  (Ctrl+F9), checks, lints with Clippy, formats, documents, updates and cleans.
- **Running**: each program and example of the workspace, from the run widget, the
  margin or the Cargo window.
- **Tests**: run a file, a module or one test from the margin (Ctrl+Shift+F10), see them
  pass or fail in the Tests window, go to the failure, run the failed ones again.
  Unit tests and the tests of `tests/` both.
- **Debugger** with gdb: breakpoints (with conditions), stepping, the stack, variables
  opened one level at a time, watches. A program and a test can both be debugged
  (Ctrl+Shift+F9).
- **New projects**: a program or a library with `cargo init`, and three to start from: a
  command-line tool (clap), a web server (Axum on Tokio) and a workspace.
- TOML, JSON, Markdown, YAML and shell are coloured too, and `Cargo.toml` has its icon.
- **Git**, local history, TODO list, Markdown preview, terminal, search everywhere
  (Shift Shift), Daedalus AI, dark and light. The shortcuts are IntelliJ IDEA's.

Nothing of a project runs before you say that you trust it. The IDE has no telemetry. It
reaches the network only for what you ask (Cargo, Git, your own programs), and
for one thing more: to show newer versions of dependencies, it reads crates.io's index for
the names of the crates in `Cargo.toml`, as Cargo itself does. Only those names are sent.

## Needs

- Rust, from [rustup.rs](https://rustup.rs): `rustc` and `cargo`.
- For the debugger: gdb 14 or newer (`sudo apt install gdb`), on Linux.
- For newer versions of dependencies: `curl`.

## Build

    scripts/bundle                              # rust-analyzer and llama.cpp, once
    DAEDALUS_BUNDLED=$PWD/../.build/lib scripts/cargo-safe run -- FOLDER
    scripts/cargo-safe build --release && packaging/linux

This repository holds all the IDE's source code: `core/` contains the Daedalus core, so one clone
builds the whole IDE. Build from inside this folder: `.cargo/config.toml` puts the build in
`../.build`, which the editions share. Tests: `scripts/cargo-safe test --workspace`.

The package is for 64-bit Linux with glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40
and later). Packing needs `objdump` (binutils).

| Folder | |
|---|---|
| `app` | `main.rs`: the name, the logo and the list of plugins; the debugger's test |
| `plugins/rust` | Languages, rust-analyzer, Cargo, running, tests, the debugger, new projects |
| `packaging` | The Linux packages, and the exact versions of rust-analyzer and llama.cpp |
| `core/crates` | The Daedalus core: text, platform, UI and AI. Copied from [Daedalus Platform](https://github.com/MrWizardTB/DaedalusPlatform), branch `fast-v1`, commit 3d327ca |
| `core/assets` | The core's icons, fonts, themes and brand |
| `brand` | Logo and tiles (from the Daedalus Studio brand) |
