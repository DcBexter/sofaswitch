//! Das Programm läuft nur einmal, ein zweiter Start gibt an das erste weiter.
use std::process::ExitCode;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WAIT_TIMEOUT, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};
use windows::core::w;

use super::tray::{CLASS, SHOW};

/// Läuft das Programm schon? Dann übernimmt das andere. Das Handle bleibt offen, bis das Programm endet.
pub fn is_second(wait: bool) -> bool {
    // SAFETY: der Name endet mit 0
    unsafe {
        // noch der frühere Name des Programms, so finden sich alte und neue Version
        let Ok(mutex) = CreateMutexW(None, true, w!(r"Local\Szenenwechsel")) else { return false };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        // mit Ablauf der Zeit läuft die alte Version noch, dann bleibt es bei ihr
        !wait || WaitForSingleObject(mutex, 60_000) == WAIT_TIMEOUT
    }
}

/// Das Programm läuft schon: Es soll sein Fenster zeigen.
pub fn show_other() {
    // SAFETY: ohne eigene Zeiger; ohne Fenster kommt ein Fehler
    unsafe {
        if let Ok(other) = FindWindowW(CLASS, None) {
            // nur wer vorn ist, darf das weitergeben, und das ist gerade dieses Programm
            let mut process = 0;
            GetWindowThreadProcessId(other, Some(&mut process));
            let _ = AllowSetForegroundWindow(process);
            let _ = PostMessageW(Some(other), SHOW, WPARAM(0), LPARAM(0));
        }
    }
}

/// Beendet das laufende Programm und wartet darauf, damit das Setup seine Datei löschen kann.
pub fn quit_other() {
    // SAFETY: wie oben; das Handle wird wieder geschlossen
    unsafe {
        let Ok(other) = FindWindowW(CLASS, None) else { return };
        let mut process = 0;
        GetWindowThreadProcessId(other, Some(&mut process));
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, false, process);
        let _ = PostMessageW(Some(other), WM_CLOSE, WPARAM(0), LPARAM(0));
        if let Ok(handle) = handle {
            // länger, als `Shared::wind_up` für den Weg zurück braucht
            WaitForSingleObject(handle, 30_000);
            let _ = CloseHandle(handle);
        }
    }
}

/// `--scene` gibt es nur unter Linux, wo nicht jeder Desktop Tastenkürzel an Programme vergibt.
pub fn switch_other(_: &str, _: &std::path::Path) -> Option<ExitCode> {
    None
}
