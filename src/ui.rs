//! Das Fenster: die Liste der Szenen und der Dialog, in dem eine entsteht.
use crate::scene::{Device, Limits, Now, Scene};
use crate::shared::{Report, Shared};
use crate::system::{self, autostart, keys};
use crate::{NAME, PROGRAM, messages, switch};
use eframe::egui;
use rust_bausteine::look::{self, icon, step};
use rust_bausteine::update::{Event, Updater};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// So oft sieht das Fenster nach, was angeschlossen und eingestellt ist.
const LOOK_AGAIN: Duration = Duration::from_secs(2);

/// Eine Szene, solange der Dialog offen ist.
struct Draft {
    /// ihr Platz in der Liste, bei einer neuen noch keiner
    index: Option<usize>,
    scene: Scene,
}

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
    delete: Option<usize>,
    report: Option<Report>,
    /// eine Meldung, bis sie jemand schließt
    note: Option<String>,
    shot: Option<Shot>,
}

/// Ein Bild für die README, mit erfundenen Geräten.
struct Shot {
    path: PathBuf,
    frames: u32,
    started: Instant,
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
        let logo = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
        let mut updater = Updater::new(PROGRAM);
        // bei einer Meldung ohne start: Vielleicht ist die Suche nach Updates in der Datei abgeschaltet
        if shot.is_none() && note.is_none() {
            updater.start(ctx, &shared.conf().update);
        }
        // was vor dem Öffnen war, stand schon im Infobereich
        shared.take_report();
        shared.window_is(ctx);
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
            draft: None,
            keys: None,
            delete: None,
            report: None,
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

    /// Eine neue beginnt mit dem, was gerade eingestellt ist.
    fn new_draft(&self) -> Draft {
        let current =
            |all: &[Device], id: &Option<String>| all.iter().find(|device| Some(&device.id) == id.as_ref()).cloned();
        let scene = Scene {
            monitor: current(&self.now.monitors, &self.now.monitor),
            sound: current(&self.now.sounds, &self.now.sound),
            ..Default::default()
        };
        Draft { index: None, scene }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        look::menu_bar(ui, |ui| {
            look::menu_button(ui, "Hilfe", |ui| {
                if ui.button("Was ist neu?").clicked() {
                    self.updater.whats_new(ui.ctx());
                    ui.close();
                }
                if ui.button(format!("Über {NAME}")).clicked() {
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
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut self.autostart, system::START_WITH).changed()
                && let Err(problem) = autostart::set(self.autostart)
            {
                self.note = Some(problem);
                self.autostart = autostart::is_on();
            }
            ui.weak("Das Programm läuft im Infobereich weiter, wenn dieses Fenster zu ist.");
        });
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

    fn scenes(&mut self, ui: &mut egui::Ui) {
        let scenes = self.shared.conf().scenes.clone();
        if let Some(report) = &self.report {
            for problem in &report.problems {
                warning(ui, &format!("Szene „{}“: {problem}", report.scene));
            }
        }
        if scenes.is_empty() {
            ui.heading("Noch keine Szene");
            ui.label(
                "Eine Szene merkt sich Hauptmonitor und Ton, etwa eine für den Schreibtisch und eine für den Fernseher. \
                Danach genügt zum Wechseln ein Klick oder ein Tastenkürzel.",
            );
            ui.add_space(step::S);
        }
        for (index, scene) in scenes.iter().enumerate() {
            self.scene(ui, index, scene);
            ui.add_space(step::XS);
        }
        if look::main_button(ui, "Neue Szene").clicked() {
            self.draft = Some(self.new_draft());
        }
    }

    fn scene(&mut self, ui: &mut egui::Ui, index: usize, scene: &Scene) {
        look::card(ui, |ui| {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&scene.name).font(look::bold(look::sizes(ui.ctx()).text + 2.0)));
                    if scene.is_active(&self.now) {
                        ui.colored_label(look::pal(ui).good, format!("{} aktiv", icon::CHECK));
                    }
                    if let Some(hotkey) = scene.hotkey {
                        ui.weak(hotkey.text(keys::name));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if look::icon_button(ui, icon::TRASH, &format!("„{}“ löschen", scene.name)).clicked() {
                            self.delete = Some(index);
                        }
                        if look::icon_button(ui, icon::PENCIL_SIMPLE, &format!("„{}“ bearbeiten", scene.name)).clicked()
                        {
                            self.draft = Some(Draft { index: Some(index), scene: scene.clone() });
                        }
                        if look::button(ui, "Wechseln").clicked() {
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
                    if !scene.program.is_empty() {
                        ui.label(format!("{} {}", icon::ROCKET_LAUNCH, scene.program_name()));
                    }
                });
                for (device, all) in [(&scene.monitor, &self.now.monitors), (&scene.sound, &self.now.sounds)] {
                    if let Some(device) = device.as_ref().filter(|device| device.find(all).is_none()) {
                        warning(ui, &format!("„{}“ ist gerade nicht da.", device.name));
                    }
                }
                if self.shared.is_taken(index) {
                    warning(ui, system::NO_HOTKEY);
                }
            });
        });
    }

    fn edit(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.draft.take() else { return };
        let title = if draft.index.is_some() { "Szene bearbeiten" } else { "Neue Szene" };
        let mut enter_keys = false;
        let answer = look::dialog(ctx, title, 560.0, |ui| {
            let scene = &mut draft.scene;
            look::field(ui, "Name", &mut scene.name);
            choice(ui, "Hauptmonitor", &mut scene.monitor, &self.now.monitors);
            choice(ui, "Ton", &mut scene.sound, &self.now.sounds);
            look::row(ui, "Tastenkürzel", |ui| {
                let text = scene.hotkey.map_or("Festlegen …".into(), |hotkey| hotkey.text(keys::name));
                let button = look::button(ui, &text);
                enter_keys = button.clicked();
                if scene.hotkey.is_some() && look::icon_button(ui, icon::X, "Tastenkürzel entfernen").clicked() {
                    scene.hotkey = None;
                }
                button
            });
            let has_monitor = scene.monitor.is_some();
            let mut along = |limit: Option<&str>, chosen: &mut bool, text: &str| {
                ui.add_enabled_ui(has_monitor && limit.is_none(), |ui| {
                    look::row(ui, "", |ui| ui.checkbox(chosen, text).on_disabled_hover_text(limit.unwrap_or_default()))
                });
            };
            let windows = "Offene Fenster auf den neuen Hauptmonitor mitnehmen";
            along(self.limits.windows, &mut scene.move_windows, windows);
            along(self.limits.pointer, &mut scene.move_pointer, "Mauszeiger mitnehmen");
            look::field(ui, "Programm starten", &mut scene.program).on_hover_text(
                "Programm, Verknüpfung oder Adresse wie steam://…\nLäuft es schon, startet es nicht noch einmal.",
            );
            look::row(ui, "", |ui| {
                let choose = look::button(ui, "Datei auswählen …");
                if choose.clicked()
                    && let Some(file) = rfd::FileDialog::new()
                        .set_title("Programm auswählen")
                        .add_filter("Programme", system::PROGRAMS)
                        .add_filter("Alle Dateien", &["*"])
                        .pick_file()
                {
                    scene.program = file.display().to_string();
                }
                choose
            });
            if !scene.program.trim().is_empty() {
                look::field(ui, "Startargumente", &mut scene.arguments);
            }
            let is_ready = !scene.name.trim().is_empty();
            look::buttons(ui, |ui| {
                let save = ui.add_enabled_ui(is_ready, |ui| look::main_button(ui, "Speichern").clicked()).inner;
                let cancel = look::button(ui, "Abbrechen").clicked();
                (save && is_ready, cancel)
            })
        });
        let (save, cancel) = answer.inner;
        if save {
            draft.scene.name = draft.scene.name.trim().to_owned();
            // Der Explorer kopiert Pfade mit Anführungszeichen
            draft.scene.program = draft.scene.program.trim().trim_matches('"').to_owned();
            {
                let scenes = &mut self.shared.conf().scenes;
                match draft.index.and_then(|index| scenes.get_mut(index)) {
                    Some(place) => *place = draft.scene,
                    None => scenes.push(draft.scene),
                }
            }
            self.save_scenes();
            return;
        }
        // ein Klick daneben schließt nicht, sonst wäre alles Eingegebene weg
        let esc = answer.is_top_modal && self.keys.is_none() && ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if cancel || esc {
            return;
        }
        if enter_keys {
            self.keys = Some(Default::default());
            self.shared.pause_hotkeys(true);
        }
        self.draft = Some(draft);
    }

    fn enter_keys(&mut self, ctx: &egui::Context) {
        let Some(before) = self.keys else { return };
        ctx.input_mut(|input| {
            input.events.retain(|event| !matches!(event, egui::Event::Key { .. } | egui::Event::Text(_)));
        });
        let held = if ctx.input(|input| input.focused) { keys::held(ctx) } else { Default::default() };
        let answer = look::dialog(ctx, "Tastenkürzel", 420.0, |ui| {
            ui.label("Jetzt die Tasten zusammen drücken, zum Beispiel Strg + Alt + P.");
            let shown = match held.key {
                0 if held.ctrl || held.alt || held.shift || held.win => held.text(|_| "…".into()),
                0 => "…".into(),
                _ => held.text(keys::name),
            };
            ui.heading(shown);
            if held.key != 0 && held.key != keys::ESCAPE && !held.is_usable() {
                warning(ui, "Allein geht nur F1 bis F24, sonst gehört Strg, Alt oder Win dazu.");
            }
            look::buttons(ui, |ui| look::button(ui, "Abbrechen").clicked())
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

    fn ask_delete(&mut self, ctx: &egui::Context) {
        let Some(index) = self.delete else { return };
        let Some(name) = self.shared.conf().scenes.get(index).map(|scene| scene.name.clone()) else {
            self.delete = None;
            return;
        };
        let answer = look::dialog(ctx, "Szene löschen?", 420.0, |ui| {
            ui.label(format!("„{name}“ wird mit ihrem Tastenkürzel gelöscht."));
            look::buttons(ui, |ui| {
                (look::danger_button(ui, "Löschen").clicked(), look::button(ui, "Abbrechen").clicked())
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

    fn show_note(&mut self, ctx: &egui::Context) {
        let Some(note) = &self.note else { return };
        let answer = look::dialog(ctx, "Einstellungen", 420.0, |ui| {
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

    fn screenshot(&mut self, ctx: &egui::Context) {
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
        self.enter_keys(&ctx);
        self.ask_delete(&ctx);
        self.show_note(&ctx);
        self.show_updater(&ctx);
        crate::REPLACED.store(self.is_replaced(), Relaxed);
    }
}

fn warning(ui: &mut egui::Ui, text: &str) {
    ui.colored_label(look::pal(ui).warn, format!("{} {text}", icon::WARNING));
}

/// Auswahl eines Geräts. Eines, das gerade fehlt, bleibt gewählt.
fn choice(ui: &mut egui::Ui, label: &str, chosen: &mut Option<Device>, all: &[Device]) {
    const SAME: &str = "Nicht ändern";
    look::row(ui, label, |ui| {
        let text = chosen.as_ref().map_or(SAME.to_owned(), |device| device.name.clone());
        egui::ComboBox::from_id_salt(label)
            .selected_text(text)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                let found = chosen.as_ref().and_then(|device| device.find(all)).cloned();
                if ui.selectable_label(chosen.is_none(), SAME).clicked() {
                    *chosen = None;
                }
                for (index, device) in all.iter().enumerate() {
                    // zwei gleiche Monitore haben denselben Namen
                    let twins = all.iter().filter(|other| other.name == device.name).count() > 1;
                    let name = if twins { format!("{} ({})", device.name, index + 1) } else { device.name.clone() };
                    if ui.selectable_label(found.as_ref() == Some(device), name).clicked() {
                        *chosen = Some(device.clone());
                    }
                }
            })
            .response
    });
}

fn save_image(path: &Path, img: &egui::ColorImage) -> image::ImageResult<()> {
    let [w, h] = img.resolution();
    image::save_buffer(path, img.as_raw(), w as u32, h as u32, image::ExtendedColorType::Rgba8)
}
