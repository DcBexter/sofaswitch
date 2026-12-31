//! Die Fragen im Fenster.
use super::{App, Leaving, on_and_off, scrolled};
use crate::controller::button;
use crate::scene::Scene;
use crate::shared::Choice;
use crate::text::{t, tf};
use eframe::egui;
use rust_bausteine::look;
use std::time::{Duration, Instant};

/// Welche Szene soll es sein? Geht mit Maus, Tastatur und Controller. `Some(None)` heißt „Nichts ändern“.
///
/// Gewählt ist, was den Fokus hat. Die Pfeiltasten und die Eingabetaste gehen deshalb wie überall.
pub fn which_scene(
    ctx: &egui::Context,
    choice: &Choice,
    chosen: &mut usize,
    pressed: u16,
    has_controller: bool,
) -> Option<Option<Scene>> {
    let last = choice.scenes.len(); // dahinter „Nichts ändern“
    let steps = |back, on| usize::from(pressed & on != 0) as isize - usize::from(pressed & back != 0) as isize;
    let step = steps(button::UP | button::LEFT, button::DOWN | button::RIGHT);
    *chosen = chosen.saturating_add_signed(step).min(last);
    let mut done = (pressed & button::A != 0).then_some(*chosen);
    let answer = look::dialog(ctx, t("Welche Szene?", "Which scene?"), 480.0, |ui| {
        if let Some(controller) = &choice.controller {
            ui.label(tf!("„{}“ ist an.", "“{}” is on.", controller.name));
        }
        // ohne Fokus, etwa am Anfang, bekommt ihn die gewählte
        let is_set = step != 0 || ctx.memory(|memory| memory.focused().is_none());
        let mut offer = |ui: &mut egui::Ui, index: usize, name: &str| {
            if offer(ui, name, index, chosen, is_set) {
                done = Some(index);
            }
        };
        // Titel, „Nichts ändern“ und die Zeilen darunter bleiben stehen
        scrolled(ui, 3.5, |ui| {
            for (index, scene) in choice.scenes.iter().enumerate() {
                offer(ui, index, &scene.name);
            }
        });
        offer(ui, last, t("Nichts ändern", "Change nothing"));
        // immer Platz für zwei Zeilen, sonst springt der Dialog beim Auswählen
        ui.scope(|ui| {
            ui.set_min_height(2.0 * ui.text_style_height(&egui::TextStyle::Body));
            ui.weak(choice.scenes.get(*chosen).map_or(String::new(), changes));
        });
        if has_controller {
            ui.weak(t(
                "Auf dem Controller: Steuerkreuz und A, B ändert nichts.",
                "On the controller: D-pad and A, B changes nothing.",
            ));
        }
    });
    let is_no = pressed & button::B != 0 || escape(ctx, &answer);
    (is_no || done.is_some()).then(|| choice.scenes.get(done.unwrap_or(last)).filter(|_| !is_no).cloned())
}

/// Eine Antwort. Ist die Wahl schon gesetzt, folgt ihr der Fokus, sonst folgt sie dem Fokus. Sagt, ob jemand klickt.
fn offer(ui: &mut egui::Ui, name: &str, index: usize, chosen: &mut usize, is_set: bool) -> bool {
    let button = big_button(ui, name, index == *chosen);
    if is_set && index == *chosen {
        button.request_focus();
        button.scroll_to_me(None);
    } else if !is_set && button.has_focus() && index != *chosen {
        *chosen = index;
        button.scroll_to_me(None);
    }
    button.clicked()
}

/// Aus der Ferne zu lesen, mit einem Rahmen, der auch vom Sofa aus auffällt.
fn big_button(ui: &mut egui::Ui, name: &str, is_chosen: bool) -> egui::Response {
    let sizes = look::sizes(ui.ctx());
    let text = egui::RichText::new(name).size(sizes.title);
    let size = egui::vec2(ui.available_width(), 2.0 * sizes.height);
    let mut button = egui::Button::new(text).wrap().selected(is_chosen).min_size(size);
    if is_chosen {
        button = button.stroke(egui::Stroke::new(2.0, look::pal(ui).accent));
    }
    ui.add(button)
}

/// Esc, und nur im vordersten Dialog. Ein Klick daneben zählt nicht, der kann ein Versehen sein.
fn escape<R>(ctx: &egui::Context, dialog: &egui::ModalResponse<R>) -> bool {
    dialog.is_top_modal && ctx.input(|input| input.key_pressed(egui::Key::Escape))
}

/// Nach dem Umschalten: Ist ein Bild da?
pub fn can_see(ctx: &egui::Context, left: u64, pressed: u16, has_controller: bool) -> Option<bool> {
    let answer = look::dialog(ctx, t("Ist alles gut zu sehen?", "Can you see everything?"), 420.0, |ui| {
        ui.label(t(
            "Die Monitore sind umgeschaltet. Diese Frage kommt für jede Szene nur einmal.",
            "The displays have been switched. This question comes only once for each scene.",
        ));
        ui.weak(tf!(
            "Ohne Antwort ist in {left} Sekunden alles wieder wie vorher.",
            "Without an answer, everything is back as it was in {left} seconds."
        ));
        if has_controller {
            ui.weak(t(
                "Auf dem Controller: A lässt es so, B geht zurück.",
                "On the controller: A keeps it, B goes back.",
            ));
        }
        look::buttons(ui, |ui| {
            (look::main_button(ui, t("So lassen", "Keep")).clicked(), look::button(ui, t("Zurück", "Back")).clicked())
        })
    });
    let keep = answer.inner.0 || pressed & button::A != 0;
    let back = answer.inner.1 || pressed & button::B != 0 || escape(ctx, &answer);
    (keep || back).then_some(keep)
}

impl App {
    pub(super) fn ask_scene(&mut self, ctx: &egui::Context) {
        let Some(choice) = self.shared.choice() else {
            self.chosen = 0;
            return;
        };
        let has_controller = !self.now.controllers.is_empty();
        if let Some(scene) = which_scene(ctx, &choice, &mut self.chosen, self.shared.take_pressed(), has_controller) {
            self.shared.choose(scene);
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    /// Ohne Antwort geht nach dem Umschalten alles zurück.
    pub(super) fn ask_picture(&mut self, ctx: &egui::Context) {
        let Some(question) = self.shared.question() else {
            // Wer inzwischen selbst etwas geöffnet hat, behält das Fenster.
            self.only_to_ask &= self.draft.is_none() && self.delete.is_none() && !self.is_setting;
            // Danach kann noch ein Wechsel laufen, der wieder etwas fragt.
            if self.only_to_ask && !self.shared.is_asking() {
                self.only_to_ask = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        };
        let left = question.until.saturating_duration_since(Instant::now()).as_secs() + 1;
        let has_controller = !self.now.controllers.is_empty();
        if let Some(keep) = can_see(ctx, left, self.shared.take_pressed(), has_controller) {
            let _ = question.answer.send(keep);
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    pub(super) fn ask_delete(&mut self, ctx: &egui::Context) {
        let Some(index) = self.delete else { return };
        let Some(scene) = self.shared.conf().scenes.get(index).cloned() else {
            self.delete = None;
            return;
        };
        let name = scene.name;
        let answer = look::dialog(ctx, t("Szene löschen?", "Delete scene?"), 420.0, |ui| {
            ui.label(if scene.hotkey.is_some() {
                tf!(
                    "„{name}“ wird mit ihrem Tastenkürzel gelöscht.",
                    "“{name}” will be deleted together with its hotkey."
                )
            } else {
                tf!("„{name}“ wird gelöscht.", "“{name}” will be deleted.")
            });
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

impl App {
    /// Vor dem Schließen des Dialogs oder des Fensters, wenn dabei Eingaben verloren gingen.
    pub(super) fn ask_discard(&mut self, ctx: &egui::Context) {
        let Some(leaving) = self.leaving else { return };
        let answer = look::dialog(ctx, t("Änderungen verwerfen?", "Discard changes?"), 420.0, |ui| {
            ui.label(t(
                "Was Sie an dieser Szene geändert haben, ist noch nicht gespeichert.",
                "What you have changed in this scene has not been saved yet.",
            ));
            look::buttons(ui, |ui| {
                (
                    look::danger_button(ui, t("Verwerfen", "Discard")).clicked(),
                    look::button(ui, t("Weiter bearbeiten", "Keep editing")).clicked(),
                )
            })
        });
        let (discard, stay) = answer.inner;
        if discard {
            self.draft = None;
            if leaving == Leaving::Window {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if discard || stay || answer.should_close() {
            self.leaving = None;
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
