//! Die Einstellungen.
use super::{App, set_theme, wrapped_checkbox};
use crate::system::{self, autostart};
use crate::text::{self, t};
use eframe::egui;
use rust_bausteine::look::{self, step};

impl App {
    /// Alles gilt sofort.
    pub(super) fn settings(&mut self, ctx: &egui::Context) {
        if !self.is_setting {
            return;
        }
        let as_system = t("Wie im System", "As in the system");
        let mut conf = self.shared.conf().clone();
        let answer = look::dialog(ctx, t("Einstellungen", "Settings"), 480.0, |ui| {
            let languages = [("", as_system), ("de", "Deutsch"), ("en", "English")];
            let language = radios(ui, t("Sprache", "Language"), &mut conf.language, &languages);
            let themes = [("", as_system), ("light", t("Hell", "Light")), ("dark", t("Dunkel", "Dark"))];
            let theme = radios(ui, t("Aussehen", "Look"), &mut conf.theme, &themes);
            let start = tick(ui, "Start", &mut self.autostart, system::start_with());
            let mut looks = !conf.update.off;
            let at_start = t(
                "Beim Start nach Updates suchen (höchstens alle 6 Stunden)",
                "Look for updates at start (every 6 hours at most)",
            );
            let updates = tick(ui, "Updates", &mut looks, at_start);
            conf.update.off = !looks;
            look::row(ui, "", |ui| {
                let now = look::button(ui, t("Jetzt suchen", "Look now"));
                if now.clicked() {
                    self.updater.look(ctx);
                }
                now
            });
            let close = look::buttons(ui, |ui| look::main_button(ui, t("Schließen", "Close")).clicked());
            (language, theme, start, updates, close)
        });
        let (language, theme, start, updates, close) = answer.inner;
        if language || theme || updates {
            text::set_language(&conf.language);
            set_theme(ctx, &conf.theme);
            {
                let mut kept = self.shared.conf();
                (kept.language, kept.theme, kept.update.off) = (conf.language, conf.theme, conf.update.off);
            }
            self.save();
        }
        if language {
            // Die Hinweise unten im Fenster und das Menü im Infobereich wechseln mit
            self.look_now();
            self.shared.renew_menu();
        }
        if start {
            if let Err(problem) = autostart::set(self.autostart) {
                self.note = Some(problem);
                self.autostart = autostart::is_on();
            }
            self.look_now();
        }
        if close || answer.should_close() {
            self.is_setting = false;
        }
    }
}

/// Eine Zeile, in der genau eines gilt. Sagt, ob sich etwas geändert hat.
fn radios(ui: &mut egui::Ui, label: &str, chosen: &mut String, all: &[(&str, &str)]) -> bool {
    let mut changed = false;
    look::row(ui, label, |ui| {
        let row = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = step::L;
            for (key, name) in all {
                changed |= ui.radio_value(chosen, (*key).to_owned(), *name).changed();
            }
        });
        row.response
    });
    changed
}

/// Ein Kästchen, dessen Text umbricht. Sagt, ob sich etwas geändert hat.
fn tick(ui: &mut egui::Ui, label: &str, chosen: &mut bool, text: &str) -> bool {
    look::row(ui, label, |ui| wrapped_checkbox(ui, chosen, text)).changed()
}
