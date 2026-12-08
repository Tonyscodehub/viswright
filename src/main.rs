#![allow(dead_code)]
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod canvas;
mod export;
mod geometry;
mod layout;
mod model;
mod route;
mod stencils;
mod ui;
mod vsdx;
mod sectests;

fn icon() -> egui::IconData {
    // A small generated icon: blue rounded square with three linked boxes.
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let i = (y * n + x) * 4;
            let (fx, fy) = (x as f32, y as f32);
            let r = 12.0;
            let dx = (r - fx).max(fx - (n as f32 - 1.0 - r)).max(0.0);
            let dy = (r - fy).max(fy - (n as f32 - 1.0 - r)).max(0.0);
            if dx * dx + dy * dy > r * r {
                continue;
            }
            let mut c = [0x1E, 0x5A, 0xA8, 255];
            let in_box = |x0: usize, y0: usize, w: usize, h: usize| x >= x0 && x < x0 + w && y >= y0 && y < y0 + h;
            if in_box(10, 10, 20, 14) || in_box(34, 40, 20, 14) || in_box(10, 40, 14, 14) {
                c = [255, 255, 255, 255];
            } else if in_box(19, 24, 3, 16) || in_box(19, 46, 15, 3) {
                c = [0xBF, 0xDB, 0xFE, 255];
            }
            rgba[i..i + 4].copy_from_slice(&c);
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Viswright")
            .with_inner_size([1400.0, 880.0])
            .with_min_inner_size([800.0, 500.0])
            .with_icon(icon())
            .with_drag_and_drop(true)
            .with_app_id("viswright"),
        ..Default::default()
    };
    eframe::run_native("Viswright", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
