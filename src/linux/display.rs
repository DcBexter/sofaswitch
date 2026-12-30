//! Welche Monitore es gibt und welcher davon der Hauptmonitor ist.
//!
//! Anders als unter Windows ist der Hauptmonitor hier nur eine Eigenschaft, die Monitore bleiben an ihrem Platz. Wer sie
//! ändern kann, hängt vom Desktop ab.
use super::{Desktop, desktop, has_owner, is_wayland, kwin, mutter, x11};
use crate::scene::{Area, Device};
use std::time::{Duration, Instant};

/// Ein Monitor, der an ist.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub device: Device,
    /// der Anschluss, etwa `HDMI-1`
    pub connector: String,
    pub area: Area,
    pub main: bool,
}

impl Monitor {
    pub fn is_main(&self) -> bool {
        self.main
    }
}

enum Way {
    /// GNOME und Cinnamon haben dieselbe Schnittstelle unter eigenem Namen
    Mutter(&'static mutter::Service),
    Kwin,
    X11,
    None,
}

fn way() -> Way {
    match desktop() {
        Desktop::Kde => Way::Kwin,
        _ if has_owner(mutter::GNOME.name) => Way::Mutter(&mutter::GNOME),
        _ if has_owner(mutter::CINNAMON.name) => Way::Mutter(&mutter::CINNAMON),
        _ if !is_wayland() => Way::X11,
        _ => Way::None,
    }
}

const NONE: &str = "Dieser Desktop kennt keinen Hauptmonitor.";

pub fn monitors() -> Result<Vec<Monitor>, String> {
    match way() {
        Way::Mutter(service) => mutter::monitors(service),
        Way::Kwin => kwin::monitors(),
        Way::X11 => x11::monitors(),
        Way::None => Err(NONE.into()),
    }
}

/// Macht den Monitor zum Hauptmonitor und wartet, bis der Desktop damit fertig ist.
pub fn make_main(monitor: &Monitor) -> Result<(), String> {
    match way() {
        Way::Mutter(service) => mutter::make_main(service, &monitor.connector)?,
        Way::Kwin => kwin::make_main(&monitor.connector)?,
        Way::X11 => x11::make_main(&monitor.connector)?,
        Way::None => return Err(NONE.into()),
    }
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
        if main_monitor().is_some_and(|main| main.connector == monitor.connector) {
            // die Leisten ziehen erst danach um
            std::thread::sleep(Duration::from_millis(300));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("Der Desktop hat den Hauptmonitor nicht gewechselt.".into())
}

pub fn main_monitor() -> Option<Monitor> {
    monitors().ok()?.into_iter().find(Monitor::is_main)
}
