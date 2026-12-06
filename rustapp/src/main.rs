#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod install;
mod shot;
mod state;
mod ui_native;

use std::sync::Arc;

fn main() {
    let st = Arc::new(state::AppState::new());
    shot::start_hotkey_thread(st.clone());

    if std::env::var("SANICH_HEADLESS").is_ok() {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }

    let saved = st.settings.lock().unwrap().clone();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Sanich Drop")
        .with_inner_size([saved.window_width as f32, saved.window_height as f32])
        .with_min_inner_size([960.0, 620.0])
        .with_decorations(false)
        .with_app_id("SanichDrop");
    if saved.window_maximized {
        viewport = viewport.with_maximized(true);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Sanich Drop",
        options,
        Box::new(move |cc| Ok(Box::new(ui_native::SanichApp::new(cc, st)))),
    );

    if let Err(e) = result {
        eprintln!("не удалось запустить окно: {e}");
    }
}
