//! Das Fenster: die Liste der Szenen und der Dialog, in dem eine entsteht.
mod ask;
mod edit;
mod enter;
mod list;
pub mod place;
mod settings;
mod shot;
#[cfg(test)]
mod tests;
mod watch;

use crate::scene::{Limits, Now, Scene};
use crate::shared::{Report, Shared};
use crate::text::{t, tf};
use crate::{NAME, PROGRAM, messages};
use edit::Draft;
use eframe::egui::{self, Key};
use rust_bausteine::look::{self, icon, step};
use rust_bausteine::update::{Event, Updater};
use shot::Shot;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;
use watch::{Seen, Watch};

pub struct App {
    shared: &'static Shared,
    updater: Updater,
    logo: egui::TextureHandle,
    /// fehlt nur, wenn erfundene Geräte zu sehen sind
    watch: Option<Watch>,
    now: Now,
    /// `now` stammt schon vom Rechner. Bis dahin fehlt nichts, es ist nur noch nicht bekannt.
    is_known: bool,
    /// Name der Szene, zu der es gerade geht
    switching: Option<String>,
    limits: Limits,
    /// Ein Knopf aus der Fußzeile arbeitet noch.
    fixing: Option<Receiver<Result<(), String>>>,
    autostart: bool,
    draft: Option<Draft>,
    /// Dabei gingen Eingaben verloren, deshalb kommt erst eine Frage.
    leaving: Option<Leaving>,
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

/// Was jemand gerade schließt.
#[derive(Clone, Copy, PartialEq)]
enum Leaving {
    Dialog,
    Window,
}

/// Bestellt ein Bild des Fensters mit erfundenen Geräten.
pub struct Picture {
    pub path: PathBuf,
    pub now: Now,
    /// mit dem Dialog einer Szene
    pub dialog: bool,
    /// mit den Einstellungen
    pub settings: bool,
}

impl App {
    pub fn new(
        ctx: &egui::Context,
        shared: &'static Shared,
        icon: &egui::IconData,
        note: Option<String>,
        picture: Option<Picture>,
    ) -> Self {
        look::set_up(ctx, look::Density::Normal);
        set_theme(ctx, &shared.conf().theme);
        let logo = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
        let mut updater = Updater::new(PROGRAM);
        // bei einer Meldung ohne start: Vielleicht ist die Suche nach Updates in der Datei abgeschaltet
        if picture.is_none() && note.is_none() {
            updater.start(ctx, &shared.conf().update);
        }
        // was vor dem Öffnen war, stand schon im Infobereich
        shared.take_report();
        shared.window_is(ctx);
        let mut watch = picture.is_none().then(|| Watch::start(ctx, watch::LOOK_AGAIN, || watch::look(shared)));
        let first = watch.as_mut().and_then(Watch::first);
        let mut app = Self {
            shared,
            updater,
            logo: ctx.load_texture("logo", logo, egui::TextureOptions::LINEAR),
            watch,
            now: Now::default(),
            is_known: false,
            switching: None,
            limits: Limits::default(),
            fixing: None,
            autostart: false,
            draft: None,
            leaving: None,
            keys: None,
            buttons: None,
            chosen: 0,
            delete: None,
            is_setting: false,
            report: None,
            // ein Wechsel, der noch läuft, zählt nicht: Dann hat jemand das Fenster selbst geöffnet
            only_to_ask: shared.question().is_some() || shared.choice().is_some(),
            note,
            shot: None,
        };
        if let Some(seen) = first {
            app.show_seen(seen);
        }
        if let Some(picture) = picture {
            app.pose(picture);
        }
        app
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

    fn show_seen(&mut self, seen: Seen) {
        Seen { now: self.now, limits: self.limits, autostart: self.autostart } = seen;
        self.is_known = true;
    }

    fn look_again(&mut self, ctx: &egui::Context) {
        let Some(watch) = &mut self.watch else { return };
        if let Some(report) = self.shared.take_report() {
            self.report = Some(report);
            watch.look_now();
        }
        self.switching = self.shared.switching();
        if let Some(seen) = watch.take() {
            self.show_seen(seen);
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn look_now(&mut self) {
        if let Some(watch) = &mut self.watch {
            watch.look_now();
        }
    }

    /// Das Fenster geht zu. Mit offenem Dialog erst nach einer Frage, außer eine neue Version wartet schon.
    fn hold_window(&mut self, ctx: &egui::Context) {
        if !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        if !self.is_replaced() && self.draft.as_ref().is_some_and(Draft::is_changed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            come_back(ctx);
            self.stop_entering();
            self.leaving = Some(Leaving::Window);
            return;
        }
        self.shared.decline();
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
        ui.weak(if self.limits.ends {
            t("Das Programm endet, wenn dieses Fenster zugeht.", "The program quits when this window is closed.")
        } else if self.limits.no_icon {
            t(
                "Das Programm läuft weiter, wenn dieses Fenster zu ist.",
                "The program keeps running when this window is closed.",
            )
        } else {
            t(
                "Das Programm läuft im Infobereich weiter, wenn dieses Fenster zu ist.",
                "The program keeps running in the system tray when this window is closed.",
            )
        });
        for note in &self.limits.notes {
            ui.weak(*note);
        }
        for (text, button, run) in self.limits.fixes.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.weak(text);
                if waiting_button(ui, self.fixing.is_none(), button, button) {
                    self.fix(ui.ctx(), run);
                }
            });
        }
    }

    /// In einem eigenen Thread, denn unter Linux antwortet dabei ein anderes Programm.
    fn fix(&mut self, ctx: &egui::Context, run: fn() -> Result<(), String>) {
        let ((done, fixing), ctx) = (channel(), ctx.clone());
        std::thread::spawn(move || {
            let _ = done.send(run());
            ctx.request_repaint();
        });
        self.fixing = Some(fixing);
    }

    fn finish_fixing(&mut self) {
        let Some(fixing) = &self.fixing else { return };
        let done = fixing.try_recv();
        if done == Err(TryRecvError::Empty) {
            return;
        }
        self.fixing = None;
        if let Ok(Err(error)) = done {
            self.note = Some(error);
        }
        self.look_now();
    }

    fn show_note(&mut self, ctx: &egui::Context) {
        let Some(note) = &self.note else { return };
        // Ein eigener Titel: Zwei Dialoge mit demselben hielte egui für einen, und dahinter können die Einstellungen offen sein.
        let answer = look::dialog(ctx, t("Hinweis", "Note"), 420.0, |ui| {
            ui.label(note);
            look::buttons(ui, |ui| look::main_button(ui, "OK").clicked())
        });
        if answer.inner || answer.should_close() {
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
    /// Vor jedem Bild, und verkleinert als Einziges: Dann kommt `ui` nicht an die Reihe, schließen lässt sich das Fenster aber.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.hold_window(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshot(&ctx);
        self.look_again(&ctx);
        self.finish_fixing();
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("footer").show(ui, |ui| self.footer(ui));
        egui::CentralPanel::default().show(ui, |ui| self.scenes(ui));
        self.edit(&ctx);
        let is_asking = self.shared.question().is_some() || self.shared.choice().is_some();
        self.shared.listen(is_asking || self.buttons.is_some(), self.draft.is_some());
        self.enter_keys(&ctx);
        self.enter_buttons(&ctx);
        self.ask_discard(&ctx);
        self.ask_delete(&ctx);
        self.settings(&ctx);
        self.show_note(&ctx);
        self.show_updater(&ctx);
        self.ask_scene(&ctx);
        self.ask_picture(&ctx);
        crate::REPLACED.store(self.is_replaced(), Relaxed);
    }
}

/// Holt das Fenster nach vorn, auch ein verkleinertes oder verdecktes. Sonst bliebe eine Frage darin unbemerkt.
pub fn come_back(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    // Unter Wayland darf sich kein Programm selbst nach vorn holen, nur um Aufmerksamkeit bitten.
    #[cfg(not(windows))]
    if crate::system::is_wayland() {
        let attention = egui::UserAttentionType::Informational;
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(attention));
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

fn warning(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let shown = egui::RichText::new(format!("{} {text}", icon::WARNING)).color(look::pal(ui).warn);
    named(ui.add(egui::Label::new(shown).wrap()), &tf!("Warnung: {text}", "Warning: {text}"))
}

/// Ein Text mit einem Symbol darin: Vorgelesen wird `name`, das Symbol selbst hat keinen.
fn named(text: egui::Response, name: &str) -> egui::Response {
    text.ctx.accesskit_node_builder(text.id, |node| node.set_value(name));
    text
}

/// In `look::row` liefe ein langer Text sonst aus dem Fenster.
pub fn wrapped_checkbox(ui: &mut egui::Ui, chosen: &mut bool, text: &str) -> egui::Response {
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
    ui.checkbox(chosen, text)
}

/// Links Text, der umbricht, rechts die Knöpfe, zusammen `width` breit. Sie stehen im Code von links nach rechts, und
/// so geht auch Tab durch sie.
fn beside<R>(
    ui: &mut egui::Ui,
    width: f32,
    text: impl FnOnce(&mut egui::Ui),
    buttons: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        let size = egui::vec2(ui.available_width() - width - step::L, look::sizes(ui.ctx()).height);
        let line = egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
        ui.allocate_ui_with_layout(size, line, text);
        let gap = ui.available_width() - width;
        ui.add_space(gap);
        buttons(ui)
    })
    .inner
}

/// Ein Knopf, der warten muss, solange etwas läuft. Er sieht dann gesperrt aus und tut nichts, behält aber den Fokus:
/// Einem wirklich gesperrten nähme ihn egui weg, und Tab begänne danach wieder oben. Vorgelesen wird `name`. Sagt, ob
/// jemand klickt. Eine gehaltene Taste zählt nur einmal, sonst ginge es nach dem Warten gleich von vorn los.
fn waiting_button(ui: &mut egui::Ui, is_free: bool, text: &str, name: &str) -> bool {
    let opacity = ui.opacity();
    if !is_free {
        ui.multiply_opacity(ui.visuals().disabled_alpha());
    }
    let button = look::button(ui, text).accessible_name(name);
    ui.set_opacity(opacity);
    if !is_free {
        button.ctx.accesskit_node_builder(button.id, egui::accesskit::Node::set_disabled);
    }
    let first = ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Key { key: Key::Enter | Key::Space, pressed: true, repeat, .. } => Some(*repeat),
            _ => None,
        })
    });
    let is_held = first == Some(true);
    is_free && button.clicked() && !is_held
}

/// So breit wird `look::button`.
fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let sizes = look::sizes(ui.ctx());
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text = ui.painter().layout_no_wrap(text.into(), font, egui::Color32::PLACEHOLDER).size().x;
    (text + 2.0 * sizes.inside).max(sizes.button)
}

/// Der Balken zum Rollen ist sonst erst mit der Maus darauf zu sehen, und niemand ahnt, dass es weitergeht.
fn visible_bar(ui: &mut egui::Ui) {
    let bar = egui::style::ScrollStyle::floating();
    ui.spacing_mut().scroll = egui::style::ScrollStyle {
        bar_width: step::S,
        floating_width: step::S,
        floating_allocated_width: step::M,
        dormant_handle_opacity: 0.6,
        active_handle_opacity: 0.6,
        ..bar
    };
}

/// Was in einem Dialog höher werden kann als das Fenster. Titel und Knöpfe bleiben stehen, dazu `lines` weitere Zeilen.
fn scrolled<R>(ui: &mut egui::Ui, lines: f32, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let sizes = look::sizes(ui.ctx());
    let line = sizes.height + sizes.between.y;
    let room = ui.ctx().content_rect().height() - 4.0 * step::XL - 2.0 * sizes.height - lines * line;
    ui.scope(|ui| {
        visible_bar(ui);
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(room).show(ui, content).inner
    })
    .inner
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
