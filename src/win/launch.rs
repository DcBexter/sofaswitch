//! Startet das Programm einer Szene, wenn es nicht schon läuft.
use crate::scene::big_picture;
use crate::text::tf;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_CANCELLED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// `program` ist eine Datei oder eine Adresse wie `steam://…`, Windows weiß jeweils, womit sie aufgeht.
pub fn start(program: &str, arguments: &str) -> Result<(), String> {
    let is_address = program.contains("://");
    let path = Path::new(program);
    if !is_address && !path.exists() {
        return Err(tf!("„{program}“ gibt es nicht mehr.", "“{program}” no longer exists."));
    }
    // um etwas zu schließen, soll Steam nicht erst starten
    let nothing_to_close = program == big_picture()[1].0 && !is_named_running("steam.exe");
    if is_running(path) || nothing_to_close {
        return Ok(());
    }
    let (program, arguments) = (program.to_owned(), arguments.to_owned());
    // Fragt Windows nach Administratorrechten, kehrt der Aufruf erst mit der Antwort zurück. So lange soll kein anderer
    // Wechsel warten.
    super::within(Duration::from_secs(10), move || open(&program, &arguments)).unwrap_or(Ok(()))
}

fn open(program: &str, arguments: &str) -> Result<(), String> {
    // viele Programme suchen ihre Dateien im eigenen Ordner
    let folder = Path::new(program).parent().filter(|_| !program.contains("://"));
    let folder = folder.map(|folder| HSTRING::from(folder.as_os_str()));
    let (file, arguments) = (HSTRING::from(program), HSTRING::from(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Der Thread wartet nicht auf Nachrichten, also erst zurückkehren, wenn alles getan ist. Fehler meldet dieses
        // Programm selbst, ein Fenster von Windows stünde vielleicht auf dem falschen Monitor.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        lpDirectory: folder.as_ref().map_or(PCWSTR::null(), |folder| PCWSTR(folder.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: alle Texte enden mit 0 und leben länger als der Aufruf
    match unsafe { ShellExecuteExW(&mut info) } {
        // Nein auf die Frage nach Administratorrechten ist kein Fehler
        Err(error) if error.code() != ERROR_CANCELLED.to_hresult() => Err(tf!(
            "„{program}“ ließ sich nicht starten. ({})",
            "“{program}” could not be started. ({})",
            error.message()
        )),
        _ => Ok(()),
    }
}

fn is_running(program: &Path) -> bool {
    let Some(name) = program.file_name().filter(|_| program.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
    else {
        return false;
    };
    any_process(|running, id| name.eq_ignore_ascii_case(running) && is_process_of(id, program))
}

fn is_process_of(id: u32, program: &Path) -> bool {
    // Ein Prozess, der gerade endet, steht noch in der Liste. Windows verweigert dann für etwa eine Millisekunde den Zugriff
    // und meldet danach einen anderen Fehler.
    for _ in 0..10 {
        match path_of(id) {
            Ok(path) => return path.eq_ignore_ascii_case(&program.to_string_lossy()),
            Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => sleep(Duration::from_millis(20)),
            Err(_) => return false,
        }
    }
    // Name gleich, Ordner auf Dauer nicht zu lesen: eher dasselbe Programm als ein anderes
    true
}

fn is_named_running(name: &str) -> bool {
    any_process(|running, _| running.eq_ignore_ascii_case(name))
}

/// Fragt für jeden Prozess mit Namen und Nummer, bis einer passt.
fn any_process(is_it: impl Fn(&str, u32) -> bool) -> bool {
    // SAFETY: dwSize sagt, wie groß `entry` ist, und das Handle wird wieder geschlossen
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut next = Process32FirstW(all, &mut entry);
        let mut found = false;
        while next.is_ok() && !found {
            let length = entry.szExeFile.iter().position(|sign| *sign == 0).unwrap_or(entry.szExeFile.len());
            found = is_it(&String::from_utf16_lossy(&entry.szExeFile[..length]), entry.th32ProcessID);
            next = Process32NextW(all, &mut entry);
        }
        let _ = CloseHandle(all);
        found
    }
}

fn path_of(process: u32) -> windows::core::Result<String> {
    // länger wird unter Windows kein Pfad
    let mut path = vec![0u16; 32_768];
    let mut length = path.len() as u32;
    // SAFETY: `length` nennt den Platz in `path`, und das Handle wird wieder geschlossen
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process)?;
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        read?;
    }
    Ok(String::from_utf16_lossy(&path[..length as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    #[test]
    fn finds_itself_running() {
        let own = std::env::current_exe().unwrap();
        assert!(is_running(&own));
        assert!(!is_running(&Path::new(r"C:\anderswo").join(own.file_name().unwrap())));
        assert!(!is_running(Path::new("steam://rungameid/1")));
    }

    #[test]
    fn a_program_that_has_just_ended_is_not_running() {
        let shell = std::path::PathBuf::from(std::env::var_os("ComSpec").unwrap());
        // Die Testdatei hat keine Konsole, ohne die Angabe ginge bei jedem Lauf ein Terminalfenster auf.
        let mut command = std::process::Command::new(&shell);
        let mut child = command.args(["/c", "exit"]).creation_flags(CREATE_NO_WINDOW.0).spawn().unwrap();
        child.wait().unwrap();
        // `child` hält den Prozess noch fest, die Nummer gehört also niemand anderem
        assert!(!is_process_of(child.id(), &shell));
        // Windows vergibt diese Nummer nie
        assert!(!is_process_of(u32::MAX - 3, &shell));
    }

    #[test]
    fn a_missing_program_is_named() {
        assert!(start(r"C:\fehlt\nicht da.exe", "").unwrap_err().contains("nicht da.exe"));
    }
}
