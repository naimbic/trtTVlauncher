//! TRT Home for Mac and Windows: the LG TV home screen (prayer times, adhan, Quran read-along,
//! mosque photos, Hijri events) as a desktop app, with a remote for the TV itself.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod assets;
mod audio;
mod buddy;
mod config;
mod gfx;
mod home;
mod panels;
mod prayer;
mod quran;
mod relay;
mod text;
mod tv;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut show: Option<String> = None;
    // Run quietly (no focus, settings untouched) for this many seconds, then close: for measuring.
    let mut run_for: Option<f64> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" {
            screenshot = args.get(i + 1).map(PathBuf::from);
            i += 1;
        } else if args[i] == "--run-for" {
            run_for = args.get(i + 1).and_then(|v| v.parse::<f64>().ok());
            i += 1;
        } else if args[i] == "--show" {
            show = args.get(i + 1).cloned();
            i += 1;
        }
        i += 1;
    }
    let shooting = screenshot.is_some() || run_for.is_some();
    if shooting {
        config::READ_ONLY.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let cfg = config::Config::load();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("TRT Home")
        .with_inner_size([1280.0, 720.0])
        .with_min_inner_size([640.0, 360.0]);
    if let Some(icon) = assets::load_image(&assets::asset_dir().join("app-icon.png"), 256) {
        viewport = viewport.with_icon(egui::IconData { rgba: icon.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect(), width: icon.size[0] as u32, height: icon.size[1] as u32 });
    }
    if shooting {
        // A check must never take focus from what the person is doing.
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    } else if cfg.fullscreen {
        viewport = viewport.with_fullscreen(true);
    }
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    options.run_and_return = true;
    #[cfg(target_os = "macos")]
    if shooting {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native("TRT Home", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, show, run_for)))))
}
