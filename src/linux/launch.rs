//! Startet das Programm einer Szene, wenn es nicht schon läuft.
use crate::scene::big_picture;
use crate::text::tf;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `program` ist eine Datei, ein Befehl, ein Starter (`.desktop`) oder eine Adresse wie `steam://…`.
pub fn start(program: &str, arguments: &str) -> Result<(), String> {
    let is_address = program.contains("://");
    // um etwas zu schließen, soll Steam nicht erst starten
    if program == big_picture()[1].0 && !is_named_running("steam") {
        return Ok(());
    }
    let Some(path) = (if is_address { Some(program.into()) } else { find(program) }) else {
        return Err(tf!("„{program}“ gibt es nicht mehr.", "“{program}” no longer exists."));
    };
    let is_starter = path.extension().is_some_and(|ending| ending == "desktop");
    let mut command = if is_starter {
        let mut command = Command::new("gio");
        command.arg("launch").arg(&path);
        command
    } else if !is_address && is_executable(&path) {
        if is_running(&path) {
            return Ok(());
        }
        let mut command = Command::new(&path);
        // viele Programme suchen ihre Dateien im eigenen Ordner
        if let Some(folder) = path.parent().filter(|_| program.contains('/')) {
            command.current_dir(folder);
        }
        command
    } else {
        // Dokumente und Adressen öffnet, was der Desktop dafür vorsieht
        let mut command = Command::new("xdg-open");
        command.arg(&path);
        command
    };
    if is_starter || is_executable(&path) {
        command.args(split(arguments));
    }
    // in einer eigenen Gruppe, damit es dieses Programm überlebt
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    let mut child = command.spawn().map_err(|error| {
        tf!("„{program}“ ließ sich nicht starten. ({error})", "“{program}” could not be started. ({error})")
    })?;
    // sonst bleibt es nach seinem Ende als Eintrag stehen
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn is_executable(path: &Path) -> bool {
    path.metadata().is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
}

/// Ein Pfad oder ein Befehl, den auch ein Terminal findet.
fn find(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        return Some(PathBuf::from(program)).filter(|path| path.exists());
    }
    let folders = std::env::var_os("PATH")?;
    std::env::split_paths(&folders).map(|folder| folder.join(program)).find(|path| is_executable(path))
}

/// Trennt an Leerzeichen, außer in Anführungszeichen.
fn split(arguments: &str) -> Vec<String> {
    let (mut all, mut current, mut quote) = (Vec::new(), None::<String>, None);
    for sign in arguments.chars() {
        match (quote, sign) {
            (Some(open), _) if sign == open => quote = None,
            (None, '"' | '\'') => {
                quote = Some(sign);
                current.get_or_insert_default();
            }
            (None, _) if sign.is_whitespace() => all.extend(current.take()),
            _ => current.get_or_insert_default().push(sign),
        }
    }
    all.extend(current);
    all
}

fn is_running(program: &Path) -> bool {
    let Ok(wanted) = program.canonicalize() else { return false };
    let processes = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    // Skripte laufen unter dem Namen ihres Interpreters und zählen deshalb nie als gestartet
    processes.into_iter().any(|process| std::fs::read_link(process.path().join("exe")).is_ok_and(|exe| exe == wanted))
}

fn is_named_running(name: &str) -> bool {
    let processes = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    processes
        .into_iter()
        .any(|process| std::fs::read_to_string(process.path().join("comm")).is_ok_and(|it| it.trim() == name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_itself_running() {
        assert!(is_running(&std::env::current_exe().unwrap()));
        assert!(!is_running(Path::new("/gibt/es/nicht")));
    }

    #[test]
    fn a_missing_program_is_named() {
        assert!(start("/fehlt/nicht da", "").unwrap_err().contains("nicht da"));
    }

    #[test]
    fn commands_are_found_like_in_a_terminal() {
        assert!(find("sh").is_some_and(|path| path.is_absolute()));
        assert_eq!(find("gibt-es-nicht"), None);
    }

    #[test]
    fn arguments_keep_what_is_quoted() {
        assert_eq!(split(r#"-a "zwei Worte" 'x y'z  "" "#), ["-a", "zwei Worte", "x yz", ""]);
        assert!(split("  ").is_empty());
    }
}
