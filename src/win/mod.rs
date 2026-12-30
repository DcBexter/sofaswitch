//! Alles, was nur für Windows gilt. `linux` hat dieselben Teile mit denselben Namen.
pub mod autostart;
pub mod controllers;
pub mod desktop;
pub mod display;
pub mod keys;
pub mod launch;
pub mod single;
pub mod sound;
pub mod tray;

use crate::scene::Limits;

pub const START_WITH: &str = "Mit Windows starten";
pub const NO_HOTKEY: &str = "Dieses Tastenkürzel benutzt schon eine andere Szene oder ein anderes Programm.";
/// bei der Eingabe von Tasten auf dem Controller
pub const BUTTONS_NOTE: Option<&str> = Some("Geht mit Controllern von Xbox und solchen, die sich so verhalten.");
/// für die Auswahl eines Programms
pub const PROGRAMS: &[&str] = &["exe", "lnk", "bat", "cmd", "url"];

/// Vor dem ersten Fenster: Sonst gibt Windows bei anderer Skalierung falsche Plätze an.
pub fn set_up() {
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    // SAFETY: ohne Zeiger
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Was hier nicht geht. Windows kann alles.
pub fn limits() -> Limits {
    Limits::default()
}
