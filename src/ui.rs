//! Das Fenster: die Liste der Szenen und der Dialog, in dem eine entsteht.
mod ask;
mod edit;
mod enter;
mod list;
mod settings;
mod shot;

use crate::scene::{Limits, Now, Scene};
use crate::shared::{Report, Shared};
use crate::system::{self, autostart};
use crate::text::{t, tf};
use crate::{NAME, PROGRAM, messages, switch};
use edit::Draft;
use eframe::egui;
use rust_bausteine::look::{self, icon};
use rust_bausteine::update::{Event, Updater};
use shot::Shot;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// So oft sieht das Fenster nach, was angeschlossen und eingestellt ist.
const LOOK_AGAIN: Duration = Duration::from_secs(2);

pub struct App {
    shared: &'static Shared,
    updater: Updater,
    logo: egui::TextureHandle,
    now: Now,
    looked: Instant,
    limits: Limits,
    autostart: bool,
    draft: Option<Draft>,
    /// Gerade wird ein Tastenkürzel eingegeben, dies ist bisher gedrückt.
    keys: Option<crate::scene::Hotkey>,
    /// Gerade werden Tasten auf dem Controller festgelegt, dies war bisher zusammen gedrückt.
    buttons: Option<u16>,
    /// die Szene, auf der die Auswahl gerade steht
    chosen: usize,
    delete: Option<usize>,
    /// Die Einstellungen sind offen.
    is_setting: bool,
    report: Option<Report>,
    /// Das Fenster ging nur für die Frage auf, ob ein Bild da ist, und schließt sich danach wieder.
    only_to_ask: bool,
    /// eine Meldung, bis sie jemand schließt
    note: Option<String>,
    shot: Option<Shot>,
}

impl App {
    pub fn new(
        ctx: &egui::Context,
        shared: &'static Shared,
        icon: &egui::IconData,
        note: Option<String>,
        shot: Option<(PathBuf, Now)>,
    ) -> Self {
        look::set_up(ctx, look::Density::Normal);
        set_theme(ctx, &shared.conf().theme);
        let logo = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
        let mut updater = Updater::new(PROGRAM);
        // bei einer Meldung ohne start: Vielleicht ist die Suche nach Updates in der Datei abgeschaltet
        if shot.is_none() && note.is_none() {
            updater.start(ctx, &shared.conf().update);
        }
        // was vor dem Öffnen war, stand schon im Infobereich
        shared.take_report();
        shared.window_is(ctx);
        // für das zweite Bild der README
        let is_dialog = shot.is_some() && std::env::args().any(|arg| arg == "--dialog");
        let scene = shared.conf().scenes.last().filter(|_| is_dialog).cloned();
        let (shot, now) = match shot {
            Some((path, now)) => (Some(Shot { path, frames: 0, started: Instant::now() }), now),
            None => (None, switch::now()),
        };
        Self {
            shared,
            updater,
            logo: ctx.load_texture("logo", logo, egui::TextureOptions::LINEAR),
            now,
            looked: Instant::now(),
            limits: if shot.is_none() { system::limits() } else { Limits::default() },
            autostart: shot.is_none() && autostart::is_on(),
            draft: scene.map(|scene| Draft { index: Some(0), scene }),
            keys: None,
            buttons: None,
            chosen: 0,
            delete: None,
            is_setting: shot.is_some() && std::env::args().any(|arg| arg == "--settings"),
            report: None,
            only_to_ask: shared.is_asking(),
            note,
            shot,
        }
    }

    /// Die neue Version läuft schon und wartet darauf, dass diese endet.
    pub fn is_replaced(&self) -> bool {
        self.updater.replaced()
    }

    fn save(&mut self) {
        if let Err(error) = self.shared.save() {
            self.note = Some(messages::save(&error, self.shared.file()));
        }
    }

    fn save_scenes(&mut self) {
        self.save();
        self.shared.reload();
    }

    fn look_again(&mut self, ctx: &egui::Context) {
        if self.shot.is_some() {
            return;
        }
        if let Some(report) = self.shared.take_report() {
            self.report = Some(report);
            self.looked -= LOOK_AGAIN;
        }
        if self.looked.elapsed() >= LOOK_AGAIN {
            self.now = switch::now();
            self.limits = system::limits();
            self.autostart = autostart::is_on();
            self.looked = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        look::menu_bar(ui, |ui| {
            if ui.button(t("Einstellungen", "Settings")).clicked() {
                self.is_setting = true;
            }
            look::menu_button(ui, t("Hilfe", "Help"), |ui| {
                if ui.button(t("Was ist neu?", "What is new?")).clicked() {
                    self.updater.whats_new(ui.ctx());
                    ui.close();
                }
                if ui.button(tf!("Über {NAME}", "About {NAME}")).clicked() {
                    self.updater.open_about();
                    // mit der Tastatur bleibt das Menü sonst offen
                    ui.close();
                }
            });
            let settings = self.shared.conf().update.clone();
            self.updater.button(ui, &settings);
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.weak(t(
            "Das Programm läuft im Infobereich weiter, wenn dieses Fenster zu ist.",
            "The program keeps running in the system tray when this window is closed.",
        ));
        for note in &self.limits.notes {
            ui.weak(*note);
        }
        for (text, button, run) in self.limits.fixes.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.weak(text);
                if look::button(ui, button).clicked() {
                    self.note = run().err();
                    self.looked -= LOOK_AGAIN;
                }
            });
        }
    }

    fn show_note(&mut self, ctx: &egui::Context) {
        let Some(note) = &self.note else { return };
        let answer = look::dialog(ctx, t("Einstellungen", "Settings"), 420.0, |ui| {
            ui.label(note);
            look::buttons(ui, |ui| look::main_button(ui, "OK").clicked())
        });
        // verbraucht, sonst schließt Enter auch das Fenster dahinter
        let enter =
            answer.is_top_modal && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        if answer.inner || enter || answer.should_close() {
            self.note = None;
        }
    }

    fn show_updater(&mut self, ctx: &egui::Context) {
        if self.shared.look_for_updates.swap(false, Relaxed) {
            self.updater.look(ctx);
        }
        let event = self.updater.show(ctx, self.logo.id(), &mut self.shared.conf().update);
        match event {
            Some(Event::Save) => self.save(),
            Some(Event::Install(version)) => {
                self.save();
                self.updater.install(ctx, version);
            }
            None => {}
        }
        self.shared.updating.store(self.updater.is_open(), Relaxed);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshot(&ctx);
        self.look_again(&ctx);
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("footer").show(ui, |ui| self.footer(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.scenes(ui));
        });
        self.edit(&ctx);
        let is_asking = self.shared.question().is_some() || self.shared.choice().is_some();
        self.shared.listen(is_asking || self.buttons.is_some(), self.draft.is_some());
        self.enter_keys(&ctx);
        self.enter_buttons(&ctx);
        self.ask_delete(&ctx);
        self.settings(&ctx);
        self.show_note(&ctx);
        self.show_updater(&ctx);
        self.ask_scene(&ctx);
        self.ask_picture(&ctx);
        crate::REPLACED.store(self.is_replaced(), Relaxed);
    }
}

/// „light“, „dark“ oder leer für das Aussehen des Systems
fn set_theme(ctx: &egui::Context, wanted: &str) {
    ctx.set_theme(match wanted {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
}

fn warning(ui: &mut egui::Ui, text: &str) {
    ui.colored_label(look::pal(ui).warn, format!("{} {text}", icon::WARNING));
}

/// „An: Fernseher. Aus: Monitor, Zweiter Monitor.“
fn on_and_off(scene: &Scene) -> String {
    let names = |on: bool| {
        let names = scene.layout.iter().filter(|monitor| monitor.on == on).map(|monitor| monitor.device.name.as_str());
        names.collect::<Vec<_>>().join(", ")
    };
    match names(false) {
        off if off.is_empty() => tf!("An: {}", "On: {}", names(true)),
        off => tf!("An: {} · Aus: {off}", "On: {} · Off: {off}", names(true)),
    }
}
