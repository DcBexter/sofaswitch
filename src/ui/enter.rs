//! Die Eingabe eines Tastenkürzels und der Tasten auf einem Controller.
use super::{App, warning};
use crate::controller::button;
use crate::system::{self, keys};
use crate::text::t;
use eframe::egui;
use rust_bausteine::look;
use std::time::Duration;

impl App {
    pub(super) fn enter_keys(&mut self, ctx: &egui::Context) {
        let Some(before) = self.keys else { return };
        ctx.input_mut(|input| {
            input.events.retain(|event| !matches!(event, egui::Event::Key { .. } | egui::Event::Text(_)));
        });
        let held = if ctx.input(|input| input.focused) { keys::held(ctx) } else { Default::default() };
        let answer = look::dialog(ctx, t("Tastenkürzel", "Hotkey"), 420.0, |ui| {
            ui.label(t(
                "Jetzt die Tasten zusammen drücken, zum Beispiel Strg + Alt + P.",
                "Press the keys together now, for example Ctrl + Alt + P.",
            ));
            let shown = match held.key {
                0 if held.ctrl || held.alt || held.shift || held.win => held.text(|_| "…".into()),
                0 => "…".into(),
                _ => held.text(keys::name),
            };
            ui.heading(shown);
            if held.key != 0 && held.key != keys::ESCAPE && !held.is_usable() {
                warning(
                    ui,
                    t(
                        "Allein geht nur F1 bis F24, sonst gehört Strg, Alt oder Win dazu.",
                        "Only F1 to F24 work alone, all others need Ctrl, Alt or Win.",
                    ),
                );
            }
            look::buttons(ui, |ui| look::button(ui, t("Abbrechen", "Cancel")).clicked())
        });
        let is_escape = held.key == keys::ESCAPE && !held.is_usable();
        // erst beim Loslassen ist klar, dass nichts mehr dazukommt; und die Tasten lösen danach nichts mehr aus
        let is_done = held.key == 0 && before.key != 0;
        if is_done
            && before.is_usable()
            && let Some(draft) = &mut self.draft
        {
            draft.scene.hotkey = Some(before);
        }
        if answer.inner || is_escape || (is_done && before.is_usable()) {
            self.keys = None;
            self.shared.pause_hotkeys(false);
            return;
        }
        self.keys = Some(if held.key == 0 { Default::default() } else { held });
        ctx.request_repaint_after(Duration::from_millis(15));
    }

    pub(super) fn enter_buttons(&mut self, ctx: &egui::Context) {
        let Some(before) = self.buttons else { return };
        let held = self.shared.held();
        // losgelassen wird nacheinander, es zählt, was zusammen gedrückt war
        let all = if held == 0 { before } else { before | held };
        let answer = look::dialog(ctx, t("Tasten auf dem Controller", "Buttons on the controller"), 420.0, |ui| {
            ui.label(t(
                "Jetzt zwei oder mehr Tasten zusammen drücken, zum Beispiel Ansicht + Menü.",
                "Press two or more buttons together now, for example View + Menu.",
            ));
            ui.heading(if all == 0 { "…".into() } else { button::text(all) });
            if all != 0 && !button::is_usable(all) {
                warning(
                    ui,
                    t(
                        "Eine Taste allein genügt nicht, sie löst beim Spielen zu leicht aus.",
                        "One button alone is not enough, it would switch too easily while playing.",
                    ),
                );
            }
            if self.now.controllers.is_empty() {
                warning(ui, t("Gerade ist kein Controller an.", "No controller is on right now."));
            }
            if let Some(note) = system::buttons_note() {
                ui.weak(note);
            }
            look::buttons(ui, |ui| look::button(ui, t("Abbrechen", "Cancel")).clicked())
        });
        let is_done = held == 0 && button::is_usable(before);
        if is_done && let Some(draft) = &mut self.draft {
            draft.scene.buttons = before;
        }
        // eine zu kurze Eingabe beginnt von vorn
        self.buttons = Some(if held == 0 { 0 } else { all });
        if is_done || answer.should_close() || answer.inner {
            self.buttons = None;
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
}
