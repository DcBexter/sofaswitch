//! Alles, was nur für Linux gilt. `win` hat dieselben Teile mit denselben Namen.
//!
//! Jeder Desktop kann etwas anderes. Unter X11 geht alles auf demselben Weg, unter Wayland nur das, wofür der Desktop
//! selbst eine Schnittstelle hat. Was fehlt, sagt [`limits`].
pub mod autostart;
pub mod controllers;
pub mod desktop;
pub mod display;
pub mod keys;
pub mod launch;
pub mod single;
pub mod sound;
pub mod tray;

mod edid;
mod gnome;
mod kwin;
mod mutter;
mod portal;
mod x11;

use crate::scene::Limits;
use crate::text::{t, tf};
use gnome::Extension;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, connection};

pub fn start_with() -> &'static str {
    t("Beim Anmelden starten", "Start at login")
}

pub fn no_hotkey() -> &'static str {
    t(
        "Dieses Tastenkürzel geht gerade nicht: Ein anderes Programm benutzt es, oder der Desktop hat es nicht erlaubt.",
        "This hotkey does not work right now: Another program uses it, or the desktop did not allow it.",
    )
}

/// bei der Eingabe von Tasten auf dem Controller
pub fn buttons_note() -> Option<&'static str> {
    None
}

/// für die Auswahl eines Programms
pub const PROGRAMS: &[&str] = &["desktop", "sh", "AppImage"];

pub fn set_up() {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Desktop {
    Gnome,
    Kde,
    Cinnamon,
    Mate,
    Other,
}

pub fn desktop() -> Desktop {
    static DESKTOP: OnceLock<Desktop> = OnceLock::new();
    *DESKTOP.get_or_init(|| named(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()))
}

/// Mehrere Namen stehen mit Doppelpunkt hintereinander, etwa „ubuntu:GNOME“.
fn named(names: &str) -> Desktop {
    names
        .split(':')
        .find_map(|name| match name.to_ascii_lowercase().as_str() {
            "gnome" | "gnome-classic" | "unity" => Some(Desktop::Gnome),
            "kde" => Some(Desktop::Kde),
            "cinnamon" | "x-cinnamon" => Some(Desktop::Cinnamon),
            "mate" => Some(Desktop::Mate),
            _ => None,
        })
        .unwrap_or(Desktop::Other)
}

pub fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
}

/// Die Verbindung zu den anderen Programmen der Sitzung.
fn bus() -> Result<&'static Connection, String> {
    static BUS: OnceLock<Result<Connection, String>> = OnceLock::new();
    let connect = || connection::Builder::session()?.method_timeout(Duration::from_secs(10)).build();
    BUS.get_or_init(|| {
        connect().map_err(|error| tf!("Die Sitzung hat keinen D-Bus. ({error})", "The session has no D-Bus. ({error})"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn has_owner(name: &str) -> bool {
    let owned = || -> zbus::Result<bool> {
        let bus = bus().map_err(zbus::Error::Failure)?;
        Ok(zbus::blocking::fdo::DBusProxy::new(bus)?.name_has_owner(name.try_into()?)?)
    };
    owned().unwrap_or(false)
}

/// Für jemanden, der im Terminal zusieht. Ist es schon zu, geht es ohne weiter, `eprintln!` bräche dann ab.
fn complain(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// Beendet das Programm sofort. `std::process::exit` räumte vorher noch auf, was das Fenster und die Zwischenablage in
/// ihren Threads gerade benutzen, und dann stürzte es manchmal dabei ab.
fn end(code: i32) -> ! {
    unsafe extern "C" {
        fn _exit(code: i32) -> !;
    }
    // SAFETY: Die Funktion hat keine Bedingungen und kehrt nicht zurück.
    unsafe { _exit(code) }
}

/// Startet ein Hilfsprogramm und gibt zurück, was es schreibt.
fn output_of(program: &str, args: &[&str]) -> Result<String, String> {
    output_within(Duration::from_secs(5), program, args)
}

/// Umschalten braucht länger als eine Auskunft: Mancher Fernseher muss dafür erst angehen.
fn switch_with(program: &str, args: &[String]) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    output_within(Duration::from_secs(15), program, &args).map(|_| ())
}

/// Liest im Hintergrund, bis nichts mehr kommt.
fn read_all(mut from: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (done, all) = channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = from.read_to_end(&mut text);
        let _ = done.send(text);
    });
    all
}

/// Das Ende eines Programms mit allem, was es geschrieben hat. None, wenn es bis `until` nicht fertig ist.
fn finished(child: &mut Child, until: Instant) -> Option<(ExitStatus, Vec<u8>, Vec<u8>)> {
    let left = || until.saturating_duration_since(Instant::now());
    let (output, errors) = (read_all(child.stdout.take()?), read_all(child.stderr.take()?));
    let (output, errors) = (output.recv_timeout(left()).ok()?, errors.recv_timeout(left()).ok()?);
    // wer nichts mehr schreibt, ist so gut wie zu Ende
    loop {
        if let Some(status) = child.try_wait().ok()? {
            return Some((status, output, errors));
        }
        if left().is_zero() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Mit fester Sprache, sonst sind die Zahlen je nach Land andere. In einer eigenen Gruppe, sonst beendete Strg + C im
/// Terminal auch das Hilfsprogramm, das gerade zurückschaltet. Wer nach `longest` nicht fertig ist, wird beendet.
fn output_within(longest: Duration, program: &str, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(args).env("LC_ALL", "C.UTF-8").process_group(0);
    let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = child.map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => tf!(
            "Das Programm „{program}“ fehlt, bitte installieren.",
            "The program “{program}” is missing, please install it."
        ),
        _ => tf!("„{program}“ ließ sich nicht starten. ({error})", "“{program}” could not be started. ({error})"),
    })?;
    let Some((status, output, errors)) = finished(&mut child, Instant::now() + longest) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(tf!("„{program}“ antwortet nicht.", "“{program}” does not answer."));
    };
    if !status.success() {
        return Err(tf!("„{program}“ meldet: {}", "“{program}” reports: {}", String::from_utf8_lossy(&errors).trim()));
    }
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// Der Hinweis und die Aufschrift des Knopfs, jeweils auf Deutsch und Englisch
pub const EXTENSION_IS_OFF: [(&str, &str); 2] = [
    (
        "Fenster und Mauszeiger ziehen in GNOME nur mit einer Erweiterung mit. Sie ist schon installiert.",
        "On GNOME, windows and the mouse pointer only move along with an extension. It is already installed.",
    ),
    ("Erweiterung einschalten", "Turn on extension"),
];

fn gnome_limits(limits: &mut Limits) {
    let extension = gnome::extension();
    match extension {
        Extension::Running => return,
        Extension::AfterLogin => {
            limits.notes.push(t(
                "Nach dem nächsten Anmelden ziehen auch Fenster und Mauszeiger mit.",
                "After the next login, windows and the mouse pointer move along too.",
            ));
        }
        Extension::Off => {
            let [hint, button] = EXTENSION_IS_OFF.map(|(german, english)| t(german, english));
            limits.fixes.push((hint, button, gnome::turn_on));
        }
        Extension::Missing => {}
    }
    (limits.windows, limits.pointer) = if extension == Extension::Missing {
        (
            Some(t(
                "GNOME lässt unter Wayland kein Programm fremde Fenster verschieben.",
                "On Wayland, GNOME does not let any program move the windows of others.",
            )),
            Some(t(
                "GNOME lässt unter Wayland kein Programm den Mauszeiger bewegen.",
                "On Wayland, GNOME does not let any program move the mouse pointer.",
            )),
        )
    } else {
        let later = t(
            "Das geht, sobald die Erweiterung für GNOME läuft.",
            "This works once the extension for GNOME is running.",
        );
        (Some(later), Some(later))
    };
}

/// Was auf diesem Desktop nicht geht.
pub fn limits() -> Limits {
    let mut limits = Limits::default();
    if is_wayland() {
        match desktop() {
            Desktop::Kde if kwin::can_move_pointer() => {}
            Desktop::Kde => {
                limits.pointer = Some(t(
                    "Den Mauszeiger darf in KDE Plasma nur das installierte Paket bewegen.",
                    "On KDE Plasma, only the installed package may move the mouse pointer.",
                ));
            }
            Desktop::Gnome => gnome_limits(&mut limits),
            _ => {
                limits.windows = Some(t(
                    "Dieser Desktop lässt unter Wayland kein Programm fremde Fenster verschieben.",
                    "On Wayland, this desktop does not let any program move the windows of others.",
                ));
                limits.pointer = Some(t(
                    "Dieser Desktop lässt unter Wayland kein Programm den Mauszeiger bewegen.",
                    "On Wayland, this desktop does not let any program move the mouse pointer.",
                ));
            }
        }
        if !portal::is_there() {
            limits.notes.push(t(
                "Tastenkürzel vergibt hier nur der Desktop selbst: in seinen Einstellungen den Befehl \
                     sofaswitch --scene \"Name der Szene\" eintragen.",
                "Only the desktop itself assigns hotkeys here: enter the command \
                     sofaswitch --scene \"name of the scene\" in its settings.",
            ));
        }
    }
    if bus().is_err() {
        // Dann endet das Programm mit dem Fenster, und ein zweiter Start fände es nicht.
        return limits;
    }
    if !tray::is_visible() && desktop() == Desktop::Mate {
        const SETTING: [&str; 2] = ["org.mate.panel", "enable-sni-support"];
        if output_of("gsettings", &["get", SETTING[0], SETTING[1]]).is_ok_and(|on| on.trim() == "true") {
            limits.notes.push(t(
                "Das Symbol im Infobereich erscheint nach dem nächsten Anmelden.",
                "The icon in the system tray appears after the next login.",
            ));
        } else {
            limits.fixes.push((
                t(
                    "Das Symbol im Infobereich ist in MATE noch abgeschaltet.",
                    "The icon in the system tray is still turned off in MATE.",
                ),
                t("Symbol einschalten", "Turn on icon"),
                || output_of("gsettings", &["set", SETTING[0], SETTING[1], "true"]).map(|_| ()),
            ));
        }
    } else if !tray::is_visible() {
        limits.notes.push(match desktop() {
            Desktop::Gnome => t(
                "GNOME zeigt Symbole im Infobereich nur mit der Erweiterung „AppIndicator and KStatusNotifierItem \
                     Support“. Ohne sie öffnet sich dieses Fenster wieder, wenn Sie SofaSwitch noch einmal starten.",
                "GNOME shows icons in the system tray only with the extension “AppIndicator and KStatusNotifierItem \
                     Support”. Without it, this window opens again when you start SofaSwitch once more.",
            ),
            _ => t(
                "Dieser Desktop zeigt keine Symbole im Infobereich. Dieses Fenster öffnet sich wieder, wenn Sie \
                     SofaSwitch noch einmal starten.",
                "This desktop shows no icons in the system tray. This window opens again when you start SofaSwitch \
                     once more.",
            ),
        });
    }
    limits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktops_by_name() {
        assert_eq!(named("ubuntu:GNOME"), Desktop::Gnome);
        assert_eq!(named("KDE"), Desktop::Kde);
        assert_eq!(named("X-Cinnamon"), Desktop::Cinnamon);
        assert_eq!(named("MATE"), Desktop::Mate);
        assert_eq!((named("XFCE"), named("")), (Desktop::Other, Desktop::Other));
    }

    #[test]
    fn a_program_that_hangs_is_ended() {
        let (started, longest) = (Instant::now(), Duration::from_millis(300));
        let mark = format!("{}.25", 1000 + std::process::id());
        assert!(output_within(longest, "sleep", &[&mark]).unwrap_err().contains("sleep"));
        // eines, das seine Ausgabe schließt, und eines, dessen Kind sie offen hält
        assert!(output_within(longest, "sh", &["-c", "exec >&- 2>&-; exec sleep 5"]).is_err());
        assert!(output_within(longest, "sh", &["-c", "sleep 5 & echo da"]).is_err());
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
        let all = std::fs::read_dir("/proc").unwrap().flatten();
        let mut lines = all.filter_map(|process| std::fs::read_to_string(process.path().join("cmdline")).ok());
        assert!(!lines.any(|line| line.contains(&mark)), "läuft noch");
    }

    #[test]
    fn what_a_program_writes() {
        // mehr, als in die Leitung zwischen beiden passt
        assert_eq!(output_of("sh", &["-c", "yes | head -c 300000"]).unwrap().len(), 300_000);
        assert!(output_of("sh", &["-c", "echo kaputt >&2; exit 3"]).unwrap_err().ends_with("kaputt"));
    }

    /// Strg + C im Terminal und dessen Ende treffen die ganze Gruppe, auch `kscreen-doctor` mitten auf dem Weg zurück.
    #[test]
    fn a_signal_for_this_program_spares_the_ones_it_started() {
        let ids = output_of("sh", &["-c", "cut -d ' ' -f 1,5 /proc/$$/stat"]).unwrap();
        let (process, group) = ids.trim().split_once(' ').unwrap();
        assert_eq!(process, group);
    }

    #[test]
    fn a_missing_program_is_named() {
        assert!(output_of("gibt-es-nicht", &[]).unwrap_err().contains("gibt-es-nicht"));
    }
}
