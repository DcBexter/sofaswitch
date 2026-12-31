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
use crate::text::t;
use std::sync::mpsc::channel;
use std::time::Duration;

/// Für Aufrufe, die auf fremde Programme warten und selbst keine Grenze kennen. None, wenn es länger dauert: Dann läuft
/// der Aufruf in seinem Thread weiter, und niemand wartet mehr darauf.
fn within<T: Send + 'static>(longest: Duration, run: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (done, is_done) = channel();
    std::thread::spawn(move || {
        sound::set_up_thread();
        let _ = done.send(run());
    });
    is_done.recv_timeout(longest).ok()
}

pub fn start_with() -> &'static str {
    t("Mit Windows starten", "Start with Windows")
}

pub fn no_hotkey() -> &'static str {
    t(
        "Dieses Tastenkürzel benutzt schon eine andere Szene oder ein anderes Programm.",
        "Another scene or another program already uses this hotkey.",
    )
}

/// bei der Eingabe von Tasten auf dem Controller
pub fn buttons_note() -> Option<&'static str> {
    Some(t(
        "Geht mit Controllern von Xbox und solchen, die sich so verhalten.",
        "Works with Xbox controllers and those that behave like one.",
    ))
}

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
