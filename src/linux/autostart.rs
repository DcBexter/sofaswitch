//! Beim Anmelden starten: eine Datei im Ordner, den alle Desktops dafür lesen.
use crate::text::{t, tf};
use rust_bausteine::settings;
use std::path::PathBuf;

/// Damit startet das Programm ohne Fenster.
pub const HIDDEN: &str = "--hidden";

fn file() -> Option<PathBuf> {
    // settings::folder kennt schon den Ordner für Einstellungen, auch wenn er woanders liegt
    Some(settings::folder("", "autostart")?.join("sofaswitch.desktop"))
}

/// In Anführungszeichen, wie es die Regeln für Starter verlangen.
fn quoted(path: &str) -> String {
    let mut text = String::from('"');
    for sign in path.chars() {
        match sign {
            '"' | '`' | '$' | '\\' => text.extend(['\\', '\\', sign]),
            '%' => text.push_str("%%"),
            _ => text.push(sign),
        }
    }
    text + "\""
}

/// Mit `TryExec` überspringen die Desktops den Eintrag, wenn das Programm entfernt ist.
fn entry(program: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=SofaSwitch\nTryExec={}\nExec={} {HIDDEN}\nIcon=sofaswitch\n\
         Terminal=false\n",
        program.replace('\\', "\\\\"),
        quoted(program)
    )
}

fn wanted() -> Option<String> {
    Some(entry(&std::env::current_exe().ok()?.to_string_lossy()))
}

/// Die Einstellungen der Desktops schalten einen Eintrag ab, indem sie eine Zeile ergänzen. Dann ist er nicht mehr der
/// eigene.
pub fn is_on() -> bool {
    let text = file().and_then(|file| std::fs::read_to_string(file).ok());
    text.is_some() && text == wanted()
}

pub fn set(on: bool) -> Result<(), String> {
    let failed = |error: std::io::Error| {
        tf!(
            "Der Start beim Anmelden ließ sich nicht ändern. ({error})",
            "Starting at login could not be changed. ({error})"
        )
    };
    let file = file().ok_or(t(
        "Das Programm findet den Ordner für Einstellungen nicht.",
        "The program cannot find the folder for settings.",
    ))?;
    if !on {
        return match std::fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
            _ => Ok(()),
        };
    }
    let text =
        wanted().ok_or(t("Das Programm findet seine eigene Datei nicht.", "The program cannot find its own file."))?;
    file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&file, text)).map_err(failed)
}

/// Der Eintrag aus der Zeit, als das Programm Szenenwechsel hieß. Steht darin mehr, hat ihn der Desktop abgeschaltet.
pub fn rename_former() {
    let Some(former) = file().map(|file| file.with_file_name("szenenwechsel.desktop")) else { return };
    if let Ok(text) = std::fs::read_to_string(&former) {
        let is_off = text.contains("Hidden=true") || text.contains("Autostart-enabled=false");
        if is_off || set(true).is_ok() {
            let _ = std::fs::remove_file(former);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_quoted() {
        assert_eq!(quoted("/opt/Mein Ordner/a"), "\"/opt/Mein Ordner/a\"");
        assert_eq!(quoted("/a$b%"), "\"/a\\\\$b%%\"");
        assert!(entry("/usr/bin/sofaswitch").contains("Exec=\"/usr/bin/sofaswitch\" --hidden\n"));
    }
}
