//! Der Dialog, in dem eine Szene entsteht.
use super::App;
use crate::controller::{self, Wanted, button};
use crate::scene::{Device, Scene, big_picture};
use crate::system::{self, keys};
use crate::text::{t, tf};
use crate::{arrange, layout};
use eframe::egui;
use rust_bausteine::look::{self, icon, step};

/// Eine Szene, solange der Dialog offen ist.
pub struct Draft {
    /// ihr Platz in der Liste, bei einer neuen noch keiner
    pub index: Option<usize>,
    pub scene: Scene,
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
        Draft { index: None, scene }
    }

    pub(super) fn edit(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.draft.take() else { return };
        let title =
            if draft.index.is_some() { t("Szene bearbeiten", "Edit scene") } else { t("Neue Szene", "New scene") };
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
                choice(ui, t("Hauptmonitor", "Main display"), &mut scene.monitor, &layout::devices(&self.now.monitors));
                arrange::show(ui, scene, &self.now.monitors);
                // dazu die aus anderen Szenen, denn der Ton vom Fernseher fehlt, solange der aus ist
                let mut sounds = self.now.sounds.clone();
                for sound in self.shared.conf().scenes.iter().filter_map(|scene| scene.sound.as_ref()) {
                    if sound.find(&sounds).is_none() {
                        sounds.push(sound.clone());
                    }
                }
                choice(ui, t("Ton", "Sound"), &mut scene.sound, &sounds);
                look::row(ui, t("Tastenkürzel", "Hotkey"), |ui| {
                    let text = scene.hotkey.map_or(t("Festlegen …", "Set …").into(), |hotkey| hotkey.text(keys::name));
                    let button = look::button(ui, &text);
                    enter_keys = button.clicked();
                    if scene.hotkey.is_some() && look::icon_button(ui, icon::X, t("Tastenkürzel entfernen", "Remove hotkey")).clicked() {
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
                let windows = t("Offene Fenster auf den neuen Hauptmonitor mitnehmen", "Take open windows along to the new main display");
                along(self.limits.windows, &mut scene.move_windows, windows);
                along(self.limits.pointer, &mut scene.move_pointer, t("Mauszeiger mitnehmen", "Take the mouse pointer along"));
                let others = self.shared.conf().scenes.clone();
                let others = others.iter().enumerate().filter(|(other, _)| Some(*other) != draft.index);
                let others: Vec<&Scene> = others.map(|(_, scene)| scene).collect();
                enter_buttons = controller_rows(ui, scene, &others, &self.now.controllers);
                look::field(ui, t("Programm starten", "Start a program"), &mut scene.program).on_hover_text(
                    t(
                        "Programm, Verknüpfung oder Adresse wie steam://…\nLäuft es schon, startet es nicht noch einmal.",
                        "Program, shortcut or address such as steam://…\nIf it is already running, it does not start again.",
                    ),
                );
                look::row(ui, "", |ui| {
                    let choose = look::button(ui, t("Datei auswählen …", "Choose file …"));
                    for (address, name) in big_picture() {
                        if look::button(ui, &name.replace("Steam ", "")).clicked() {
                            scene.program = address.into();
                            scene.arguments.clear();
                        }
                    }
                    if choose.clicked()
                        && let Some(file) = rfd::FileDialog::new()
                            .set_title(t("Programm auswählen", "Choose a program"))
                            .add_filter(t("Programme", "Programs"), system::PROGRAMS)
                            .add_filter(t("Alle Dateien", "All files"), &["*"])
                            .pick_file()
                    {
                        scene.program = file.display().to_string();
                    }
                    choose
                });
                if !scene.program.trim().is_empty() {
                    look::field(ui, t("Startargumente", "Arguments"), &mut scene.arguments);
                }
            });
            let is_ready = !draft.scene.name.trim().is_empty();
            look::buttons(ui, |ui| {
                let save =
                    ui.add_enabled_ui(is_ready, |ui| look::main_button(ui, t("Speichern", "Save")).clicked()).inner;
                let cancel = look::button(ui, t("Abbrechen", "Cancel")).clicked();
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
}

/// Womit ein Controller die Szene startet und beendet. Sagt, ob jemand Tasten festlegen will.
fn controller_rows(ui: &mut egui::Ui, scene: &mut Scene, others: &[&Scene], present: &[Device]) -> bool {
    let waits = [
        (Some(10), t("Nach 10 Sekunden zurück", "Back after 10 seconds")),
        (Some(30), t("Nach 30 Sekunden zurück", "Back after 30 seconds")),
        (Some(60), t("Nach einer Minute zurück", "Back after a minute")),
        (Some(300), t("Nach 5 Minuten zurück", "Back after 5 minutes")),
        (None, t("Nichts ändern", "Change nothing")),
    ];
    look::row(ui, t("Startet mit", "Starts with"), |ui| {
        let text = scene.controller.as_ref().map_or(t("Keinem Controller", "No controller").into(), Wanted::text);
        egui::ComboBox::from_id_salt("controller")
            .selected_text(text)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut scene.controller, None, t("Keinem Controller", "No controller"));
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
                    let name = if is_on { name } else { tf!("{name}, gerade aus", "{name}, off right now") };
                    if ui.selectable_label(is_chosen, name).clicked() {
                        scene.controller = Some(Wanted::One(device.clone()));
                    }
                }
            })
            .response
            .on_hover_text(t(
                "Um einen bestimmten zu wählen, muss er gerade an sein.",
                "To choose a particular one, it has to be on right now.",
            ))
    });
    if scene.controller.is_some() {
        look::row(ui, t("Geht er aus", "When it turns off"), |ui| {
            let of = |after: Option<u32>| {
                waits.iter().find(|wait| wait.0 == after).map_or(t("Zurück", "Back"), |wait| wait.1)
            };
            egui::ComboBox::from_id_salt("back")
                .selected_text(of(scene.back_after))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (after, text) in waits {
                        ui.selectable_value(&mut scene.back_after, after, text);
                    }
                })
                .response
        });
        if let Some(other) = others.iter().find(|other| other.controller == scene.controller) {
            let text = tf!(
                "„{}“ startet auch damit, dann fragt das Programm nach.",
                "“{}” starts with it too, so the program will ask.",
                other.name
            );
            look::row(ui, "", |ui| ui.weak(text));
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

/// Auswahl eines Geräts. Eines, das gerade fehlt, bleibt gewählt.
fn choice(ui: &mut egui::Ui, label: &str, chosen: &mut Option<Device>, all: &[Device]) {
    let same = t("Nicht ändern", "Do not change");
    look::row(ui, label, |ui| {
        let text = chosen.as_ref().map_or(same.to_owned(), |device| device.name.clone());
        egui::ComboBox::from_id_salt(label)
            .selected_text(text)
            .width(ui.available_width())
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
