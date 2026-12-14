#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fonts;
mod layout;
mod menu;
mod model;
mod pdf;
mod preview;
mod store;
mod update;

use eframe::egui;

const HELP: &str = "Chit: simple, free, local invoices.

Usage:
  chit             open the app
  chit --update    check for a new version and install it
  chit --version   print the version
  chit --help      print this
";

fn main() -> eframe::Result {
    env_logger::init();
    update::init_tls();
    match std::env::args().nth(1).as_deref() {
        Some("--update") => std::process::exit(update_from_cli()),
        Some("--version" | "-V") => {
            println!("chit {}", update::current_version());
            return Ok(());
        }
        Some("--help" | "-h") => {
            print!("{HELP}");
            return Ok(());
        }
        _ => {}
    }
    #[allow(unused_mut)]
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([880.0, 520.0])
        .with_title("Chit");
    // macOS takes the icon from the app bundle; elsewhere the window carries it.
    #[cfg(not(target_os = "macos"))]
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    // An empty icon stops eframe from putting its own logo in the Dock.
    #[cfg(target_os = "macos")]
    {
        viewport = viewport.with_icon(egui::IconData::default());
    }
    let options = eframe::NativeOptions {
        viewport,
        // OpenGL: the wgpu backend draws a blank window on current macOS.
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Chit",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

/// `chit --update`: the same check, download, check and install as the
/// app's banner, without a window. Returns the exit code.
fn update_from_cli() -> i32 {
    println!("Chit {}: checking for updates…", update::current_version());
    let rel = match update::check() {
        Ok(Some(rel)) => rel,
        Ok(None) => {
            println!("Already up to date.");
            return 0;
        }
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let method = update::method();
    if let update::Method::Manual(reason) = &method {
        eprintln!("Chit {} is out, but {reason}", rel.version);
        eprintln!("Download it from {}", rel.page);
        return 1;
    }
    println!("Installing Chit {}…", rel.version);
    match update::install(&rel, &method, &update::Progress::new(), false) {
        Ok(()) => {
            println!("Updated to {}.", rel.version);
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
