//! Everything about Rust: the language, rust-analyzer, Cargo, tests and the debugger.

mod cargo;
mod crates;
pub mod dap;
pub mod helper;
mod languages;
mod projects;
mod runs;
pub mod servers;
mod testing;
mod window;

use daedalus_ui::ext::{Extensions, Plugin, Preview};

pub struct Rust;

impl Plugin for Rust {
    fn id(&self) -> &'static str {
        "rust"
    }
    fn name(&self) -> &'static str {
        "Rust"
    }
    fn description(&self) -> &'static str {
        "Rust with rust-analyzer; Cargo builds, runs and tests; the debugger; new projects."
    }
    fn logo(&self) -> Option<&'static [u8]> {
        Some(include_bytes!("../logo.svg"))
    }
    fn category(&self) -> &'static str {
        "Languages & Frameworks"
    }
    fn credits(&self) -> &'static str {
        "Uses rust-analyzer by the rust-analyzer team (MIT or Apache-2.0)"
    }
    fn register(&self, x: &mut Extensions) {
        languages::register(&mut x.core);
        x.core.servers.extend(servers::all());
        x.core.run_types.extend(runs::all());
        window::register(x);
        x.core.generators.extend(projects::generators());
        x.core.templates.extend(projects::templates());
        x.core.package_managers.extend(projects::managers());
        x.settings.push(projects::settings_page());
        // File icons are drawn from their own bytes; these two are also shown by name
        // (New Project, the Cargo window).
        for (key, light, dark) in [
            (
                "cargo",
                &include_bytes!("../assets/icons/cargo.svg")[..],
                &include_bytes!("../assets/icons/cargo_dark.svg")[..],
            ),
            (
                "rust",
                &include_bytes!("../assets/icons/rust.svg")[..],
                &include_bytes!("../assets/icons/rust_dark.svg")[..],
            ),
        ] {
            daedalus_ui::icons::add(key, light, dark);
        }
        x.core.generated_dirs.extend(["target"]);
        x.previews.push(Preview {
            languages: &["markdown"],
            ui: |ui, _, text| daedalus_ui::markdown::page(ui, text),
        });
    }
}

/// The work this program does for the IDE, when it was started for it: Cargo's builds
/// for the debugger and the Tests window. `Some` is the exit code.
pub fn helper(args: &[String]) -> Option<i32> {
    helper::main(args)
}
