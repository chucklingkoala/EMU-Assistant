#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bringback;
mod config;
mod consoles;
mod deploy;
mod device;
mod drives;
mod dropped;
mod esde;
mod export;
mod extras;
mod fill;
mod fsutil;
mod gamepad;
mod games;
mod gauge;
mod gauge_geom;
mod here;
mod manifest;
mod paths;
mod plan;
mod play;
mod power;
mod scan;
mod select;
mod sync;
mod ui;
mod update;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use anyhow::Context;
use eframe::egui;

pub const APP_NAME: &str = "EMU Assistant";
/// The smallest size of the normal window.
pub const MIN_WINDOW: [f32; 2] = [900.0, 560.0];
pub const ICON_PNG: &[u8] = include_bytes!("../Icon/EMU Assistant.png");

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--dump") {
        attach_console();
        let games = args.iter().any(|a| a == "--games");
        let root = args[2..]
            .iter()
            .find(|a| !a.starts_with("--"))
            .map(PathBuf::from)
            .or_else(scan::detect_es_root_near_exe)
            .context("usage: EMUAssistant --dump <ES-DE folder> [--games]")?;
        let cat = scan::scan(&root, &AtomicBool::new(false), &mut |s| eprintln!("{s}"))?;
        scan::print_catalog(&cat, games);
        return Ok(());
    }
    if args.get(1).map(String::as_str) == Some("--check-updates") {
        attach_console();
        let root = args
            .get(2)
            .map(PathBuf::from)
            .or_else(scan::detect_es_root_near_exe)
            .context("usage: EMUAssistant --check-updates <ES-DE folder>")?;
        return update::print_check(&root, &config::load().update_opts(&root));
    }
    if args.get(1).map(String::as_str) == Some("--export") {
        attach_console();
        std::process::exit(headless_export(&args[2..]));
    }
    if args.get(1).map(String::as_str) == Some("--play") {
        attach_console();
        std::process::exit(start_play(&args[2..]));
    }

    let handheld = ui::Asked {
        on: args.iter().any(|a| a == "--handheld"),
        folder: args.iter().skip(1).find(|a| !a.starts_with("--")).map(PathBuf::from),
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size([1240.0, 840.0])
        .with_min_inner_size(MIN_WINDOW);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(APP_NAME, options, Box::new(|cc| Ok(Box::new(ui::App::new(cc, handheld)))))
        .map_err(|e| anyhow::anyhow!("{e}"))
}

const EXPORT_USAGE: &str = "usage: EMUAssistant --export [--profile NAME] [--dest PATH] [ES-DE folder]";

/// `--export`: exit code 0 when done, 1 when files failed, 2 when it could not start.
fn headless_export(args: &[String]) -> i32 {
    let mut h = export::Headless::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--profile" => h.profile = it.next().cloned(),
            "--dest" => h.dest = it.next().map(PathBuf::from),
            "--help" | "-h" => {
                println!("{EXPORT_USAGE}");
                return 0;
            }
            s if s.starts_with("--") => {
                eprintln!("unknown option {s}\n{EXPORT_USAGE}");
                return 2;
            }
            s => h.es_root = Some(PathBuf::from(s)),
        }
    }
    let log = std::sync::Mutex::new(export::log_file());
    let out = |s: String| {
        println!("{s}");
        if let Some((_, f)) = log.lock().unwrap().as_mut() {
            use std::io::Write;
            let _ = writeln!(f, "{s}");
        }
    };
    if let Some((p, _)) = log.lock().unwrap().as_ref() {
        println!("Log: {}", p.display());
    }
    match export::headless(&h, config::load(), &out) {
        Ok(r) if r.failed.is_empty() => 0,
        Ok(_) => 1,
        Err(e) => {
            out(format!("Not started: {}", e.0));
            2
        }
    }
}

const PLAY_USAGE: &str = "usage: EMUAssistant --play [drive folder]   (default: the folder this exe is in)";

/// `--play`: starts ES-DE from a direct-play drive. Exit code 0 when started, 2 when not.
fn start_play(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{PLAY_USAGE}");
        return 0;
    }
    let folder = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)));
    let Some(folder) = folder.map(|f| paths::normalize(&f)) else {
        eprintln!("{PLAY_USAGE}");
        return 2;
    };
    let mut m = match manifest::load(&folder) {
        Ok(Some(m)) => m,
        Ok(None) => {
            eprintln!("No EMU Assistant package in {}", folder.display());
            return 2;
        }
        Err(e) => {
            eprintln!("Could not read the package: {e:#}");
            return 2;
        }
    };
    if m.play.is_none() {
        eprintln!("Direct play is off for this drive. Turn it on in EMU Assistant: Deploy tab, Direct play.");
        return 2;
    }
    match play::launch(&folder, &mut m) {
        Ok(lines) => {
            lines.iter().for_each(|l| println!("{l}"));
            println!("ES-DE started from {}", folder.display());
            0
        }
        Err(e) => {
            eprintln!("Could not start ES-DE: {e:#}");
            2
        }
    }
}

/// Release builds use the GUI subsystem; reattach to the parent console for `--dump`.
fn attach_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
