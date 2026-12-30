#![windows_subsystem = "windows"]
//! SofaSwitch: schaltet Monitore, Ton und Fenster gemeinsam um, aus dem Infobereich, mit einem Tastenkürzel oder einem
//! Controller.
//!
//! - `--hidden` startet ohne Fenster, so ruft es der Eintrag im Autostart auf
//! - `--quit` beendet das laufende Programm, das braucht das Setup
//! - `--replace` wartet, bis die Version davor beendet ist, so startet die Update-Funktion die neue
//! - `--scene Name` wechselt unter Linux zu einer Szene, für Tastenkürzel in den Einstellungen des Desktops
//! - `--screenshot bild.png` speichert ein Bild des Fensters mit erfundenen Geräten und beendet das Programm, mit
//!   `--dialog` eines vom Dialog einer Szene, mit `--settings` eines der Einstellungen, mit `--language en` auf Englisch
//!
//! Aussehen, Einstellungen und Updates kommen aus <https://github.com/DcBexter/rust-bausteine>.
mod arrange;
mod controller;
mod former;
mod key_names;
mod layout;
mod messages;
mod scene;
mod shared;
mod switch;
#[cfg_attr(windows, path = "win/mod.rs")]
#[cfg_attr(not(windows), path = "linux/mod.rs")]
mod system;
mod text;
mod ui;

use eframe::egui;
use layout::Monitor;
use rust_bausteine::settings;
use rust_bausteine::update::{Program, TEXTS};
use scene::{Area, Conf, Device, Hotkey, Now, Scene};
use shared::Shared;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::channel;
use system::{autostart, single};
use text::{is_german, t, tf};

pub const NAME: &str = "SofaSwitch";
const ABOUT: &str = "Switches displays, sound and windows with one click, hotkey or controller";

/// Die Dateinamen nie ändern: Veröffentlichte Versionen suchen genau danach.
pub const PROGRAM: Program = Program {
    name: NAME,
    about: ABOUT,
    repo: env!("CARGO_PKG_REPOSITORY"),
    version: env!("CARGO_PKG_VERSION"),
    licence: include_str!("../LICENSE"),
    exe: "SofaSwitch.exe",
    tar_gz: "SofaSwitch-Linux-x86_64.tar.gz",
    deb: "SofaSwitch-Linux-amd64.deb",
    rpm: "SofaSwitch-Linux-x86_64.rpm",
    licences: "LIZENZEN.txt",
    in_archive: "bin/sofaswitch",
    packaged: "/usr/bin/sofaswitch",
    companions: &[],
    start_args: &["--replace"],
    terminal: false,
    special: || None,
    translate: translated,
};

/// Die neue Version läuft schon, diese endet mit ihrem Fenster.
pub static REPLACED: AtomicBool = AtomicBool::new(false);

/// Die Texte aus dem Update-Fenster in der Sprache des Programms.
fn translated(english: &'static str) -> &'static str {
    if !is_german() {
        return english;
    }
    if english == ABOUT {
        return "Schaltet Monitore, Ton und Fenster mit einem Klick, Tastenkürzel oder Controller um";
    }
    TEXTS.iter().find(|text| text.0 == english).map_or(english, |text| text.1)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|arg| arg == name);
    if has("--quit") {
        single::quit_other();
        return ExitCode::SUCCESS;
    }
    text::set_language(&value_of(&args, "--language").unwrap_or_default());
    if let Some(new) = former::successor() {
        let started = std::process::Command::new(new).args(&args).spawn();
        return if started.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let file = settings::folder(NAME, "sofaswitch").unwrap_or_default().join("settings.json");
    if let Some(name) = value_of(&args, "--scene")
        && let Some(code) = single::switch_other(&name, &file)
    {
        return code;
    }
    let shot = value_of(&args, "--screenshot").map(PathBuf::from);
    if shot.is_none() && single::is_second(has("--replace")) {
        single::show_other();
        return ExitCode::SUCCESS;
    }
    system::set_up();
    if shot.is_none() {
        former::copy_settings(&file);
        autostart::rename_former();
    }

    let (open, wanted) = channel();
    if let Some(path) = shot {
        let (conf, now) = example();
        let picture = ui::Picture { path, now, dialog: has("--dialog"), settings: has("--settings") };
        show(Shared::new(file, conf, open), None, Some(picture));
        return ExitCode::SUCCESS;
    }
    let (conf, mut note) = match settings::load::<Conf>(&file) {
        Ok(found) => (found.unwrap_or_default(), None),
        Err(problem) => (Conf::default(), Some(messages::load(&problem, &file))),
    };
    text::set_language(&conf.language);
    if !has(autostart::HIDDEN) || note.is_some() {
        let _ = open.send(());
    }
    let shared = Shared::new(file, conf, open);
    shared.start();
    // ohne Infobereich wäre das Programm nach dem Schließen nicht mehr zu erreichen
    while wanted.recv().is_ok() {
        show(shared, note.take(), None);
        if REPLACED.load(Relaxed) || !shared.is_running() {
            break;
        }
        shared.tell_it_stays();
    }
    shared.remove_icon();
    ExitCode::SUCCESS
}

/// Öffnet das Fenster und kehrt zurück, wenn es zu ist.
fn show(shared: &'static Shared, note: Option<String>, picture: Option<ui::Picture>) {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/icon.png")).expect("icon.png");
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([760.0, 720.0])
        .with_min_inner_size([560.0, 480.0])
        .with_icon(icon.clone())
        // so findet Linux den Starter und damit Symbol und Namen
        .with_app_id("sofaswitch");
    let options = || eframe::NativeOptions { viewport: viewport.clone(), ..Default::default() };
    shared.is_open.store(true, Relaxed);
    let run = rust_bausteine::window::run(
        NAME,
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, shared, &icon, note, picture)))),
    );
    shared.is_open.store(false, Relaxed);
    shared.updating.store(false, Relaxed);
    shared.listen(false, false);
    // falls das Fenster mitten in der Eingabe eines Tastenkürzels zuging
    shared.pause_hotkeys(false);
    if let Err(error) = run {
        // ohne Konsole bliebe der Fehler sonst unsichtbar
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(tf!("Das Fenster von {NAME} öffnet sich nicht", "The window of {NAME} does not open"))
            .set_description(error.to_string())
            .show();
    }
}

/// Was hinter einem Argument steht, etwa der Pfad hinter `--screenshot`.
fn value_of(args: &[String], name: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == name)?;
    args.get(at + 1).cloned()
}

/// Für das Bild in der README: nichts vom eigenen Rechner.
fn example() -> (Conf, Now) {
    let device = |name: &str| Device { id: name.into(), name: name.into() };
    let monitor = |name: &str, on, main, left, width, height, rate| Monitor {
        device: device(name),
        on,
        main,
        area: Area { left, top: 0, right: left + width, bottom: height },
        width: width as u32,
        height: height as u32,
        rate,
        scale: 1.0,
        ..Default::default()
    };
    let desk = monitor(t("Monitor am Schreibtisch", "Desk monitor"), true, true, 0, 2560, 1440, 144_000);
    let side = monitor(t("Zweiter Monitor", "Second monitor"), true, false, 2560, 1920, 1080, 60_000);
    let tv = monitor(t("Fernseher", "TV"), false, false, 4480, 3840, 2160, 120_000);
    let (speakers, tv_sound) = (device(t("Lautsprecher", "Speakers")), device(t("Fernseher (HDMI)", "TV (HDMI)")));
    let hotkey = |key| Some(Hotkey { ctrl: true, alt: true, key, ..Default::default() });
    let monitors = vec![desk, side, tv];
    let scene = |name: &str, on: [bool; 3], sound: &Device, key, program: &str| {
        let main = on.iter().position(|on| *on).unwrap_or(0);
        let mut layout = monitors.clone();
        for (at, monitor) in layout.iter_mut().enumerate() {
            (monitor.on, monitor.main) = (on[at], at == main);
        }
        Scene {
            name: name.into(),
            monitor: Some(layout[main].device.clone()),
            layout,
            sound: Some(sound.clone()),
            hotkey: hotkey(key),
            program: program.into(),
            ..Default::default()
        }
    };
    let mut scenes = vec![
        scene(t("Schreibtisch", "Desk"), [true, true, false], &speakers, 0x53, ""),
        scene(t("Wohnzimmer", "Living room"), [false, false, true], &tv_sound, 0x57, scene::big_picture()[0].0),
        scene(t("Filmabend", "Movie night"), [true, false, true], &tv_sound, 0x46, r"C:\Program Files\VLC\VLC.exe"),
    ];
    scenes[1].controller = Some(controller::Wanted::Bluetooth);
    let film = &mut scenes[2];
    film.monitor = Some(monitors[2].device.clone());
    arrange::agree(film);
    let now =
        Now { sound: Some(speakers.id.clone()), monitors, sounds: vec![speakers, tv_sound], ..Default::default() };
    (Conf { scenes, ..Default::default() }, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_of_an_argument() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(value_of(&args(&["--screenshot", "a.png"]), "--screenshot"), Some("a.png".into()));
        assert_eq!(value_of(&args(&["--screenshot"]), "--screenshot"), None);
        assert_eq!(value_of(&args(&[]), "--screenshot"), None);
    }

    /// Abstände und Farben kommen aus rust-bausteine.
    #[test]
    fn looks_like_the_others() {
        rust_bausteine::look::check::sources(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
    }
}
