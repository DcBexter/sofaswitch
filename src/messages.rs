//! Meldungen, wenn die Einstellungen nicht zu laden oder zu speichern sind.
use crate::text::{t, tf};
use rust_bausteine::settings::Problem;
use std::path::Path;

fn unread_help() -> &'static str {
    t(
        "Meist hilft es, andere Programme zu schließen oder die Rechte der Datei zu prüfen und das Programm dann neu zu \
        starten.",
        "It usually helps to close other programs or to check the permissions of the file, and then to restart the program.",
    )
}

pub fn load(problem: &Problem, file: &Path) -> String {
    match problem {
        Problem::Damaged { kept } => tf!(
            "Die Einstellungen waren beschädigt. Sie liegen jetzt in {}, das Programm beginnt mit neuen.",
            "The settings were damaged. They are now in {}, and the program starts with new ones.",
            kept.display()
        ),
        Problem::Unreadable(error) => tf!(
            "Die Einstellungen ließen sich nicht lesen. Die Datei bleibt unverändert, und Änderungen werden erst wieder \
            gespeichert, wenn sie sich beim Start lesen lässt.\n{}\n{}\n{error}",
            "The settings could not be read. The file stays as it is, and changes are saved again only once it can be \
            read at start.\n{}\n{}\n{error}",
            unread_help(),
            file.display()
        ),
    }
}

pub fn save(error: &std::io::Error, file: &Path) -> String {
    // so lehnt settings::save ab, wenn die Datei beim Start nicht zu lesen war, der Text dazu ist englisch
    if error.kind() == std::io::ErrorKind::Other {
        return tf!(
            "Die Änderung wurde nicht gespeichert, weil sich die Einstellungen beim Start nicht lesen ließen.\n{}\n{}",
            "The change was not saved because the settings could not be read at start.\n{}\n{}",
            unread_help(),
            file.display()
        );
    }
    tf!(
        "Die Einstellungen ließen sich nicht speichern. Ist auf dem Laufwerk noch Platz, und sind Ordner und Datei \
        beschreibbar?\n{}\n{error}",
        "The settings could not be saved. Is there space left on the drive, and can the folder and the file be \
        written to?\n{}\n{error}",
        file.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Conf;
    use rust_bausteine::settings;

    #[test]
    fn a_damaged_file_is_named() {
        let text = load(&Problem::Damaged { kept: "settings.damaged.json".into() }, Path::new(""));
        assert!(text.starts_with("Die Einstellungen waren beschädigt"), "{text}");
        assert!(text.contains("settings.damaged.json"), "{text}");
    }

    /// Ein Ordner lässt sich auf keinem System als Datei lesen.
    #[test]
    fn a_refused_save_is_explained() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(matches!(settings::load::<Conf>(folder), Err(Problem::Unreadable(_))));
        let refused = settings::save(folder, &Conf::default()).unwrap_err();
        let text = save(&refused, folder);
        assert!(text.contains(unread_help()) && !text.contains(&refused.to_string()), "{text}");
    }

    #[test]
    fn a_failed_save_names_the_file_and_the_reason() {
        let full = std::io::Error::new(std::io::ErrorKind::StorageFull, "voll");
        let text = save(&full, Path::new("settings.json"));
        assert!(text.contains("settings.json") && text.ends_with("voll"), "{text}");
    }
}
