//! Ein Bild des Fensters für die README, mit erfundenen Geräten.
use super::{App, Draft, Picture};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Shot {
    path: PathBuf,
    frames: u32,
    started: Instant,
}

impl App {
    pub(super) fn pose(&mut self, picture: Picture) {
        self.now = picture.now;
        self.is_known = true;
        self.is_setting = picture.settings;
        let last = self.shared.conf().scenes.iter().cloned().enumerate().next_back();
        self.draft = last.filter(|_| picture.dialog).map(|(index, scene)| Draft::new(Some(index), scene));
        self.shot = Some(Shot { path: picture.path, frames: 0, started: Instant::now() });
    }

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
