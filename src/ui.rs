//! Das Fenster: die Liste der Szenen und der Dialog, in dem eine entsteht.
use crate::controller::{self, Wanted, button};
use crate::scene::{BIG_PICTURE, Device, Limits, Now, Scene};
use crate::shared::{Report, Shared};
use crate::system::{self, autostart, keys};
use crate::{NAME, PROGRAM, arrange, layout, messages, switch};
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
    /// Gerade werden Tasten auf dem Controller festgelegt, dies war bisher zusammen gedrückt.
    buttons: Option<u16>,
    /// die Szene, auf der die Auswahl gerade steht
    chosen: usize,
    delete: Option<usize>,
    report: Option<Report>,
    /// Das Fenster ging nur für die Frage auf, ob ein Bild da ist, und schließt sich danach wieder.
    only_to_ask: bool,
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

    /// Eine neue beginnt mit dem, was gerade eingestellt ist.
    fn new_draft(&self) -> Draft {
        let sound = self.now.sounds.iter().find(|device| Some(&device.id) == self.now.sound.as_ref());
        let scene = Scene {
            monitor: self.now.main().map(|monitor| monitor.device.clone()),
            sound: sound.cloned(),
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
        ui.horizontal(|ui| {
            if look::main_button(ui, "Neue Szene").clicked() {
                self.draft = Some(self.new_draft());
            }
            if self.shared.can_undo() && look::button(ui, "Letzten Wechsel rückgängig machen").clicked() {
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
                            let mut scene = scene.clone();
                            arrange::add_new(&mut scene.layout, &self.now.monitors);
                            self.draft = Some(Draft { index: Some(index), scene });
                        }
                        let up = format!("„{}“ nach oben", scene.name);
                        if index > 0 && look::icon_button(ui, icon::ARROW_UP, &up).clicked() {
                            self.shared.conf().scenes.swap(index - 1, index);
                            self.save_scenes();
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
                    if let Some(wanted) = &scene.controller {
                        ui.label(format!("{} {}", icon::GAME_CONTROLLER, wanted.text()));
                    }
                    if scene.buttons != 0 {
                        ui.label(format!("{} {} halten", icon::GAME_CONTROLLER, button::text(scene.buttons)));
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
        let mut enter_buttons = false;
        // Esc schließt dann nur die Liste
        let has_list = egui::Popup::is_any_open(ctx);
        let answer = look::dialog(ctx, title, 560.0, |ui| {
            // Mit vielen Monitoren wird er höher als das Fenster. Titel und Knöpfe bleiben dabei stehen.
            let room = ui.ctx().content_rect().height() - 4.0 * step::XL - 2.0 * look::sizes(ui.ctx()).height;
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(room).show(ui, |ui| {
                let scene = &mut draft.scene;
                look::field(ui, "Name", &mut scene.name);
                choice(ui, "Hauptmonitor", &mut scene.monitor, &layout::devices(&self.now.monitors));
                arrange::show(ui, scene, &self.now.monitors);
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
                let has_monitor = scene.has_monitors();
                let mut along = |limit: Option<&str>, chosen: &mut bool, text: &str| {
                    ui.add_enabled_ui(has_monitor && limit.is_none(), |ui| {
                        look::row(ui, "", |ui| {
                            ui.checkbox(chosen, text).on_disabled_hover_text(limit.unwrap_or_default())
                        })
                    });
                };
                let windows = "Offene Fenster auf den neuen Hauptmonitor mitnehmen";
                along(self.limits.windows, &mut scene.move_windows, windows);
                along(self.limits.pointer, &mut scene.move_pointer, "Mauszeiger mitnehmen");
                let others = self.shared.conf().scenes.clone();
                let others = others.iter().enumerate().filter(|(other, _)| Some(*other) != draft.index);
                let others: Vec<&Scene> = others.map(|(_, scene)| scene).collect();
                enter_buttons = controller_rows(ui, scene, &others, &self.now.controllers);
                look::field(ui, "Programm starten", &mut scene.program).on_hover_text(
                    "Programm, Verknüpfung oder Adresse wie steam://…\nLäuft es schon, startet es nicht noch einmal.",
                );
                look::row(ui, "", |ui| {
                    let choose = look::button(ui, "Datei auswählen …");
                    for (address, name) in BIG_PICTURE {
                        if look::button(ui, name.trim_start_matches("Steam ")).clicked() {
                            scene.program = address.into();
                            scene.arguments.clear();
                        }
                    }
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
            });
            let is_ready = !draft.scene.name.trim().is_empty();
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
                // eine andere Anordnung muss sich erst wieder bewähren
                draft.scene.kept &= draft
                    .index
                    .and_then(|index| scenes.get(index))
                    .is_some_and(|old| (&old.layout, &old.monitor) == (&draft.scene.layout, &draft.scene.monitor));
                match draft.index.and_then(|index| scenes.get_mut(index)) {
                    Some(place) => *place = draft.scene,
                    None => scenes.push(draft.scene),
                }
            }
            self.save_scenes();
            return;
        }
        // ein Klick daneben schließt nicht, sonst wäre alles Eingegebene weg
        let esc = answer.is_top_modal
            && !has_list
            && self.keys.is_none()
            && self.buttons.is_none()
            && ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if cancel || esc {
            return;
        }
        if enter_keys {
            self.keys = Some(Default::default());
            self.shared.pause_hotkeys(true);
        }
        if enter_buttons {
            self.buttons = Some(0);
            self.shared.take_pressed();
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

    fn enter_buttons(&mut self, ctx: &egui::Context) {
        let Some(before) = self.buttons else { return };
        let held = self.shared.held();
        // losgelassen wird nacheinander, es zählt, was zusammen gedrückt war
        let all = if held == 0 { before } else { before | held };
        let answer = look::dialog(ctx, "Tasten auf dem Controller", 420.0, |ui| {
            ui.label("Jetzt zwei oder mehr Tasten zusammen drücken, zum Beispiel Ansicht + Menü.");
            ui.heading(if all == 0 { "…".into() } else { button::text(all) });
            if all != 0 && !button::is_usable(all) {
                warning(ui, "Eine Taste allein genügt nicht, sie löst beim Spielen zu leicht aus.");
            }
            if self.now.controllers.is_empty() {
                warning(ui, "Gerade ist kein Controller an.");
            }
            if let Some(note) = system::BUTTONS_NOTE {
                ui.weak(note);
            }
            look::buttons(ui, |ui| look::button(ui, "Abbrechen").clicked())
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

    /// Welche Szene soll es sein? Geht mit Maus, Tastatur und Controller.
    fn ask_scene(&mut self, ctx: &egui::Context) {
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
        look::dialog(ctx, "Welche Szene?", 480.0, |ui| {
            if let Some(controller) = &choice.controller {
                ui.label(format!("„{}“ ist an.", controller.name));
            }
            let names = choice.scenes.iter().map(|scene| scene.name.as_str()).chain(["Nichts ändern"]);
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
                ui.weak("Auf dem Controller: Steuerkreuz und A, B ändert nichts.");
            }
        });
        if is_done || is_no {
            self.shared.choose(choice.scenes.get(self.chosen).filter(|_| !is_no).cloned());
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    /// Nach dem Umschalten: Ist ein Bild da? Ohne Antwort geht alles zurück.
    fn ask_picture(&mut self, ctx: &egui::Context) {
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
        let answer = look::dialog(ctx, "Ist alles gut zu sehen?", 420.0, |ui| {
            ui.label("Die Monitore sind umgeschaltet. Diese Frage kommt für jede Szene nur einmal.");
            ui.weak(format!("Ohne Antwort ist in {left} Sekunden alles wieder wie vorher."));
            if !self.now.controllers.is_empty() {
                ui.weak("Auf dem Controller: A lässt es so, B geht zurück.");
            }
            look::buttons(ui, |ui| (look::main_button(ui, "So lassen").clicked(), look::button(ui, "Zurück").clicked()))
        });
        let (keep, back) = (answer.inner.0 || pressed & button::A != 0, answer.inner.1 || pressed & button::B != 0);
        if keep || back {
            let _ = question.answer.send(keep);
        }
        ctx.request_repaint_after(Duration::from_millis(30));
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
        let is_asking = self.shared.question().is_some() || self.shared.choice().is_some();
        self.shared.listen(is_asking || self.buttons.is_some(), self.draft.is_some());
        self.enter_keys(&ctx);
        self.enter_buttons(&ctx);
        self.ask_delete(&ctx);
        self.show_note(&ctx);
        self.show_updater(&ctx);
        self.ask_scene(&ctx);
        self.ask_picture(&ctx);
        crate::REPLACED.store(self.is_replaced(), Relaxed);
    }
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
        off if off.is_empty() => format!("An: {}", names(true)),
        off => format!("An: {} · Aus: {off}", names(true)),
    }
}

/// Was eine Szene ändert, für die Auswahl.
fn changes(scene: &Scene) -> String {
    let monitors = match &scene.monitor {
        _ if !scene.layout.is_empty() => Some(on_and_off(scene)),
        monitor => monitor.as_ref().map(|monitor| format!("Hauptmonitor: {}", monitor.name)),
    };
    let sound = scene.sound.as_ref().map(|sound| format!("Ton: {}", sound.name));
    let program = Some(scene.program_name()).filter(|name| !name.is_empty()).map(str::to_owned);
    [monitors, sound, program].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Womit ein Controller die Szene startet und beendet. Sagt, ob jemand Tasten festlegen will.
fn controller_rows(ui: &mut egui::Ui, scene: &mut Scene, others: &[&Scene], present: &[Device]) -> bool {
    const WAITS: [(Option<u32>, &str); 5] = [
        (Some(10), "Nach 10 Sekunden zurück"),
        (Some(30), "Nach 30 Sekunden zurück"),
        (Some(60), "Nach einer Minute zurück"),
        (Some(300), "Nach 5 Minuten zurück"),
        (None, "Nichts ändern"),
    ];
    look::row(ui, "Startet mit", |ui| {
        let text = scene.controller.as_ref().map_or("Keinem Controller".into(), Wanted::text);
        egui::ComboBox::from_id_salt("controller")
            .selected_text(text)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut scene.controller, None, "Keinem Controller");
                for wanted in [Wanted::Any, Wanted::Bluetooth, Wanted::Usb] {
                    let text = wanted.text();
                    ui.selectable_value(&mut scene.controller, Some(wanted), text);
                }
                // auch die, die gerade aus sind, aber schon in einer Szene stehen
                let mut known: Vec<(&Device, bool)> = present.iter().map(|device| (device, true)).collect();
                let used = others.iter().copied().filter_map(|scene| scene.controller.as_ref());
                let own = scene.controller.clone();
                for wanted in used.chain(&own) {
                    if let Wanted::One(device) = wanted
                        && !known.iter().any(|(other, _)| other.id == device.id)
                    {
                        known.push((device, false));
                    }
                }
                for (device, is_on) in known {
                    let is_chosen = matches!(&scene.controller, Some(Wanted::One(own)) if own.id == device.id);
                    let name = controller::name(device);
                    let name = if is_on { name } else { format!("{name}, gerade aus") };
                    if ui.selectable_label(is_chosen, name).clicked() {
                        scene.controller = Some(Wanted::One(device.clone()));
                    }
                }
            })
            .response
            .on_hover_text("Um einen bestimmten zu wählen, muss er gerade an sein.")
    });
    if scene.controller.is_some() {
        look::row(ui, "Geht er aus", |ui| {
            let of = |after: Option<u32>| WAITS.iter().find(|wait| wait.0 == after).map_or("Zurück", |wait| wait.1);
            egui::ComboBox::from_id_salt("back")
                .selected_text(of(scene.back_after))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (after, text) in WAITS {
                        ui.selectable_value(&mut scene.back_after, after, text);
                    }
                })
                .response
        });
        if let Some(other) = others.iter().find(|other| other.controller == scene.controller) {
            let text = format!("„{}“ startet auch damit, dann fragt das Programm nach.", other.name);
            look::row(ui, "", |ui| ui.weak(text));
        }
    }
    let mut enter = false;
    look::row(ui, "Controller-Tasten", |ui| {
        let text = if scene.buttons == 0 { "Festlegen …".into() } else { button::text(scene.buttons) };
        let choose = look::button(ui, &text).on_hover_text("Wechselt, wenn man sie eine Sekunde lang hält.");
        enter = choose.clicked();
        if scene.buttons != 0 && look::icon_button(ui, icon::X, "Controller-Tasten entfernen").clicked() {
            scene.buttons = 0;
        }
        choose
    });
    enter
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
