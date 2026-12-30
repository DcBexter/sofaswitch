//! Die Fragen im Fenster.
use super::{App, on_and_off};
use crate::controller::button;
use crate::scene::Scene;
use crate::text::{t, tf};
use eframe::egui;
use rust_bausteine::look;
use std::time::{Duration, Instant};

impl App {
    /// Welche Szene soll es sein? Geht mit Maus, Tastatur und Controller.
    pub(super) fn ask_scene(&mut self, ctx: &egui::Context) {
        let Some(choice) = self.shared.choice() else {
            self.chosen = 0;
            return;
        };
        let last = choice.scenes.len(); // dahinter „Nichts ändern“
        let pressed = self.shared.take_pressed();
        let keys = |key| ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
        let up = keys(egui::Key::ArrowUp) || pressed & (button::UP | button::LEFT) != 0;
        let down = keys(egui::Key::ArrowDown) || pressed & (button::DOWN | button::RIGHT) != 0;
        let mut is_done = keys(egui::Key::Enter) || pressed & button::A != 0;
        let is_no = keys(egui::Key::Escape) || pressed & button::B != 0;
        self.chosen = (self.chosen + usize::from(down)).saturating_sub(usize::from(up)).min(last);
        look::dialog(ctx, t("Welche Szene?", "Which scene?"), 480.0, |ui| {
            if let Some(controller) = &choice.controller {
                ui.label(tf!("„{}“ ist an.", "“{}” is on.", controller.name));
            }
            let names =
                choice.scenes.iter().map(|scene| scene.name.as_str()).chain([t("Nichts ändern", "Change nothing")]);
            for (index, name) in names.enumerate() {
                let text = egui::RichText::new(name).size(look::sizes(ui.ctx()).title);
                let size = egui::vec2(ui.available_width(), 2.0 * look::sizes(ui.ctx()).height);
                let button = egui::Button::new(text).selected(index == self.chosen).min_size(size);
                if ui.add(button).clicked() {
                    self.chosen = index;
                    is_done = true;
                }
            }
            // immer gleich viele Zeilen, sonst springt der Dialog beim Auswählen
            ui.weak(choice.scenes.get(self.chosen).map_or(String::new(), changes));
            if !self.now.controllers.is_empty() {
                ui.weak(t(
                    "Auf dem Controller: Steuerkreuz und A, B ändert nichts.",
                    "On the controller: D-pad and A, B changes nothing.",
                ));
            }
        });
        if is_done || is_no {
            self.shared.choose(choice.scenes.get(self.chosen).filter(|_| !is_no).cloned());
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    /// Nach dem Umschalten: Ist ein Bild da? Ohne Antwort geht alles zurück.
    pub(super) fn ask_picture(&mut self, ctx: &egui::Context) {
        let Some(question) = self.shared.question() else {
            // Danach kann noch ein Wechsel laufen, der wieder etwas fragt.
            if self.only_to_ask && !self.shared.is_asking() {
                self.only_to_ask = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        };
        let pressed = self.shared.take_pressed();
        let left = question.until.saturating_duration_since(Instant::now()).as_secs() + 1;
        let answer = look::dialog(ctx, t("Ist alles gut zu sehen?", "Can you see everything?"), 420.0, |ui| {
            ui.label(t(
                "Die Monitore sind umgeschaltet. Diese Frage kommt für jede Szene nur einmal.",
                "The displays have been switched. This question comes only once for each scene.",
            ));
            ui.weak(tf!(
                "Ohne Antwort ist in {left} Sekunden alles wieder wie vorher.",
                "Without an answer, everything is back as it was in {left} seconds."
            ));
            if !self.now.controllers.is_empty() {
                ui.weak(t(
                    "Auf dem Controller: A lässt es so, B geht zurück.",
                    "On the controller: A keeps it, B goes back.",
                ));
            }
            look::buttons(ui, |ui| {
                (
                    look::main_button(ui, t("So lassen", "Keep")).clicked(),
                    look::button(ui, t("Zurück", "Back")).clicked(),
                )
            })
        });
        let (keep, back) = (answer.inner.0 || pressed & button::A != 0, answer.inner.1 || pressed & button::B != 0);
        if keep || back {
            let _ = question.answer.send(keep);
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    pub(super) fn ask_delete(&mut self, ctx: &egui::Context) {
        let Some(index) = self.delete else { return };
        let Some(name) = self.shared.conf().scenes.get(index).map(|scene| scene.name.clone()) else {
            self.delete = None;
            return;
        };
        let answer = look::dialog(ctx, t("Szene löschen?", "Delete scene?"), 420.0, |ui| {
            ui.label(tf!(
                "„{name}“ wird mit ihrem Tastenkürzel gelöscht.",
                "“{name}” will be deleted together with its hotkey."
            ));
            look::buttons(ui, |ui| {
                (
                    look::danger_button(ui, t("Löschen", "Delete")).clicked(),
                    look::button(ui, t("Abbrechen", "Cancel")).clicked(),
                )
            })
        });
        let (delete, cancel) = answer.inner;
        if delete {
            self.shared.conf().scenes.remove(index);
            self.save_scenes();
        }
        if delete || cancel || answer.should_close() {
            self.delete = None;
        }
    }
}

/// Was eine Szene ändert, für die Auswahl.
fn changes(scene: &Scene) -> String {
    let monitors = match &scene.monitor {
        _ if !scene.layout.is_empty() => Some(on_and_off(scene)),
        monitor => monitor.as_ref().map(|monitor| tf!("Hauptmonitor: {}", "Main display: {}", monitor.name)),
    };
    let sound = scene.sound.as_ref().map(|sound| tf!("Ton: {}", "Sound: {}", sound.name));
    let program = Some(scene.program_name()).filter(|name| !name.is_empty()).map(str::to_owned);
    [monitors, sound, program].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}
