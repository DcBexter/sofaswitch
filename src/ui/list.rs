//! Die Liste der Szenen.
use super::{App, Draft, on_and_off, warning};
use crate::controller::button;
use crate::scene::Scene;
use crate::system::{self, keys};
use crate::text::{t, tf};
use crate::{arrange, layout};
use eframe::egui;
use rust_bausteine::look::{self, icon, step};

impl App {
    pub(super) fn scenes(&mut self, ui: &mut egui::Ui) {
        let scenes = self.shared.conf().scenes.clone();
        if let Some(report) = &self.report {
            for problem in &report.problems {
                warning(ui, &tf!("Szene „{}“: {problem}", "Scene “{}”: {problem}", report.scene));
            }
        }
        if scenes.is_empty() {
            ui.heading(t("Noch keine Szene", "No scene yet"));
            ui.label(t(
                "Eine Szene merkt sich Hauptmonitor und Ton, etwa eine für den Schreibtisch und eine für den \
                    Fernseher. Danach genügt zum Wechseln ein Klick oder ein Tastenkürzel.",
                "A scene remembers the main display and the sound, such as one for the desk and one for the TV. After \
                    that, one click or a hotkey is enough to switch.",
            ));
            ui.add_space(step::S);
        }
        for (index, scene) in scenes.iter().enumerate() {
            self.scene(ui, index, scene);
            ui.add_space(step::XS);
        }
        ui.horizontal(|ui| {
            if look::main_button(ui, t("Neue Szene", "New scene")).clicked() {
                self.draft = Some(self.new_draft());
            }
            if self.shared.can_undo()
                && look::button(ui, t("Letzten Wechsel rückgängig machen", "Undo last switch")).clicked()
            {
                self.report = None;
                self.shared.undo();
            }
        });
    }

    fn scene(&mut self, ui: &mut egui::Ui, index: usize, scene: &Scene) {
        look::card(ui, |ui| {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&scene.name).font(look::bold(look::sizes(ui.ctx()).text + 2.0)));
                    if scene.is_active(&self.now) {
                        ui.colored_label(look::pal(ui).good, tf!("{} aktiv", "{} active", icon::CHECK));
                    }
                    if let Some(hotkey) = scene.hotkey {
                        ui.weak(hotkey.text(keys::name));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if look::icon_button(ui, icon::TRASH, &tf!("„{}“ löschen", "Delete “{}”", scene.name)).clicked()
                        {
                            self.delete = Some(index);
                        }
                        if look::icon_button(ui, icon::PENCIL_SIMPLE, &tf!("„{}“ bearbeiten", "Edit “{}”", scene.name))
                            .clicked()
                        {
                            let mut scene = scene.clone();
                            arrange::add_new(&mut scene.layout, &self.now.monitors);
                            self.draft = Some(Draft { index: Some(index), scene });
                        }
                        let up = tf!("„{}“ nach oben", "Move “{}” up", scene.name);
                        if index > 0 && look::icon_button(ui, icon::ARROW_UP, &up).clicked() {
                            self.shared.conf().scenes.swap(index - 1, index);
                            self.save_scenes();
                        }
                        if look::button(ui, t("Wechseln", "Switch")).clicked() {
                            self.report = None;
                            self.shared.switch(scene.clone());
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if let Some(monitor) = &scene.monitor {
                        ui.label(format!("{} {}", icon::MONITOR, monitor.name));
                    }
                    if let Some(sound) = &scene.sound {
                        ui.label(format!("{} {}", icon::SPEAKER_HIGH, sound.name));
                    }
                    if let Some(wanted) = &scene.controller {
                        ui.label(format!("{} {}", icon::GAME_CONTROLLER, wanted.text()));
                    }
                    if scene.buttons != 0 {
                        ui.label(tf!("{} {} halten", "{} Hold {}", icon::GAME_CONTROLLER, button::text(scene.buttons)));
                    }
                    if !scene.program.is_empty() {
                        ui.label(format!("{} {}", icon::ROCKET_LAUNCH, scene.program_name()));
                    }
                });
                if !scene.layout.is_empty() {
                    ui.weak(on_and_off(scene));
                }
                let monitors = layout::devices(&self.now.monitors);
                for (device, all) in [(&scene.monitor, &monitors), (&scene.sound, &self.now.sounds)] {
                    if let Some(device) = device.as_ref().filter(|device| device.find(all).is_none()) {
                        // Ton über HDMI gibt es nur, solange der Monitor an ist
                        if Some(device) == scene.sound.as_ref() && scene.turns_on(&self.now) {
                            continue;
                        }
                        warning(ui, &tf!("„{}“ ist gerade nicht da.", "“{}” is not there right now.", device.name));
                    }
                }
                if self.shared.is_taken(index) {
                    warning(ui, system::no_hotkey());
                }
            });
        });
    }
}
