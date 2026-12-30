#![windows_subsystem = "windows"]
//! SofaSwitch: schaltet Monitore, Ton und Fenster gemeinsam um, aus dem Infobereich, mit einem Tastenkürzel oder einem
//! Controller.
//!
//! Was sich beim Start mitgeben lässt, steht in [`Args`] und für alle in [`help`].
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
use shared::{End, Shared};
use std::ffi::OsString;
use std::io::Write;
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

/// Was beim Start mitgegeben wurde.
#[derive(Debug, Default, PartialEq)]
struct Args {
    help: bool,
    version: bool,
    /// ohne Fenster, so ruft es der Eintrag im Autostart auf
    hidden: bool,
    /// beendet das laufende Programm, das braucht das Setup
    quit: bool,
    /// wartet, bis die Version davor beendet ist, so startet die Update-Funktion die neue
    replace: bool,
    /// wechselt zu dieser Szene, für Tastenkürzel in den Einstellungen des Desktops
    scene: Option<String>,
    /// Speichert hier ein Bild des Fensters mit erfundenen Geräten.
    screenshot: Option<PathBuf>,
    /// das Bild mit dem Dialog einer Szene
    dialog: bool,
    /// das Bild mit den Einstellungen
    settings: bool,
    language: Option<String>,
}

impl Args {
    /// Sonst kommt zurück, was daran nicht stimmt.
    fn parse(given: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut args = Args::default();
        let mut given = given.into_iter();
        while let Some(arg) = given.next() {
            let name = arg.to_string_lossy();
            let mut value = || {
                let value =
                    given.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"));
                value.ok_or_else(|| tf!("Hinter „{name}“ fehlt etwas.", "Something is missing after “{name}”."))
            };
            match &*name {
                "-h" | "--help" => args.help = true,
                "-V" | "--version" => args.version = true,
                autostart::HIDDEN => args.hidden = true,
                "--quit" => args.quit = true,
                "--replace" => args.replace = true,
                "--dialog" => args.dialog = true,
                "--settings" => args.settings = true,
                "--scene" if cfg!(windows) => {
                    return Err(t("„--scene“ gibt es nur unter Linux.", "“--scene” is only available on Linux.").into());
                }
                "--scene" => args.scene = Some(value()?.to_string_lossy().into_owned()),
                "--screenshot" => args.screenshot = Some(value()?.into()),
                "--language" => args.language = Some(language(&value()?.to_string_lossy())?),
                _ => return Err(tf!("„{name}“ kennt {NAME} nicht.", "{NAME} does not know “{name}”.")),
            }
        }
        Ok(args)
    }

    /// Mit diesen Angaben gibt das Programm nur etwas aus.
    fn answer(&self) -> Option<String> {
        if self.help {
            return Some(help());
        }
        self.version.then(|| format!("{NAME} {}", PROGRAM.version))
    }
}

fn language(wanted: &str) -> Result<String, String> {
    if ["de", "en"].contains(&wanted) {
        return Ok(wanted.into());
    }
    Err(tf!("Die Sprache „{wanted}“ gibt es nicht, nur de und en.", "There is no language “{wanted}”, only de and en."))
}

fn help() -> String {
    let scene = t(
        "  --scene NAME        zu dieser Szene wechseln, etwa für ein Tastenkürzel des Desktops\n",
        "  --scene NAME        switch to this scene, such as for a hotkey of your desktop\n",
    );
    let scene = if cfg!(windows) { "" } else { scene };
    tf!(
        "{NAME} schaltet Monitore, Ton und Fenster gemeinsam um.\n\n\
         Ohne Angaben öffnet sich das Fenster.\n\n\
         {scene}  \
           --hidden            ohne Fenster starten, nur im Infobereich\n  \
           --quit              das laufende Programm beenden\n  \
           --language de|en    Sprache dieser Ausgabe und der Bilder\n  \
           -h, --help          diese Hilfe\n  \
           -V, --version       die Version\n\n\
         Für die Entwicklung:\n  \
           --screenshot DATEI  Bild des Fensters mit erfundenen Geräten speichern,\n                      \
                               mit --dialog das einer Szene, mit --settings das der Einstellungen\n  \
           --replace           warten, bis die laufende Version beendet ist (für Updates)",
        "{NAME} switches displays, sound and windows together.\n\n\
         Without any options, the window opens.\n\n\
         {scene}  \
           --hidden            start without a window, only in the system tray\n  \
           --quit              quit the running program\n  \
           --language de|en    language of this output and of the pictures\n  \
           -h, --help          this help\n  \
           -V, --version       the version\n\n\
         For development:\n  \
           --screenshot FILE   save a picture of the window with made-up devices,\n                      \
                               with --dialog that of a scene, with --settings that of the settings\n  \
           --replace           wait until the running version has quit (for updates)",
    )
}

/// Schreibt dorthin, wo jemand den Aufruf eingegeben hat.
fn print(text: &str, is_error: bool) {
    #[cfg(windows)]
    if !console::is_there(is_error) {
        // etwa aus einer Verknüpfung
        let level = if is_error { rfd::MessageLevel::Error } else { rfd::MessageLevel::Info };
        rfd::MessageDialog::new().set_level(level).set_title(NAME).set_description(text).show();
        return;
    }
    // liest niemand mit, ist das kein Fehler
    let _ = if is_error { writeln!(std::io::stderr(), "{text}") } else { writeln!(std::io::stdout(), "{text}") };
}

/// Windows gibt einem Programm mit Fenster keine Konsole mit.
#[cfg(windows)]
mod console {
    use std::ffi::c_void;
    use std::io::Write;
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
        fn GetFileType(file: *mut c_void) -> u32;
    }
    const PARENT: u32 = u32::MAX;
    const UNKNOWN: u32 = 0;

    /// Kommt eine Ausgabe irgendwo an? Leiht sich dafür die Konsole, aus der der Aufruf kam.
    pub fn is_there(is_error: bool) -> bool {
        let handle = if is_error { std::io::stderr().as_raw_handle() } else { std::io::stdout().as_raw_handle() };
        // SAFETY: beide nehmen jeden Wert, auch einen ungültigen
        if unsafe { GetFileType(handle) } != UNKNOWN {
            return true;
        }
        // SAFETY: wie oben
        let is_lent = unsafe { AttachConsole(PARENT) } != 0;
        if is_lent {
            // dort steht schon die nächste Eingabezeile, denn die Konsole wartet nicht auf Programme mit Fenster
            let _ = writeln!(std::io::stdout());
        }
        is_lent
    }
}

fn main() -> ExitCode {
    text::set_language("");
    match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => run(args),
        Err(problem) => {
            let hint = t("„--help“ zeigt, was es gibt.", "“--help” shows what there is.");
            print(&format!("{problem} {hint}"), true);
            ExitCode::from(2)
        }
    }
}

fn run(args: Args) -> ExitCode {
    if let Some(language) = &args.language {
        text::set_language(language);
    }
    if let Some(text) = args.answer() {
        print(&text, false);
        return ExitCode::SUCCESS;
    }
    if args.quit {
        single::quit_other();
        return ExitCode::SUCCESS;
    }
    if let Some(new) = former::successor() {
        let started = std::process::Command::new(new).args(std::env::args_os().skip(1)).spawn();
        return if started.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let file = settings::folder(NAME, "sofaswitch").unwrap_or_default().join("settings.json");
    if let Some(name) = &args.scene {
        text::set_language(&language_for(&args, &file));
        if let Some(code) = single::switch_other(name, &file) {
            return code;
        }
    }
    if let Some(path) = args.screenshot {
        system::set_up();
        let (conf, now) = example();
        let picture = ui::Picture { path, now, dialog: args.dialog, settings: args.settings };
        show(Shared::new(file, conf, channel().0), None, Some(picture));
        return ExitCode::SUCCESS;
    }
    if single::is_second(args.replace) {
        single::show_other();
        return ExitCode::SUCCESS;
    }
    stay(file, args.hidden);
    ExitCode::SUCCESS
}

/// Die Sprache einer Ausgabe, für die das Programm nicht richtig startet. Leer heißt wie im System.
fn language_for(args: &Args, file: &std::path::Path) -> String {
    let chosen = || settings::load::<Conf>(file).ok().flatten().unwrap_or_default().language;
    args.language.clone().unwrap_or_else(chosen)
}

/// Bleibt im Infobereich, bis jemand das Programm beendet, und öffnet das Fenster, wenn es jemand möchte.
fn stay(file: PathBuf, is_hidden: bool) {
    system::set_up();
    former::copy_settings(&file);
    autostart::rename_former();
    let (conf, mut note) = match settings::load::<Conf>(&file) {
        Ok(found) => (found.unwrap_or_default(), None),
        Err(problem) => (Conf::default(), Some(messages::load(&problem, &file))),
    };
    text::set_language(&conf.language);
    let (open, wanted) = channel();
    let shared = Shared::new(file, conf, open);
    let _end = End(shared);
    shared.start();
    // sonst liefe es unsichtbar, und niemand käme mehr heran
    if !is_hidden || note.is_some() || !shared.is_reachable() {
        shared.open_window();
    }
    while wanted.recv().is_ok() {
        // wer mehrmals klickt, meint ein Fenster
        wanted.try_iter().for_each(drop);
        show(shared, note.take(), None);
        if REPLACED.load(Relaxed) || !shared.is_reachable() {
            break;
        }
        shared.tell_it_stays();
    }
}

/// Öffnet das Fenster und kehrt zurück, wenn es zu ist.
fn show(shared: &'static Shared, note: Option<String>, picture: Option<ui::Picture>) {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/icon.png")).expect("icon.png");
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size(ui::place::USUAL)
        .with_min_inner_size(ui::place::SMALLEST)
        .with_icon(icon.clone())
        // so findet Linux den Starter und damit Symbol und Namen
        .with_app_id("sofaswitch");
    let options = || eframe::NativeOptions { viewport: viewport.clone(), ..Default::default() };
    shared.is_open.store(true, Relaxed);
    let run = rust_bausteine::window::run(
        NAME,
        options,
        Box::new(move |cc| {
            ui::place::fit(cc);
            Ok(Box::new(ui::App::new(&cc.egui_ctx, shared, &icon, note, picture)))
        }),
    );
    // eines, das sich nicht öffnen lässt, soll es nicht immer wieder versuchen
    if run.is_ok() {
        shared.window_closed()
    } else {
        shared.is_open.store(false, Relaxed)
    }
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

    fn parse(given: &[&str]) -> Result<Args, String> {
        Args::parse(given.iter().map(OsString::from))
    }

    /// So rufen es Setup, Autostart, Updates und die Bilder für die README auf.
    #[test]
    fn known_calls_stay_as_they_are() {
        assert_eq!(parse(&[]), Ok(Args::default()));
        assert_eq!(parse(&["--quit"]), Ok(Args { quit: true, ..Default::default() }));
        assert_eq!(parse(&["--hidden"]), Ok(Args { hidden: true, ..Default::default() }));
        assert_eq!(parse(&["--replace"]), Ok(Args { replace: true, ..Default::default() }));
        let picture = parse(&["--screenshot", "a.png", "--dialog", "--language", "en"]).unwrap();
        assert_eq!(picture.screenshot, Some("a.png".into()));
        assert!(picture.dialog && !picture.settings && picture.language == Some("en".into()));
    }

    #[test]
    fn a_mistake_starts_nothing() {
        for wrong in
            [&["--unsinn"][..], &["Wohnzimmer"], &["--screenshot"], &["--screenshot", "--dialog"], &["--scene"]]
        {
            let problem = parse(wrong).unwrap_err();
            assert!(problem.contains(&format!("„{}“", wrong[0])), "{problem}");
        }
        assert!(parse(&["--language", "fr"]).unwrap_err().contains("„fr“"));
        assert_eq!(parse(&["--scene", "Sofa"]).is_ok(), cfg!(not(windows)));
    }

    /// „--scene“ antwortet in der Sprache, die im Programm eingestellt ist.
    #[test]
    fn an_answer_comes_in_the_chosen_language() {
        let file = std::env::temp_dir().join(format!("sofaswitch-language-{}.json", std::process::id()));
        assert_eq!(language_for(&Args::default(), &file), "");
        settings::save(&file, &Conf { language: "en".into(), ..Default::default() }).unwrap();
        assert_eq!(language_for(&Args::default(), &file), "en");
        assert_eq!(language_for(&Args { language: Some("de".into()), ..Default::default() }, &file), "de");
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_help_names_every_option() {
        for name in
            ["--hidden", "--quit", "--replace", "--screenshot", "--dialog", "--settings", "--language", "--help"]
        {
            assert!(help().contains(name), "{name}");
        }
        assert!(help().lines().all(|line| line.chars().count() <= 100));
        assert_eq!(help().contains("--scene"), cfg!(not(windows)));
    }

    /// Abstände und Farben kommen aus rust-bausteine.
    #[test]
    fn looks_like_the_others() {
        rust_bausteine::look::check::sources(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
    }
}
