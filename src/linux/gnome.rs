//! Fenster und Mauszeiger in GNOME unter Wayland. Das darf nur eine Erweiterung, sie liegt in `packaging/gnome` und
//! kommt mit dem Paket. Einschalten muss sie, wer sie haben will.
use super::{bus, complain, has_owner, output_of};
use crate::scene::Area;
use crate::text::t;
use std::path::Path;
use std::sync::OnceLock;
use zbus::blocking::Proxy;

const ID: &str = "sofaswitch@dcbexter.github.io";
const FOLDER: &str = "/usr/share/gnome-shell/extensions";
const NAME: &str = "io.github.dcbexter.SofaSwitch.Gnome";
const PATH: &str = "/io/github/dcbexter/SofaSwitch/Gnome";
/// die älteste Fassung aus `packaging/gnome/metadata.json`
const OLDEST: u32 = 45;

#[derive(Clone, Copy, PartialEq)]
pub enum Extension {
    Running,
    /// GNOME sieht neue Erweiterungen erst beim Anmelden.
    AfterLogin,
    Off,
    /// nicht installiert oder GNOME ist zu alt dafür
    Missing,
}

fn shell() -> Result<Proxy<'static>, String> {
    Proxy::new(bus()?, "org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell.Extensions")
        .map_err(|error| error.to_string())
}

/// „50.1“ und „45.rc“ ergeben die Zahl vor dem Punkt.
fn major(version: &str) -> Option<u32> {
    version.split('.').next()?.parse().ok()
}

fn fits() -> bool {
    static FITS: OnceLock<bool> = OnceLock::new();
    *FITS.get_or_init(|| {
        let version = shell().ok().and_then(|shell| shell.get_property::<String>("ShellVersion").ok());
        version.as_deref().and_then(major).is_some_and(|version| version >= OLDEST)
    })
}

fn enabled() -> Result<String, String> {
    output_of("gsettings", &["get", "org.gnome.shell", "enabled-extensions"])
}

pub fn extension() -> Extension {
    if has_owner(NAME) {
        Extension::Running
    } else if !Path::new(FOLDER).join(ID).exists() || !fits() {
        Extension::Missing
    } else if enabled().is_ok_and(|all| all.contains(ID)) {
        Extension::AfterLogin
    } else {
        Extension::Off
    }
}

/// Ergänzt eine Liste, wie gsettings sie schreibt. Eine leere hat ihren Typ davor stehen.
fn with(all: &str, id: &str) -> String {
    match all.trim().trim_start_matches("@as").trim().trim_start_matches('[').trim_end_matches(']') {
        "" => format!("['{id}']"),
        others => format!("[{others}, '{id}']"),
    }
}

pub fn turn_on() -> Result<(), String> {
    if shell()?.call::<_, _, bool>("EnableExtension", &(ID,)).unwrap_or(false) {
        return Ok(());
    }
    // GNOME kennt sie noch nicht, dann schaltet es sie beim nächsten Anmelden ein
    let all = with(&enabled()?, ID);
    output_of("gsettings", &["set", "org.gnome.shell", "enabled-extensions", &all]).map(|_| ())
}

fn call(method: &str, body: &(impl serde::Serialize + zbus::zvariant::DynamicType)) -> Result<(), String> {
    let proxy = Proxy::new(bus()?, NAME, PATH, NAME).map_err(|error| error.to_string())?;
    proxy.call(method, body).map_err(|error| error.to_string())
}

pub fn move_windows(from: Area, to: Area) -> Result<(), String> {
    call("MoveWindows", &((from.left, from.top), (to.left, to.top)))
}

pub fn move_pointer(to: (i32, i32)) {
    if let Err(error) = call("MovePointer", &to) {
        complain(&format!("{}: {error}", t("Mauszeiger", "Mouse pointer")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_joins_the_others() {
        assert_eq!(with("@as []\n", "a@b"), "['a@b']");
        assert_eq!(with("['x@y', 'z@z']\n", "a@b"), "['x@y', 'z@z', 'a@b']");
    }

    #[test]
    fn versions_and_name_match_the_extension() {
        let about: serde_json::Value =
            serde_json::from_str(include_str!("../../packaging/gnome/metadata.json")).unwrap();
        assert_eq!(about["uuid"], ID);
        assert_eq!(about["shell-version"][0].as_str().and_then(major), Some(OLDEST));
        assert_eq!((major("50.1"), major("45.rc"), major("")), (Some(50), Some(45), None));
        let code = include_str!("../../packaging/gnome/extension.js");
        assert!(code.contains(&format!("'{NAME}'")) && code.contains(&format!("'{PATH}'")));
    }
}
