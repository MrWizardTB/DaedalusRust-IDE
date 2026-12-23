//! Daedalus Rust: the Daedalus Platform with the Rust plugin.
#![cfg_attr(windows, windows_subsystem = "windows")]

use daedalus_ui::egui::Color32;
use daedalus_ui::ext::Product;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Daedalus AI's helper is this program too: before anything else, nothing opens.
    if daedalus_ai::helper::main(&args) {
        return;
    }
    // Cargo's builds for the debugger and the Tests window run through this program.
    if let Some(code) = daedalus_plugin_rust::helper(&args) {
        std::process::exit(code);
    }
    let product = Product {
        name: "Daedalus Rust",
        folder: "Rust1.0",
        version: env!("CARGO_PKG_VERSION"),
        releases: "",
        about: "For Rust: Cargo, rust-analyzer, tests and the debugger.",
        // The working IDE keeps the blue of focus and selection, as every Daedalus IDE;
        // the brand's tan is in the tile, the splash, Welcome and About.
        accent: Color32::from_rgb(0x5b, 0x7b, 0xff),
        tile: include_bytes!("../../brand/rust.svg"),
        tile_small: include_bytes!("../../brand/rust-small.svg"),
        plugins: vec![
            Box::new(daedalus_plugin_rust::Rust),
            Box::new(daedalus_plugin_database::Database),
            Box::new(daedalus_ai::DaedalusAi),
        ],
    };
    if let Err(e) = daedalus_ui::launch(product) {
        eprintln!("Daedalus Rust did not start: {e}");
        std::process::exit(1);
    }
}
