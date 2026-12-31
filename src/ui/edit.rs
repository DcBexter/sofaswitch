//! Der Dialog, in dem eine Szene entsteht.
use super::{App, Leaving, scrolled, warning, wrapped_checkbox};
use crate::controller::{self, Wanted, button};
use crate::scene::{Device, Hotkey, Limits, Now, Scene, big_picture};
use crate::system::{self, keys};
use crate::text::{t, tf};
use crate::{arrange, layout};
use eframe::egui;
use rust_bausteine::look::{self, icon};

/// Eine Szene, solange der Dialog offen ist.
pub struct Draft {
    /// ihr Platz in der Liste, bei einer neuen noch keiner
    pub index: Option<usize>,
    pub scene: Scene,
    /// So war sie, als der Dialog aufging.
    before: Scene,
}

impl Draft {
    pub fn new(index: Option<usize>, mut scene: Scene) -> Self {
        // Das tut der Dialog beim Anzeigen ohnehin, eingegeben hat es niemand.
        arrange::agree(&mut scene);
        Draft { index, before: scene.clone(), scene }
    }

    pub fn is_changed(&self) -> bool {
        self.scene != self.before
    }

    /// Warum sie sich so nicht speichern lässt.
    fn problem(&self) -> Option<&'static str> {
        if self.scene.name.trim().is_empty() {
            Some(t("Es fehlt noch ein Name.", "It still needs a name."))
        } else if !self.scene.does_something() {
            Some(t(
                "Die Szene ändert noch nichts: Monitor, Ton oder Programm auswählen.",
                "The scene does not change anything yet: choose a display, sound or program.",
            ))
        } else {
            None
        }
    }
}

/// Was im Dialog neben der Szene selbst zu sehen ist.
struct Around<'a> {
    now: &'a Now,
    limits: &'a Limits,
    others: Vec<Scene>,
}

/// Was jemand im Dialog gedrückt hat.
#[derive(PartialEq)]
enum Pressed {
    Save,
    Cancel,
    EnterKeys,
    EnterButtons,
}

impl App {
    /// Eine neue beginnt mit dem, was gerade eingestellt ist.
    pub(super) fn new_draft(&self) -> Draft {
        let sound = self.now.sounds.iter().find(|device| Some(&device.id) == self.now.sound.as_ref());
        let scene = Scene {
            monitor: self.now.main().map(|monitor| monitor.device.clone()),
            sound: sound.cloned(),
            ..Default::default()
        };
        Draft::new(None, scene)
    }

    pub(super) fn edit(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.draft.take() else { return };
        let title =
            if draft.index.is_some() { t("Szene bearbeiten", "Edit scene") } else { t("Neue Szene", "New scene") };
        // Esc schließt dann nur die Liste
        let has_list = egui::Popup::is_any_open(ctx);
        let mut others = self.shared.conf().scenes.clone();
        if let Some(index) = draft.index.filter(|index| *index < others.len()) {
            others.remove(index);
        }
        let around = Around { now: &self.now, limits: &self.limits, others };
        let answer = look::dialog(ctx, title, 560.0, |ui| {
            let enter = scrolled(ui, 0.0, |ui| rows(ui, &mut draft.scene, &around));
            enter.or(save_or_cancel(ui, draft.problem()))
        });
        // ein Klick daneben schließt nicht, sonst wäre alles Eingegebene weg
        let esc = answer.is_top_modal && !has_list && ctx.input(|input| input.key_pressed(egui::Key::Escape));
        match answer.inner {
            Some(Pressed::Save) => return self.store(draft),
            Some(Pressed::EnterKeys) => {
                self.keys = Some(Default::default());
                self.shared.pause_hotkeys(true);
            }
            Some(Pressed::EnterButtons) => {
                self.buttons = Some(0);
                self.shared.take_pressed();
            }
            pressed if pressed == Some(Pressed::Cancel) || esc => {
                if !draft.is_changed() {
                    return;
                }
                self.leaving = Some(Leaving::Dialog);
            }
            _ => {}
        }
        self.draft = Some(draft);
    }

    fn store(&mut self, Draft { index, mut scene, .. }: Draft) {
        scene.name = scene.name.trim().to_owned();
        // Der Explorer kopiert Pfade mit Anführungszeichen
        scene.program = scene.program.trim().trim_matches('"').to_owned();
        {
            let scenes = &mut self.shared.conf().scenes;
            match index.and_then(|index| scenes.get_mut(index)) {
                Some(old) => {
                    // Eine andere Anordnung muss sich erst wieder bewähren. Das Ja kann gekommen sein, während der Dialog
                    // offen war.
                    scene.kept = old.kept && scene.is_arranged_like(old);
                    *old = scene;
                }
                None => {
                    scene.kept = false;
                    scenes.push(scene);
                }
            }
        }
        self.save_scenes();
    }
}

fn save_or_cancel(ui: &mut egui::Ui, problem: Option<&str>) -> Option<Pressed> {
    look::buttons(ui, |ui| {
        let save = |ui: &mut egui::Ui| look::main_button(ui, t("Speichern", "Save")).clicked();
        let save = ui.add_enabled_ui(problem.is_none(), save).inner;
        let cancel = look::button(ui, t("Abbrechen", "Cancel")).clicked();
        if let Some(problem) = problem {
            ui.add(egui::Label::new(egui::RichText::new(problem).weak()).wrap());
        }
        if save { Some(Pressed::Save) } else { cancel.then_some(Pressed::Cancel) }
    })
}

/// Alles, was sich an einer Szene einstellen lässt.
fn rows(ui: &mut egui::Ui, scene: &mut Scene, around: &Around) -> Option<Pressed> {
    look::field(ui, "Name", &mut scene.name);
    if around.others.iter().any(|other| other.name == scene.name.trim()) {
        hint(
            ui,
            t(
                "Eine andere Szene heißt genauso. Dann sind beide nicht zu unterscheiden.",
                "Another scene has the same name. Then the two cannot be told apart.",
            ),
        );
    }
    choice(ui, t("Hauptmonitor", "Main display"), &mut scene.monitor, &layout::devices(&around.now.monitors));
    arrange::show(ui, scene, &around.now.monitors);
    // dazu die aus anderen Szenen, denn der Ton vom Fernseher fehlt, solange der aus ist
    let mut sounds = around.now.sounds.clone();
    for sound in around.others.iter().chain([&*scene]).filter_map(|scene| scene.sound.as_ref()) {
        if sound.find(&sounds).is_none() {
            sounds.push(sound.clone());
        }
    }
    choice(ui, t("Ton", "Sound"), &mut scene.sound, &sounds);
    let keys = hotkey_row(ui, scene, &around.others).then_some(Pressed::EnterKeys);
    along_rows(ui, scene, around.limits);
    let buttons = controller_rows(ui, scene, &around.others, &around.now.controllers);
    program_rows(ui, scene);
    keys.or(buttons.then_some(Pressed::EnterButtons))
}

/// Unter der Zeile, zu der es gehört. Verboten ist damit nichts.
fn hint(ui: &mut egui::Ui, text: &str) {
    look::row(ui, "", |ui| warning(ui, text));
}

fn hotkey_row(ui: &mut egui::Ui, scene: &mut Scene, others: &[Scene]) -> bool {
    let mut enter = false;
    look::row(ui, t("Tastenkürzel", "Hotkey"), |ui| {
        let text = scene.hotkey.map_or(t("Festlegen …", "Set …").into(), |hotkey| hotkey.text(keys::name));
        let button = look::button(ui, &text);
        enter = button.clicked();
        let remove = t("Tastenkürzel entfernen", "Remove hotkey");
        if scene.hotkey.is_some() && look::icon_button(ui, icon::X, remove).clicked() {
            scene.hotkey = None;
        }
        button
    });
    if scene.hotkey.is_some_and(Hotkey::is_everyday) {
        hint(
            ui,
            t(
                "Dieses Kürzel brauchen viele Programme selbst, etwa zum Kopieren oder Schließen. Dort geht es dann \
                    nicht mehr. Besser ist eines mit Strg + Alt.",
                "Many programs need this hotkey themselves, such as for copying or closing. It will no longer work \
                    there. One with Ctrl + Alt is better.",
            ),
        );
    }
    #[cfg(windows)]
    if let Some(sign) = scene.hotkey.and_then(keys::typed) {
        hint(
            ui,
            &tf!(
                "Mit denselben Tasten schreibt man „{sign}“, denn AltGr ist für Windows Strg + Alt. Das geht dann in \
                    keinem Programm mehr.",
                "The same keys type “{sign}”, because to Windows AltGr is Ctrl + Alt. That will no longer work in any \
                    program."
            ),
        );
    }
    if let Some(other) = others.iter().find(|other| other.hotkey.is_some() && other.hotkey == scene.hotkey) {
        hint(
            ui,
            &tf!(
                "„{}“ hat dasselbe Tastenkürzel. Es wirkt nur bei einer der beiden Szenen.",
                "“{}” has the same hotkey. It works for only one of the two scenes.",
                other.name
            ),
        );
    }
    enter
}

/// Was beim Wechsel des Hauptmonitors mitzieht.
fn along_rows(ui: &mut egui::Ui, scene: &mut Scene, limits: &Limits) {
    let has_monitor = scene.has_monitors();
    let windows =
        t("Offene Fenster auf den neuen Hauptmonitor mitnehmen", "Take open windows along to the new main display");
    let pointer = t("Mauszeiger mitnehmen", "Take the mouse pointer along");
    for (limit, chosen, text) in
        [(limits.windows, &mut scene.move_windows, windows), (limits.pointer, &mut scene.move_pointer, pointer)]
    {
        ui.add_enabled_ui(has_monitor && limit.is_none(), |ui| {
            let limit = limit.unwrap_or_default();
            look::row(ui, "", |ui| wrapped_checkbox(ui, chosen, text).on_disabled_hover_text(limit))
        });
    }
}

fn program_rows(ui: &mut egui::Ui, scene: &mut Scene) {
    look::field(ui, t("Programm starten", "Start a program"), &mut scene.program).on_hover_text(t(
        "Programm, Verknüpfung oder Adresse wie steam://…\nLäuft es schon, startet es nicht noch einmal.",
        "Program, shortcut or address such as steam://…\nIf it is already running, it does not start again.",
    ));
    look::row(ui, "", |ui| {
        ui.horizontal_wrapped(|ui| {
            if look::button(ui, t("Datei auswählen …", "Choose file …")).clicked()
                && let Some(file) = rfd::FileDialog::new()
                    .set_title(t("Programm auswählen", "Choose a program"))
                    .add_filter(t("Programme", "Programs"), system::PROGRAMS)
                    .add_filter(t("Alle Dateien", "All files"), &["*"])
                    .pick_file()
            {
                scene.program = file.display().to_string();
            }
            for (address, name) in big_picture() {
                if look::button(ui, &name.replace("Steam ", "")).clicked() {
                    scene.program = address.into();
                    scene.arguments.clear();
                }
            }
        })
        .response
    });
    if !scene.program.trim().is_empty() {
        look::field(ui, t("Startargumente", "Arguments"), &mut scene.arguments);
    }
}

/// Womit ein Controller die Szene startet und beendet. Sagt, ob jemand Tasten festlegen will.
fn controller_rows(ui: &mut egui::Ui, scene: &mut Scene, others: &[Scene], present: &[Device]) -> bool {
    controller_row(ui, scene, others, present);
    if scene.controller.is_some() {
        back_row(ui, scene);
        if let Some(other) = others.iter().find(|other| other.controller == scene.controller) {
            let text = tf!(
                "„{}“ startet auch damit, dann fragt das Programm nach.",
                "“{}” starts with it too, so the program will ask.",
                other.name
            );
            look::row(ui, "", |ui| ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap()));
        }
    }
    let mut enter = false;
    look::row(ui, t("Controller-Tasten", "Controller buttons"), |ui| {
        let text = if scene.buttons == 0 { t("Festlegen …", "Set …").into() } else { button::text(scene.buttons) };
        let choose = look::button(ui, &text).on_hover_text(t(
            "Wechselt, wenn man sie eine Sekunde lang hält.",
            "Switches when they are held for a second.",
        ));
        enter = choose.clicked();
        if scene.buttons != 0
            && look::icon_button(ui, icon::X, t("Controller-Tasten entfernen", "Remove controller buttons")).clicked()
        {
            scene.buttons = 0;
        }
        choose
    });
    enter
}

fn controller_row(ui: &mut egui::Ui, scene: &mut Scene, others: &[Scene], present: &[Device]) {
    let none = t("Keinem Controller", "No controller");
    let known = known_controllers(scene, others, present);
    look::row(ui, t("Startet mit", "Starts with"), |ui| {
        let text = scene.controller.as_ref().map_or(none.into(), Wanted::text);
        let list = |ui: &mut egui::Ui| {
            ui.selectable_value(&mut scene.controller, None, none);
            for wanted in [Wanted::Any, Wanted::Bluetooth, Wanted::Usb] {
                let text = wanted.text();
                ui.selectable_value(&mut scene.controller, Some(wanted), text);
            }
            for (device, is_on) in known {
                let is_chosen = matches!(&scene.controller, Some(Wanted::One(own)) if own.id == device.id);
                let name = controller::name(&device);
                let name = if is_on { name } else { tf!("{name}, gerade aus", "{name}, off right now") };
                if ui.selectable_label(is_chosen, name).clicked() {
                    scene.controller = Some(Wanted::One(device));
                }
            }
        };
        let list = egui::ComboBox::from_id_salt("controller")
            .selected_text(text)
            .width(ui.available_width())
            .truncate()
            .show_ui(ui, list);
        list.response.on_hover_text(t(
            "Um einen bestimmten zu wählen, muss er gerade an sein.",
            "To choose a particular one, it has to be on right now.",
        ))
    });
}

/// Alle, die gerade an sind, und die, die aus sind, aber schon in einer Szene stehen.
fn known_controllers(scene: &Scene, others: &[Scene], present: &[Device]) -> Vec<(Device, bool)> {
    let mut known: Vec<(Device, bool)> = present.iter().map(|device| (device.clone(), true)).collect();
    for wanted in others.iter().chain([scene]).filter_map(|scene| scene.controller.as_ref()) {
        if let Wanted::One(device) = wanted
            && !known.iter().any(|(other, _)| other.id == device.id)
        {
            known.push((device.clone(), false));
        }
    }
    known
}

fn back_row(ui: &mut egui::Ui, scene: &mut Scene) {
    let waits = [
        (Some(10), t("Nach 10 Sekunden zurück", "Back after 10 seconds")),
        (Some(30), t("Nach 30 Sekunden zurück", "Back after 30 seconds")),
        (Some(60), t("Nach einer Minute zurück", "Back after a minute")),
        (Some(300), t("Nach 5 Minuten zurück", "Back after 5 minutes")),
        (None, t("Nichts ändern", "Change nothing")),
    ];
    look::row(ui, t("Geht er aus", "When it turns off"), |ui| {
        let chosen = waits.iter().find(|wait| wait.0 == scene.back_after);
        egui::ComboBox::from_id_salt("back")
            .selected_text(chosen.map_or(t("Zurück", "Back"), |wait| wait.1))
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (after, text) in waits {
                    ui.selectable_value(&mut scene.back_after, after, text);
                }
            })
            .response
    });
}

/// Auswahl eines Geräts. Eines, das gerade fehlt, bleibt gewählt.
fn choice(ui: &mut egui::Ui, label: &str, chosen: &mut Option<Device>, all: &[Device]) {
    let same = t("Nicht ändern", "Do not change");
    look::row(ui, label, |ui| {
        let text = chosen.as_ref().map_or(same.to_owned(), |device| device.name.clone());
        egui::ComboBox::from_id_salt(label)
            .selected_text(text)
            .width(ui.available_width())
            .truncate()
            .show_ui(ui, |ui| {
                let found = chosen.as_ref().and_then(|device| device.find(all)).cloned();
                if ui.selectable_label(chosen.is_none(), same).clicked() {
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
