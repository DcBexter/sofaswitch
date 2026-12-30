//! Bringt die offenen Fenster und den Mauszeiger auf den neuen Hauptmonitor.
//!
//! Unter X11 stellt dieses Programm jedes Fenster selbst an seinen Platz. Unter Wayland darf es nur um den Umzug vom
//! alten Hauptmonitor bitten. Was von einem Monitor weg muss, der ausgeht, verteilt dort der Desktop. KDE bringt es
//! auch zurück, wenn der Monitor wieder angeht, GNOME nur, was jemand von Hand dorthin gezogen hatte.
use super::display::{main_monitor, monitors};
use super::{Desktop, desktop, gnome, is_wayland, kwin, limits, x11};
use crate::layout::Monitor;

pub struct Windows {
    before: Vec<Monitor>,
    /// Unter Wayland kennt sie nur der Desktop.
    all: Vec<x11::Window>,
}

impl Windows {
    pub fn remember() -> Self {
        Windows { before: monitors().unwrap_or_default(), all: if is_wayland() { Vec::new() } else { x11::windows() } }
    }

    /// Nach dem Wechsel. Ohne `along` bleibt jedes Fenster auf seinem Monitor, solange der noch an ist.
    pub fn place(&self, along: bool) {
        let Ok(now) = monitors() else { return };
        // ponytail: bleibt still, wenn es nicht klappt, wie bei gesperrten Fenstern unter Windows
        if !is_wayland() {
            let _ = x11::place(&self.all, &self.before, &now, along);
            return;
        }
        let Some(old) = self.before.iter().find(|monitor| monitor.main) else { return };
        let from = now.iter().find(|monitor| monitor.on && monitor.port == old.port);
        // Bleibt der Hauptmonitor derselbe, wäre ein Umzug schädlich: Der Desktop merkte sich die Fenster dort als daheim.
        let to = now.iter().find(|monitor| monitor.main && monitor.port != old.port);
        if let (Some(from), Some(to), true, None) = (from, to, along, limits().windows) {
            let _ = match desktop() {
                Desktop::Gnome => gnome::move_windows(from.area, to.area),
                _ => kwin::move_windows(from.area, to.area),
            };
        }
    }

    #[cfg(test)]
    pub fn places(&self) -> Vec<(isize, crate::scene::Area)> {
        x11::places()
    }
}

/// Setzt den Mauszeiger in die Mitte des Hauptmonitors.
pub fn pointer_to_main() {
    if let Some(main) = main_monitor().filter(|_| limits().pointer.is_none()) {
        let to = main.area.center();
        match desktop() {
            Desktop::Gnome if is_wayland() => gnome::move_pointer(to),
            _ if is_wayland() => kwin::move_pointer(to),
            _ => x11::move_pointer(to),
        }
    }
}
