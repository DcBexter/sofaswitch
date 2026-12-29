#![windows_subsystem = "windows"]
//! Szenenwechsel: schaltet Hauptmonitor, Ton und Fenster gemeinsam um, aus dem Infobereich oder mit einem Tastenkürzel.
//!
//! - `--hidden` startet ohne Fenster, so ruft es der Eintrag im Autostart auf
//! - `--quit` beendet das laufende Programm, das braucht das Setup
//! - `--replace` wartet, bis die Version davor beendet ist, so startet die Update-Funktion die neue
//! - `--screenshot bild.png` speichert ein Bild des Fensters mit erfundenen Geräten und beendet das Programm
//!
//! Aussehen, Einstellungen und Updates kommen aus https://github.com/DcBexter/rust-bausteine.
#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod display;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod launch;
#[cfg(windows)]
mod messages;
#[cfg(windows)]
mod scene;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod switch;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;

#[cfg(not(windows))]
fn main() {
    eprintln!("Szenenwechsel gibt es nur für Windows.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    program::main();
}

#[cfg(windows)]
use program::{NAME, PROGRAM, REPLACED};

#[cfg(windows)]
mod program {
    use crate::scene::{Conf, Device, Hotkey, Now, Scene};
    use crate::tray::{self, Shared};
    use crate::{autostart, messages, ui};
    use eframe::egui;
    use rust_bausteine::settings;
    use rust_bausteine::update::{Program, TEXTS};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::mpsc::channel;
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    use windows::core::w;

    pub const NAME: &str = "Szenenwechsel";
    const ABOUT: &str = "Switches main display, sound and windows with one click or hotkey";

    /// Die Dateinamen nie ändern: Veröffentlichte Versionen suchen genau danach.
    pub const PROGRAM: Program = Program {
        name: NAME,
        about: ABOUT,
        repo: env!("CARGO_PKG_REPOSITORY"),
        version: env!("CARGO_PKG_VERSION"),
        licence: include_str!("../LICENSE"),
        exe: "Szenenwechsel.exe",
        // nur für Windows
        tar_gz: "",
        deb: "",
        rpm: "",
        licences: "LIZENZEN.txt",
        in_archive: "",
        packaged: "",
        companions: &[],
        start_args: &["--replace"],
        terminal: false,
        special: || None,
        translate: german,
    };

    /// Die neue Version läuft schon, diese endet mit ihrem Fenster.
    pub static REPLACED: AtomicBool = AtomicBool::new(false);

    /// Die deutsche Fassung der Texte aus dem Update-Fenster.
    fn german(english: &'static str) -> &'static str {
        if english == ABOUT {
            return "Schaltet Hauptmonitor, Ton und Fenster mit einem Klick oder Tastenkürzel um";
        }
        TEXTS.iter().find(|text| text.0 == english).map_or(english, |text| text.1)
    }

    /// Läuft das Programm schon? Dann übernimmt das andere. Das Handle bleibt offen, bis das Programm endet.
    fn is_second(wait: bool) -> bool {
        // SAFETY: der Name endet mit 0
        unsafe {
            let Ok(mutex) = CreateMutexW(None, true, w!(r"Local\Szenenwechsel")) else { return false };
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return false;
            }
            // mit Ablauf der Zeit läuft die alte Version noch, dann bleibt es bei ihr
            !wait || WaitForSingleObject(mutex, 60_000) == windows::Win32::Foundation::WAIT_TIMEOUT
        }
    }

    pub fn main() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let has = |name: &str| args.iter().any(|arg| arg == name);
        if has("--quit") {
            return tray::quit_other();
        }
        let shot = shot_path(&args);
        if shot.is_none() && is_second(has("--replace")) {
            return tray::show_other();
        }
        // vor dem ersten Fenster: Sonst gibt Windows bei anderer Skalierung falsche Plätze an
        // SAFETY: ohne Zeiger
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

        let file = settings::folder(NAME, "szenenwechsel").unwrap_or_default().join("settings.json");
        let (open, wanted) = channel();
        if let Some(path) = shot {
            let (conf, now) = example();
            show(Shared::new(file, conf, open), None, Some((path, now)));
            return;
        }
        let (conf, mut note) = match settings::load::<Conf>(&file) {
            Ok(found) => (found.unwrap_or_default(), None),
            Err(problem) => (Conf::default(), Some(messages::load(&problem, &file))),
        };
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
    }

    /// Öffnet das Fenster und kehrt zurück, wenn es zu ist.
    fn show(shared: &'static Shared, note: Option<String>, shot: Option<(PathBuf, Now)>) {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/icon.png")).expect("icon.png");
        let viewport = egui::ViewportBuilder::default()
            // so hoch, dass der Dialog einer Szene ganz zu sehen ist
            .with_inner_size([760.0, 560.0])
            .with_min_inner_size([560.0, 480.0])
            .with_icon(icon.clone());
        let options = || eframe::NativeOptions { viewport: viewport.clone(), ..Default::default() };
        shared.is_open.store(true, Relaxed);
        let run = rust_bausteine::window::run(
            NAME,
            options,
            Box::new(move |cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, shared, &icon, note, shot)))),
        );
        shared.is_open.store(false, Relaxed);
        shared.updating.store(false, Relaxed);
        // falls das Fenster mitten in der Eingabe eines Tastenkürzels zuging
        shared.pause_hotkeys(false);
        if let Err(error) = run {
            // ohne Konsole bliebe der Fehler sonst unsichtbar
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title(format!("Das Fenster von {NAME} öffnet sich nicht"))
                .set_description(error.to_string())
                .show();
        }
    }

    /// Der Pfad hinter `--screenshot`.
    fn shot_path(args: &[String]) -> Option<PathBuf> {
        let at = args.iter().position(|arg| arg == "--screenshot")?;
        args.get(at + 1).map(PathBuf::from)
    }

    /// Für das Bild in der README: nichts vom eigenen Rechner.
    fn example() -> (Conf, Now) {
        let device = |name: &str| Device { id: name.into(), name: name.into() };
        let (desk, tv) = (device("Monitor am Schreibtisch"), device("Fernseher"));
        let (speakers, tv_sound) = (device("Lautsprecher"), device("Fernseher (HDMI)"));
        let hotkey = |key| Some(Hotkey { ctrl: true, alt: true, key, ..Default::default() });
        let scene = |name: &str, monitor: &Device, sound: &Device, key, program: &str| Scene {
            name: name.into(),
            monitor: Some(monitor.clone()),
            sound: Some(sound.clone()),
            hotkey: hotkey(key),
            program: program.into(),
            ..Default::default()
        };
        let scenes = vec![
            scene("Schreibtisch", &desk, &speakers, 0x53, ""),
            scene("Wohnzimmer", &tv, &tv_sound, 0x57, ""),
            scene("Filmabend", &tv, &tv_sound, 0x46, r"C:\Program Files\VLC\VLC.exe"),
        ];
        let now = Now {
            monitor: Some(desk.id.clone()),
            sound: Some(speakers.id.clone()),
            monitors: vec![desk, tv],
            sounds: vec![speakers, tv_sound],
        };
        (Conf { scenes, ..Default::default() }, now)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn screenshot_path() {
            let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            assert_eq!(shot_path(&args(&["--screenshot", "a.png"])), Some("a.png".into()));
            assert_eq!(shot_path(&args(&["--screenshot"])), None);
            assert_eq!(shot_path(&args(&[])), None);
        }

        /// Abstände und Farben kommen aus rust-bausteine.
        #[test]
        fn looks_like_the_others() {
            rust_bausteine::look::check::sources(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        }
    }
}
