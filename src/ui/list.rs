//! Die Liste der Szenen.
use super::{App, Draft, beside, button_width, named, on_and_off, visible_bar, waiting_button, warning};
use crate::controller::button;
use crate::scene::{Device, Scene};
use crate::system::{self, keys};
use crate::text::{t, tf};
use crate::{arrange, layout};
use eframe::egui;
use rust_bausteine::look::{self, icon, step};

impl App {
    pub(super) fn scenes(&mut self, ui: &mut egui::Ui) {
        visible_bar(ui);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.outcome(ui);
            // Was darüber steht, kommt und geht. Ohne feste Kennung zählte egui die Knöpfe hier jedes Mal anders, und der
            // Fokus wäre weg.
            let fixed = egui::UiBuilder::new().scope_id(egui::Id::unique("scenes"));
            ui.scope_builder(fixed, |ui| self.list(ui));
        });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let scenes = self.shared.conf().scenes.clone();
        if scenes.is_empty() {
            ui.heading(t("Noch keine Szene", "No scene yet"));
            ui.label(t(
                "Eine Szene merkt sich Hauptmonitor und Ton, etwa eine für den Schreibtisch und eine für den \
                     Fernseher. Danach genügt zum Wechseln ein Klick oder ein Tastenkürzel.",
                "A scene remembers the main display and the sound, such as one for the desk and one for the TV. \
                     After that, one click or a hotkey is enough to switch.",
            ));
            ui.add_space(step::S);
        }
        for (index, scene) in scenes.iter().enumerate() {
            look::card(ui, |ui| ui.push_id(index, |ui| self.scene(ui, index, scene)));
            ui.add_space(step::XS);
        }
        self.below(ui);
    }

    /// Was gerade geschieht und was beim letzten Wechsel nicht geklappt hat.
    fn outcome(&mut self, ui: &mut egui::Ui) {
        if let Some(scene) = &self.switching {
            // steht still: Ein `egui::Spinner` ließe das Fenster ohne Pause zeichnen, bis der Wechsel fertig ist
            let text = tf!("Wechselt zu „{scene}“ …", "Switching to “{scene}” …");
            named(ui.label(format!("{} {text}", icon::HOURGLASS_MEDIUM)), &text);
        }
        if !self.is_known {
            ui.weak(t("Monitore und Ton werden noch abgefragt …", "Still looking for displays and sound …"));
        }
        let Some(report) = self.report.as_ref().filter(|report| !report.problems.is_empty()) else { return };
        let problems = |ui: &mut egui::Ui| {
            ui.vertical(|ui| {
                for problem in &report.problems {
                    warning(ui, &tf!("Szene „{}“: {problem}", "Scene “{}”: {problem}", report.scene));
                }
            });
        };
        let close =
            |ui: &mut egui::Ui| look::icon_button(ui, icon::X, t("Meldung schließen", "Close message")).clicked();
        if beside(ui, look::sizes(ui.ctx()).height, problems, close) {
            self.report = None;
        }
    }

    fn below(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if look::main_button(ui, t("Neue Szene", "New scene")).clicked() {
                self.draft = Some(self.new_draft());
            }
            let undo = t("Letzten Wechsel rückgängig machen", "Undo last switch");
            if self.shared.can_undo() && waiting_button(ui, self.switching.is_none(), undo, undo) {
                self.report = None;
                self.shared.undo();
            }
        });
    }

    fn scene(&mut self, ui: &mut egui::Ui, index: usize, scene: &Scene) {
        self.head(ui, index, scene);
        parts(ui, scene);
        if !scene.layout.is_empty() {
            ui.weak(on_and_off(scene));
        }
        if self.is_known {
            for device in self.missing(scene) {
                warning(ui, &tf!("„{}“ ist gerade nicht da.", "“{}” is not there right now.", device.name));
            }
        }
        if self.shared.is_taken(index) {
            warning(ui, system::no_hotkey());
        }
    }

    /// Einen Wechsel, der nur noch auf den Ton wartet, löst der nächste ab.
    fn is_free(&self) -> bool {
        self.switching.is_none() || self.shared.only_waits()
    }

    /// Name und Stand, rechts daneben die Knöpfe.
    fn head(&mut self, ui: &mut egui::Ui, index: usize, scene: &Scene) {
        let is_active = scene.is_active(&self.now);
        let title = |ui: &mut egui::Ui| {
            ui.label(egui::RichText::new(&scene.name).font(look::bold(look::sizes(ui.ctx()).text + 2.0)));
            if is_active {
                let active = t("aktiv", "active");
                named(ui.colored_label(look::pal(ui).good, format!("{} {active}", icon::CHECK)), active);
            }
            if let Some(hotkey) = scene.hotkey {
                ui.weak(hotkey.text(keys::name));
            }
        };
        let switch = t("Wechseln", "Switch");
        let signs = if index > 0 { 3.0 } else { 2.0 };
        let width = button_width(ui, switch) + signs * (look::sizes(ui.ctx()).height + ui.spacing().item_spacing.x);
        beside(ui, width, title, |ui| {
            let name = tf!("{switch} zu „{}“", "{switch} to “{}”", scene.name);
            if waiting_button(ui, self.is_free(), switch, &name) {
                self.report = None;
                self.shared.switch(scene.clone());
            }
            let up = tf!("„{}“ nach oben", "Move “{}” up", scene.name);
            if index > 0 && look::icon_button(ui, icon::ARROW_UP, &up).clicked() {
                self.shared.conf().scenes.swap(index - 1, index);
                self.save_scenes();
            }
            let edit = tf!("„{}“ bearbeiten", "Edit “{}”", scene.name);
            if look::icon_button(ui, icon::PENCIL_SIMPLE, &edit).clicked() {
                let mut scene = scene.clone();
                arrange::add_new(&mut scene.layout, &self.now.monitors);
                self.draft = Some(Draft::new(Some(index), scene));
            }
            if look::icon_button(ui, icon::TRASH, &tf!("„{}“ löschen", "Delete “{}”", scene.name)).clicked() {
                self.delete = Some(index);
            }
        });
    }

    /// Geräte der Szene, die gerade fehlen.
    fn missing<'a>(&self, scene: &'a Scene) -> impl Iterator<Item = &'a Device> {
        let is_gone = |device: &&Device, all: &[Device]| device.find(all).is_none();
        let monitor = scene.monitor.as_ref().filter(|device| is_gone(device, &layout::devices(&self.now.monitors)));
        // Ton über HDMI gibt es nur, solange der Monitor an ist
        let sound =
            scene.sound.as_ref().filter(|device| is_gone(device, &self.now.sounds) && !scene.turns_on(&self.now));
        monitor.into_iter().chain(sound)
    }
}

/// Was die Szene einstellt und womit sie startet, jeweils mit einem Symbol davor.
fn parts(ui: &mut egui::Ui, scene: &Scene) {
    let controller = t("Controller", "Controller");
    let mut all = Vec::new();
    if let Some(monitor) = &scene.monitor {
        all.push((icon::MONITOR, t("Hauptmonitor", "Main display"), monitor.name.clone()));
    }
    if let Some(sound) = &scene.sound {
        all.push((icon::SPEAKER_HIGH, t("Ton", "Sound"), sound.name.clone()));
    }
    if let Some(wanted) = &scene.controller {
        all.push((icon::GAME_CONTROLLER, controller, wanted.text()));
    }
    if scene.buttons != 0 {
        all.push((icon::GAME_CONTROLLER, controller, tf!("{} halten", "Hold {}", button::text(scene.buttons))));
    }
    if !scene.program.is_empty() {
        all.push((icon::ROCKET_LAUNCH, t("Programm", "Program"), scene.program_name().to_owned()));
    }
    ui.horizontal_wrapped(|ui| {
        for (sign, meaning, text) in all {
            named(ui.label(format!("{sign} {text}")), &format!("{meaning}: {text}")).on_hover_text(meaning);
        }
    });
}
