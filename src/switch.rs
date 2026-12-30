//! Der Wechsel selbst: Monitore, Fenster, Mauszeiger, Ton, Programm, in dieser Reihenfolge.
use crate::layout::{self, Monitor};
use crate::scene::{Device, Now, Scene};
use crate::system::desktop::{self, Windows};
use crate::system::{controllers, display, launch, sound};
use std::time::{Duration, Instant};

pub fn now() -> Now {
    Now {
        monitors: display::monitors().unwrap_or_default(),
        sounds: sound::devices().unwrap_or_default(),
        sound: sound::current(),
        controllers: controllers::all(),
    }
}

/// Dieser Stand als Szene, damit es dorthin einen Weg zurück gibt.
pub fn as_scene(now: Now) -> Scene {
    Scene {
        name: "Vorheriger Stand".into(),
        monitor: now.main().map(|monitor| monitor.device.clone()),
        sound: now.sounds.into_iter().find(|device| Some(&device.id) == now.sound.as_ref()),
        layout: now.monitors,
        kept: true,
        ..Default::default()
    }
}

/// Gibt zurück, was nicht geklappt hat. Lassen sich die Monitore nicht umschalten, ändert sich nichts: Sonst käme etwa
/// der Ton aus dem Fernseher, während das Bild am Schreibtisch bleibt.
///
/// `keep` fragt, ob ein Bild zu sehen ist. Das geschieht nur, wenn die Szene Monitore ein- oder ausschaltet und es noch
/// niemand bestätigt hat. Bei Nein geht alles zurück.
pub fn to(scene: &Scene, keep: impl FnOnce() -> bool) -> Vec<String> {
    let mut problems = Vec::new();
    if scene.has_monitors() {
        match change_monitors(scene, keep) {
            Ok(missing) => problems.extend(missing.iter().map(|name| format!("„{name}“ ist nicht da."))),
            Err(problem) => return vec![problem],
        }
    }
    let sound = scene.sound.as_ref().map_or(Ok(()), change_sound);
    let program = if scene.program.is_empty() { Ok(()) } else { launch::start(&scene.program, &scene.arguments) };
    problems.extend([sound, program].into_iter().filter_map(Result::err));
    problems
}

/// Gibt die Monitore zurück, die an sein sollten, aber fehlen.
fn change_monitors(scene: &Scene, keep: impl FnOnce() -> bool) -> Result<Vec<String>, String> {
    let now = display::monitors()?;
    let Some(plan) = layout::plan(&now, scene) else {
        let wanted = scene.monitor.as_ref().or_else(|| scene.layout.iter().find(|m| m.on).map(|m| &m.device));
        return Err(format!(
            "„{}“ ist nicht da. Ist der Monitor angeschlossen und eingeschaltet? Es wurde nichts geändert.",
            wanted.map_or("", |device| &device.name)
        ));
    };
    if !layout::is_same(&now, &plan.monitors) {
        let windows = Windows::remember();
        if let Err(problem) = display::apply(&now, &plan.monitors) {
            go_back(&now);
            return Err(problem);
        }
        windows.place(scene.move_windows);
        if !scene.kept && !layout::is_harmless(&now, &plan.monitors) {
            if scene.move_pointer {
                desktop::pointer_to_main();
            }
            if !keep() {
                go_back(&now);
                return Err("Niemand hat bestätigt, dass ein Bild zu sehen ist. Alles ist wieder wie vorher.".into());
            }
        }
    }
    if scene.move_pointer {
        desktop::pointer_to_main();
    }
    Ok(plan.missing)
}

/// Zurück zu dieser Anordnung, falls sie nicht mehr gilt.
fn go_back(before: &[Monitor]) {
    let scene = Scene { layout: before.to_vec(), ..Default::default() };
    let Ok(now) = display::monitors() else { return };
    let Some(plan) = layout::plan(&now, &scene).filter(|plan| !layout::is_same(&now, &plan.monitors)) else { return };
    let windows = Windows::remember();
    if display::apply(&now, &plan.monitors).is_ok() {
        windows.place(true);
    }
}

fn change_sound(wanted: &Device) -> Result<(), String> {
    let started = Instant::now();
    loop {
        if let Some(device) = wanted.find(&sound::devices().unwrap_or_default()) {
            return if sound::current().as_ref() == Some(&device.id) { Ok(()) } else { sound::make_current(device) };
        }
        // der Ton über HDMI kommt erst mit dem Bild und meldet sich nach einem Wechsel manchmal kurz ab
        if started.elapsed() > Duration::from_secs(10) {
            return Err(format!("„{}“ ist nicht da, der Ton blieb unverändert.", wanted.name));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Area;

    fn places() -> Vec<(isize, Area)> {
        Windows::remember().places()
    }

    /// Schaltet wirklich um und wieder zurück, siehe CONTRIBUTING.md.
    #[test]
    #[ignore = "schaltet Monitore und Ton des Rechners um"]
    fn there_and_back() {
        crate::system::set_up();
        sound::set_up_thread();
        let (before, windows, home) = (now(), places(), as_scene(now()));
        // reihum jeder als Hauptmonitor, jeder allein und jede Tonausgabe
        let main = |monitor: &Monitor| Scene { monitor: Some(monitor.device.clone()), ..Default::default() };
        let alone = |monitor: &Monitor| {
            let mut layout = before.monitors.clone();
            layout.iter_mut().for_each(|other| other.on = other.device == monitor.device);
            Scene { layout, ..main(monitor) }
        };
        let others = before.monitors.iter().flat_map(|monitor| [main(monitor), alone(monitor)]);
        let sounds = before.sounds.iter().map(|sound| Scene { sound: Some(sound.clone()), ..Default::default() });
        let mut failed = Vec::new();
        for other in others.chain(sounds).filter(|other| !other.is_active(&before)) {
            let started = Instant::now();
            let problems = to(&other, || true);
            let is_active = other.is_active(&now());
            let on = other.layout.iter().filter(|monitor| monitor.on).count();
            println!("{:?} ({on}) {:?}: {:?} {problems:?}", other.monitor, other.sound, started.elapsed());
            let back = to(&home, || true);
            if !is_active || !problems.is_empty() || !back.is_empty() || !home.is_active(&now()) {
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
