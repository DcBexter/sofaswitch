//! Ein Bild des Fensters für die README, mit erfundenen Geräten.
use super::App;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Shot {
    pub path: PathBuf,
    pub frames: u32,
    pub started: Instant,
}

impl App {
    pub(super) fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        shot.frames += 1;
        // die ersten Bilder sind noch nicht fertig aufgebaut
        if shot.frames == 30 {
            let path = shot.path.clone();
            ctx.request_screenshot(move |img: std::sync::Arc<egui::ColorImage>| {
                std::process::exit(if save_image(&path, &img).is_ok() { 0 } else { 1 });
            });
        }
        if shot.started.elapsed() > Duration::from_secs(40) {
            eprintln!("Kein Bild nach 40 Sekunden");
            std::process::exit(2);
        }
        ctx.request_repaint();
    }
}

fn save_image(path: &Path, img: &egui::ColorImage) -> image::ImageResult<()> {
    let [w, h] = img.resolution();
    image::save_buffer(path, img.as_raw(), w as u32, h as u32, image::ExtendedColorType::Rgba8)
}
