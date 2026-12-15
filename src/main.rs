// Terraform Plan Viewer: a desktop app that shows a `terraform plan` grouped by
// module and resource family, with the details of whatever you choose.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gui;
mod parser;

use std::path::PathBuf;

pub const SAMPLE_PLAN: &str = include_str!("sample_plan.txt");

fn main() {
    // The app is used through its window only. A plan file may be handed over when the
    // app is opened with a file (e.g. "Open with"); `--screenshot FILE` is used by checks.
    let mut file: Option<PathBuf> = None;
    let mut screenshot: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--screenshot" {
            screenshot = args.next().map(PathBuf::from);
        } else if !a.starts_with('-') && file.is_none() {
            file = Some(PathBuf::from(a));
        }
    }

    let (text, source, path) = match file.as_ref().and_then(|p| std::fs::read(p).ok().map(|b| (p, b))) {
        Some((p, bytes)) => (String::from_utf8_lossy(&bytes).to_string(), p.display().to_string(), Some(p.clone())),
        None => (SAMPLE_PLAN.to_string(), "example".to_string(), None),
    };

    use eframe::egui;
    let shooting = screenshot.is_some();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Terraform Plan Viewer")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([640.0, 400.0])
        .with_drag_and_drop(true);
    if shooting {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shooting {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    let result = eframe::run_native(
        "Terraform Plan Viewer",
        options,
        Box::new(move |cc| Ok(Box::new(gui::ViewerApp::new(cc, text, source, path, screenshot)))),
    );
    if let Err(e) = result {
        eprintln!("could not open the window: {e}");
        std::process::exit(1);
    }
}
