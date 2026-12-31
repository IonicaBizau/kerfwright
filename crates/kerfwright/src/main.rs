#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod canvas;
mod forms;
mod library;
mod menus;
mod panels;
#[cfg(test)]
mod tests;
mod theme;
mod view3d;
use eframe::egui;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let shot = flag("--screenshot");
    let start = app::Start {
        settings: if shot.is_none() { app::config_dir().map(|d| d.join("settings.json")) } else { None },
        file: args.first().filter(|a| !a.starts_with("--")).map(Into::into),
        demo: args.iter().any(|a| a == "--demo"), stage: flag("--stage"), shot: shot.map(Into::into),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 900.0]).with_min_inner_size([960.0, 620.0]).with_icon(theme::app_icon()).with_active(start.shot.is_none()),
        depth_buffer: 24, multisampling: 4, ..Default::default()
    };
    eframe::run_native("Kerfwright", options, Box::new(|cc| Ok(Box::new(app::App::new(&cc.egui_ctx, start)))))
}
