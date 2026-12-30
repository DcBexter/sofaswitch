//! Bringt die offenen Fenster und den Mauszeiger auf den neuen Hauptmonitor.
//!
//! Beim Wechsel bleiben hier die Monitore an ihrem Platz, also ziehen danach nur die Fenster vom alten Hauptmonitor um.
use super::display::{Monitor, main_monitor, monitors};
use super::{Desktop, desktop, gnome, is_wayland, kwin, limits, x11};

pub struct Windows {
    main: Option<Monitor>,
    /// Unter Wayland kennt sie nur der Desktop.
    all: Vec<x11::Window>,
}

impl Windows {
    pub fn remember() -> Self {
        Windows { main: main_monitor(), all: if is_wayland() { Vec::new() } else { x11::windows() } }
    }

    /// Nach dem Wechsel. Ohne `along` bleibt jedes Fenster auf seinem Monitor.
    pub fn place(&self, along: bool) {
        if limits().windows.is_some() || (is_wayland() && !along) {
            return;
        }
        let (Some(old), Ok(now)) = (&self.main, monitors()) else { return };
        let area = |found: fn(&Monitor, &Monitor) -> bool| now.iter().find(|m| found(m, old)).map(|m| m.area);
        let (Some(from), Some(new)) = (area(|m, old| m.connector == old.connector), area(|m, _| m.main)) else {
            return;
        };
        let to = if along { new } else { from };
        // ponytail: bleibt still, wenn es nicht klappt, wie bei gesperrten Fenstern unter Windows
        let _ = match desktop() {
            Desktop::Gnome if is_wayland() => gnome::move_windows(from, to),
            _ if is_wayland() => kwin::move_windows(from, to),
            _ => x11::place(&self.all, from, to, &now.iter().map(|monitor| monitor.area).collect::<Vec<_>>()),
        };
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
