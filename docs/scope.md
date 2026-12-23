# What Daedalus Rust supports

"Tested" means tried with the real thing for 1.0.0, on Linux x64, with Rust 1.99.1 and gdb 15.1.

| | How | Tested |
|---|---|---|
| Rust | colours, structure, folding; code help from rust-analyzer (completion, errors, fixes, rename, usages, inlay hints) | rust-analyzer starts and checks the project, the computer's own and the one that comes with the IDE (2026-12-21, tried in the package with no other on PATH); each kind of help not yet tried one by one |
| Errors on save | `cargo check`, or Clippy (Settings › Languages & Frameworks › Rust) | check, yes; Clippy, only that the setting is passed |
| Cargo packages and workspaces | the Cargo window: targets, dependencies, `members` with `*` and `exclude`, read from the files without running Cargo | yes |
| Newer versions of dependencies | from crates.io's index; shown when the requirement leaves them out | yes |
| Other registries, git and path dependencies | listed; no newer version is looked for | listed only |
| Renamed (`package = …`), workspace (`workspace = true`) and per-target dependencies | listed; newer versions under their crates.io name | in the unit test |
| Running programs and examples | `cargo run`, from the run widget, the margin and the Cargo window | programs, yes; examples run the same way, not tried |
| Build menu | build, check, Clippy, fmt, doc, update, release build, clean | build, yes; the others run the same way |
| Tests (`#[test]`, `#[tokio::test]`, rstest, test_case…) | a file, a module or one test; Tests window, failures with their place, failed ones again (not tried) | yes, unit tests and `tests/`; `#[tokio::test]` and the others are found in the file, not yet run from the IDE |
| Doc tests | `cargo test --doc` in the terminal | **no**: they are not in the Tests window |
| Benchmarks | listed in the Cargo window | listed only |
| Debugger | gdb 14 or newer through its own DAP (`rust-gdb -i=dap`): breakpoints and conditions, stepping, stack, variables, watches; a program or a test | a program: breakpoint, stack, variables, a watch, stepping, yes (gdb 15.1); conditions and debugging a test are built, not tried. Linux only. A program reads its input from the debugger's terminal only when the IDE was started from one |
| New projects | Binary and Library (`cargo init`, or written by Daedalus with a `.gitignore`), Command-Line Tool (clap 4.6, anyhow), Web Server (Axum 0.8, Tokio), Workspace | the three templates built and their tests passed; Binary (`cargo init`), Library and Workspace made from the IDE |
| TOML, JSON, Markdown, YAML, shell | colours, structure | yes |
| Macro expansion, the crate graph, profiling | | not in 1.0.0 |
| Databases | | not in 1.0.0: Daedalus Web's Database tools need Node.js |
| Windows, macOS | | **no**: Linux only |
