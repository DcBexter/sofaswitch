//! Meldungen, wenn die Einstellungen nicht zu laden oder zu speichern sind.
use rust_bausteine::settings::Problem;
use std::path::Path;

const UNREAD_HELP: &str = "Meist hilft es, andere Programme zu schließen oder die Rechte der Datei zu prüfen \
    und das Programm dann neu zu starten.";

pub fn load(problem: &Problem, file: &Path) -> String {
    match problem {
        Problem::Damaged { kept } => format!(
            "Die Einstellungen waren beschädigt. Sie liegen jetzt in {}, das Programm beginnt mit neuen.",
            kept.display()
        ),
        Problem::Unreadable(error) => format!(
            "Die Einstellungen ließen sich nicht lesen. Die Datei bleibt unverändert, und Änderungen werden erst wieder \
            gespeichert, wenn sie sich beim Start lesen lässt.\n{UNREAD_HELP}\n{}\n{error}",
            file.display()
        ),
    }
}

pub fn save(error: &std::io::Error, file: &Path) -> String {
    // so lehnt settings::save ab, wenn die Datei beim Start nicht zu lesen war, der Text dazu ist englisch
    if error.kind() == std::io::ErrorKind::Other {
        return format!(
            "Die Änderung wurde nicht gespeichert, weil sich die Einstellungen beim Start nicht lesen ließen.\n\
            {UNREAD_HELP}\n{}",
            file.display()
        );
    }
    format!(
        "Die Einstellungen ließen sich nicht speichern. Ist auf dem Laufwerk noch Platz, und sind Ordner und Datei \
        beschreibbar?\n{}\n{error}",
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
        assert!(text.contains(UNREAD_HELP) && !text.contains(&refused.to_string()), "{text}");
    }

    #[test]
    fn a_failed_save_names_the_file_and_the_reason() {
        let full = std::io::Error::new(std::io::ErrorKind::StorageFull, "voll");
        let text = save(&full, Path::new("settings.json"));
        assert!(text.contains("settings.json") && text.ends_with("voll"), "{text}");
    }
}
