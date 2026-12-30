//! Bis Version 0.2.0 hieß das Programm Szenenwechsel. Wer es schon hatte, soll vom neuen Namen nichts merken müssen.
use rust_bausteine::settings;
use std::fs::File;
use std::path::{Path, PathBuf};

const EXE: &str = "Szenenwechsel.exe";

/// Version 0.2.0 startet nach dem Update wieder die Datei, die sie selbst war. Das Setup legt dort deshalb das neue
/// Programm noch einmal ab, und das gibt an die richtige Datei daneben weiter.
pub fn successor() -> Option<PathBuf> {
    beside(&std::env::current_exe().ok()?)
}

fn beside(exe: &Path) -> Option<PathBuf> {
    let is_former = exe.file_name()?.eq_ignore_ascii_case(EXE);
    Some(exe.with_file_name(crate::PROGRAM.exe)).filter(|new| is_former && new.exists())
}

/// Übernimmt die Einstellungen. Die alten bleiben liegen, falls die alte Version noch einmal gebraucht wird.
pub fn copy_settings(to: &Path) {
    if let Some(from) = settings::folder("Szenenwechsel", "szenenwechsel") {
        copy(&from.join("settings.json"), to);
    }
}

fn copy(from: &Path, to: &Path) {
    if from.exists()
        && !to.exists()
        && let Some(folder) = to.parent()
    {
        // erst ganz daneben: Bricht es ab, gälte eine halbe Datei sonst für immer
        let part = to.with_extension("part");
        let copy = || -> std::io::Result<()> {
            std::fs::create_dir_all(folder)?;
            let mut file = File::create(&part)?;
            std::io::copy(&mut File::open(from)?, &mut file)?;
            file.sync_all()?;
            std::fs::rename(&part, to)
        };
        if copy().is_err() {
            let _ = std::fs::remove_file(&part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_there_moves_along() {
        let folder = std::env::temp_dir().join(format!("sofaswitch-former-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let old = folder.join(EXE);
        assert_eq!(beside(&old), None, "ohne das neue Programm läuft es selbst");
        let new = folder.join(crate::PROGRAM.exe);
        std::fs::write(&new, "").unwrap();
        assert_eq!(beside(&old), Some(new.clone()));
        assert_eq!(beside(&new), None);

        let (from, to) = (folder.join("alt.json"), folder.join("neu/settings.json"));
        copy(&from, &to);
        assert!(!to.exists());
        std::fs::write(&from, "alt").unwrap();
        copy(&from, &to);
        std::fs::write(&from, "älter").unwrap();
        copy(&from, &to);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "alt", "nur beim ersten Mal");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Eine Datei, deren Lesen mittendrin scheitert: Die halbe Kopie gälte sonst für immer als die Einstellungen.
    #[cfg(target_os = "linux")]
    #[test]
    fn half_a_copy_does_not_count() {
        let folder = std::env::temp_dir().join(format!("sofaswitch-half-{}", std::process::id()));
        let to = folder.join("settings.json");
        copy(Path::new("/proc/self/mem"), &to);
        assert!(!to.exists());
        // beim nächsten Start klappt es
        std::fs::write(folder.join("alt.json"), "alt").unwrap();
        copy(&folder.join("alt.json"), &to);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "alt");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "nichts bleibt liegen");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
