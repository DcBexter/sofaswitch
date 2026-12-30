//! Alles, was nur für Linux gilt. `win` hat dieselben Teile mit denselben Namen.
//!
//! Jeder Desktop kann etwas anderes. Unter X11 geht alles auf demselben Weg, unter Wayland nur das, wofür der Desktop
//! selbst eine Schnittstelle hat. Was fehlt, sagt [`limits`].
pub mod autostart;
pub mod desktop;
pub mod display;
pub mod keys;
pub mod launch;
pub mod single;
pub mod sound;
pub mod tray;

mod edid;
mod kwin;
mod mutter;
mod portal;
mod x11;

use crate::scene::Limits;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;
use zbus::blocking::{Connection, connection};

pub const START_WITH: &str = "Beim Anmelden starten";
pub const NO_HOTKEY: &str =
    "Dieses Tastenkürzel geht gerade nicht: Ein anderes Programm benutzt es, oder der Desktop hat es nicht erlaubt.";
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
    BUS.get_or_init(|| connect().map_err(|error| format!("Die Sitzung hat keinen D-Bus. ({error})")))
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

/// Startet ein Hilfsprogramm und gibt zurück, was es schreibt. Mit fester Sprache, sonst sind seine Zahlen je nach
/// Land andere.
fn output_of(program: &str, args: &[&str]) -> Result<String, String> {
    let done = Command::new(program).args(args).env("LC_ALL", "C.UTF-8").output();
    let done = done.map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => format!("Das Programm „{program}“ fehlt, bitte installieren."),
        _ => format!("„{program}“ ließ sich nicht starten. ({error})"),
    })?;
    if !done.status.success() {
        return Err(format!("„{program}“ meldet: {}", String::from_utf8_lossy(&done.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

/// Was auf diesem Desktop nicht geht.
pub fn limits() -> Limits {
    let mut limits = Limits::default();
    if is_wayland() {
        match desktop() {
            Desktop::Kde if kwin::can_move_pointer() => {}
            Desktop::Kde => {
                limits.pointer = Some("Den Mauszeiger darf in KDE Plasma nur das installierte Paket bewegen.");
            }
            Desktop::Gnome => {
                limits.windows = Some("GNOME lässt unter Wayland kein Programm fremde Fenster verschieben.");
                limits.pointer = Some("GNOME lässt unter Wayland kein Programm den Mauszeiger bewegen.");
            }
            _ => {
                limits.windows = Some("Dieser Desktop lässt unter Wayland kein Programm fremde Fenster verschieben.");
                limits.pointer = Some("Dieser Desktop lässt unter Wayland kein Programm den Mauszeiger bewegen.");
            }
        }
        if !portal::is_there() {
            limits.notes.push(
                "Tastenkürzel vergibt hier nur der Desktop selbst: in seinen Einstellungen den Befehl \
                 szenenwechsel --scene \"Name der Szene\" eintragen.",
            );
        }
    }
    if !tray::is_visible() {
        limits.notes.push(match desktop() {
            Desktop::Gnome => {
                "GNOME zeigt Symbole im Infobereich nur mit der Erweiterung „AppIndicator and KStatusNotifierItem \
                 Support“. Ohne sie öffnet sich dieses Fenster wieder, wenn Sie Szenenwechsel noch einmal starten."
            }
            Desktop::Mate => {
                "MATE zeigt das Symbol im Infobereich erst nach diesem Befehl und einer neuen Anmeldung: \
                 gsettings set org.mate.panel enable-sni-support true"
            }
            _ => {
                "Dieser Desktop zeigt keine Symbole im Infobereich. Dieses Fenster öffnet sich wieder, wenn Sie \
                 Szenenwechsel noch einmal starten."
            }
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
    fn a_missing_program_is_named() {
        assert!(output_of("gibt-es-nicht", &[]).unwrap_err().contains("gibt-es-nicht"));
    }
}
