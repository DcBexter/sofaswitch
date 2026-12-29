//! Der Wechsel selbst: Hauptmonitor, Fenster, Mauszeiger, Ton, Programm, in dieser Reihenfolge.
use crate::desktop::{self, Windows};
use crate::scene::{Device, Now, Scene};
use crate::{display, launch, sound};
use std::time::{Duration, Instant};

pub fn now() -> Now {
    let monitors = display::monitors().unwrap_or_default();
    Now {
        monitor: monitors.iter().find(|monitor| monitor.is_main()).map(|monitor| monitor.device.id.clone()),
        monitors: monitors.into_iter().map(|monitor| monitor.device).collect(),
        sounds: sound::devices().unwrap_or_default(),
        sound: sound::current(),
    }
}

/// Gibt zurück, was nicht geklappt hat. Fehlt der Monitor, ändert sich nichts: Sonst käme etwa der Ton aus dem
/// Fernseher, während das Bild am Schreibtisch bleibt.
pub fn to(scene: &Scene) -> Vec<String> {
    if let Some(wanted) = &scene.monitor
        && let Err(problem) = change_monitor(wanted, scene)
    {
        return vec![problem];
    }
    let sound = scene.sound.as_ref().map_or(Ok(()), change_sound);
    let program = if scene.program.is_empty() { Ok(()) } else { launch::start(&scene.program, &scene.arguments) };
    [sound, program].into_iter().filter_map(Result::err).collect()
}

fn change_monitor(wanted: &Device, scene: &Scene) -> Result<(), String> {
    let monitors = display::monitors()?;
    let devices: Vec<Device> = monitors.iter().map(|monitor| monitor.device.clone()).collect();
    let found = wanted.find(&devices).and_then(|device| monitors.iter().find(|monitor| monitor.device == *device));
    let Some(monitor) = found else {
        return Err(format!(
            "„{}“ ist nicht da. Ist der Monitor angeschlossen und eingeschaltet? Es wurde nichts geändert.",
            wanted.name
        ));
    };
    if !monitor.is_main() {
        let windows = Windows::remember();
        display::make_main(monitor)?;
        windows.place(scene.move_windows);
    }
    if scene.move_pointer {
        desktop::pointer_to_main();
    }
    Ok(())
}

fn change_sound(wanted: &Device) -> Result<(), String> {
    let started = Instant::now();
    loop {
        if let Some(device) = wanted.find(&sound::devices().unwrap_or_default()) {
            return if sound::current().as_ref() == Some(&device.id) { Ok(()) } else { sound::make_current(device) };
        }
        // der Ton über HDMI meldet sich nach einem Wechsel manchmal kurz ab
        if started.elapsed() > Duration::from_secs(5) {
            return Err(format!("„{}“ ist nicht da, der Ton blieb unverändert.", wanted.name));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Area;
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

    fn places() -> Vec<(isize, Area)> {
        Windows::remember().places()
    }

    /// Schaltet wirklich um und wieder zurück, siehe CONTRIBUTING.md.
    #[test]
    #[ignore = "schaltet Monitore und Ton des Rechners um"]
    fn there_and_back() {
        // SAFETY: ohne Zeiger
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        sound::set_up_thread();
        let (before, windows) = (now(), places());
        let scene = |monitor: Option<&Device>, sound: Option<&Device>| Scene {
            monitor: monitor.cloned(),
            sound: sound.cloned(),
            ..Default::default()
        };
        let device = |all: &[Device], id: &Option<String>| all.iter().find(|d| Some(&d.id) == id.as_ref()).cloned();
        let home =
            scene(device(&before.monitors, &before.monitor).as_ref(), device(&before.sounds, &before.sound).as_ref());
        let others = before.monitors.iter().map(|monitor| scene(Some(monitor), None));
        let others = others.chain(before.sounds.iter().map(|sound| scene(None, Some(sound))));
        let mut failed = Vec::new();
        for other in others.filter(|other| !other.is_active(&before)) {
            let started = Instant::now();
            let problems = to(&other);
            let is_active = other.is_active(&now());
            println!("{:?} {:?}: {:?} {problems:?}", other.monitor, other.sound, started.elapsed());
            let back = to(&home);
            if !is_active || !problems.is_empty() || !back.is_empty() || now() != before {
                failed.push((other, problems, back));
            }
        }
        let after = places();
        for (handle, area) in &windows {
            if let Some((_, moved)) = after.iter().find(|place| place.0 == *handle).filter(|place| place.1 != *area) {
                println!("Fenster {handle:#x}: {area:?} -> {moved:?}");
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }
}
