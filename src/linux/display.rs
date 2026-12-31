//! Welche Monitore es gibt, welche davon an sind und wie sie liegen.
//!
//! Anders als unter Windows ist der Hauptmonitor hier nur eine Eigenschaft. Wechselt nur er, bleiben alle Monitore an
//! ihrem Platz. Wer sie umschalten kann, hängt vom Desktop ab.
use super::{Desktop, desktop, has_owner, is_wayland, kwin, mutter, x11};
use crate::layout::{Monitor, is_same, park, shift};
use crate::text::t;
use std::time::{Duration, Instant};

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

fn no_main() -> String {
    t("Dieser Desktop kennt keinen Hauptmonitor.", "This desktop has no main display.").into()
}

pub fn monitors() -> Result<Vec<Monitor>, String> {
    let mut all = match way() {
        Way::Mutter(service) => mutter::monitors(service),
        Way::Kwin => kwin::monitors(),
        Way::X11 => x11::monitors(),
        Way::None => Err(no_main()),
    }?;
    park(&mut all);
    Ok(all)
}

/// Schaltet auf diese Anordnung um und wartet, bis der Desktop damit fertig ist. Beide Listen nennen dieselben Monitore
/// in derselben Reihenfolge.
///
/// `_lasting` macht hier keinen Unterschied: GNOME, Cinnamon und X11 vergessen die Anordnung mit dem Abmelden immer, KDE
/// merkt sie sich immer sofort.
pub fn apply(now: &[Monitor], wanted: &[Monitor], _lasting: bool) -> Result<(), String> {
    let mut wanted = wanted.to_vec();
    let areas = || wanted.iter().filter(|monitor| monitor.on).map(|monitor| monitor.area);
    let corner = (areas().map(|area| area.left).min(), areas().map(|area| area.top).min());
    // alle erwarten die linke obere Ecke bei (0, 0)
    shift(&mut wanted, (corner.0.unwrap_or_default(), corner.1.unwrap_or_default()));
    match way() {
        Way::Mutter(service) => mutter::apply(service, &wanted)?,
        Way::Kwin => kwin::apply(now, &wanted)?,
        Way::X11 => x11::apply(now, &wanted)?,
        Way::None => return Err(no_main()),
    }
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        if monitors().is_ok_and(|now| is_same(&now, &wanted)) {
            // die Leisten ziehen erst danach um
            std::thread::sleep(Duration::from_millis(500));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Bildrate oder Skalierung darf der Desktop anpassen, solange die richtigen Monitore an sind
    let is_on = |all: &[Monitor]| all.iter().map(|monitor| (monitor.on, monitor.main)).collect::<Vec<_>>();
    if monitors().is_ok_and(|now| is_on(&now) == is_on(&wanted)) {
        return Ok(());
    }
    Err(t("Der Desktop hat die Monitore nicht umgeschaltet.", "The desktop did not switch the displays.").into())
}

/// Siehe [`apply`].
pub fn make_lasting() -> Result<(), String> {
    Ok(())
}

pub fn main_monitor() -> Option<Monitor> {
    monitors().ok()?.into_iter().find(|monitor| monitor.main)
}
