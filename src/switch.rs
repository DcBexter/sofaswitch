//! Der Wechsel selbst: Monitore, Fenster, Mauszeiger, Ton, Programm, in dieser Reihenfolge.
use crate::layout::{self, Monitor};
use crate::scene::{Device, Now, Scene};
use crate::text::{t, tf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

#[cfg(test)]
pub mod fake;
mod machine;
pub use machine::{Computer, Machine};

/// So lange kann ein Fernseher brauchen, bis er nach dem Einschalten auch den Ton meldet.
const SOUND_COMES: Duration = Duration::from_secs(15);
/// So lange muss der Ton nach einem Wechsel der Monitore bleiben, wo er ist.
const STEADY: Duration = Duration::from_secs(2);

/// Zum Anzeigen: Was sich nicht lesen lässt, fehlt einfach.
pub fn now() -> Now {
    look(&Computer)
}

pub fn look(machine: &impl Machine) -> Now {
    Now {
        monitors: machine.monitors().unwrap_or_default(),
        sounds: machine.sounds().unwrap_or_default(),
        sound: machine.sound(),
        controllers: machine.controllers(),
    }
}

/// Dieser Stand als Szene, damit es dorthin einen Weg zurück gibt.
pub fn as_scene(now: Now) -> Scene {
    Scene {
        name: t("Vorheriger Stand", "Previous state").into(),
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
/// niemand bestätigt hat. Bei Nein geht alles zurück, auch der Ton.
pub fn to(machine: &impl Machine, scene: &Scene, keep: impl FnOnce() -> bool) -> Vec<String> {
    let mut problems = Vec::new();
    // Mit dem Fernseher verschwindet auch sein Ton, deshalb vor dem Umschalten
    let old_sound = machine.sound().and_then(|id| machine.sounds().ok()?.into_iter().find(|device| device.id == id));
    let go_on = AtomicBool::new(true);
    let sound_back = || old_sound.as_ref().map(|device| change_sound(machine, device, STEADY, &AtomicBool::new(true)));
    let mut change = None;
    if scene.has_monitors() {
        match change_monitors(machine, scene) {
            Ok(done) => {
                problems
                    .extend(done.missing.iter().map(|name| tf!("„{name}“ ist nicht da.", "“{name}” is not there.")));
                change = Some(done);
            }
            Err(problem) => {
                sound_back();
                return vec![problem];
            }
        }
    }
    let steady = if change.as_ref().is_some_and(|change| change.is_new) { STEADY } else { Duration::ZERO };
    // Der Ton zieht um, während die Frage noch offen ist: Bis zur Antwort käme er sonst aus dem falschen Raum.
    let (sound, is_kept) = std::thread::scope(|threads| {
        let sound = threads.spawn(|| {
            machine.set_up_thread();
            scene.sound.as_ref().map_or(Ok(()), |device| change_sound(machine, device, steady, &go_on))
        });
        let is_kept = !change.as_ref().is_some_and(|change| change.is_daring) || keep();
        go_on.store(is_kept, Relaxed);
        (sound.join().unwrap_or(Ok(())), is_kept)
    });
    if let Some(change) = change.filter(|_| !is_kept) {
        go_back(machine, &change.before);
        sound_back();
        return vec![
            t(
                "Niemand hat bestätigt, dass ein Bild zu sehen ist. Alles ist wieder wie vorher.",
                "Nobody confirmed that there is a picture. Everything is back as it was.",
            )
            .into(),
        ];
    }
    let program = if scene.program.is_empty() { Ok(()) } else { machine.start(&scene.program, &scene.arguments) };
    problems.extend([sound, program].into_iter().filter_map(Result::err));
    problems
}

/// Was mit den Monitoren geschah.
struct Change {
    before: Vec<Monitor>,
    /// die an sein sollten, aber fehlen
    missing: Vec<String>,
    is_new: bool,
    /// Vielleicht ist jetzt nirgends ein Bild zu sehen.
    is_daring: bool,
}

fn change_monitors(machine: &impl Machine, scene: &Scene) -> Result<Change, String> {
    let before = machine.monitors()?;
    let Some(plan) = layout::plan(&before, scene) else {
        let wanted = scene.monitor.as_ref().or_else(|| scene.layout.iter().find(|m| m.on).map(|m| &m.device));
        return Err(tf!(
            "„{}“ ist nicht da. Ist der Monitor angeschlossen und eingeschaltet? Es wurde nichts geändert.",
            "“{}” is not there. Is the display connected and switched on? Nothing was changed.",
            wanted.map_or("", |device| &device.name)
        ));
    };
    let is_new = !layout::is_same(&before, &plan.monitors);
    if is_new {
        let windows = machine.windows();
        if let Err(problem) = machine.arrange(&before, &plan.monitors) {
            go_back(machine, &before);
            return Err(problem);
        }
        machine.place(&windows, scene.move_windows);
    }
    if scene.move_pointer {
        machine.pointer_to_main();
    }
    let is_daring = is_new && !scene.kept && !layout::is_harmless(&before, &plan.monitors);
    Ok(Change { before, missing: plan.missing, is_new, is_daring })
}

/// Zurück zu dieser Anordnung, falls sie nicht mehr gilt.
fn go_back(machine: &impl Machine, before: &[Monitor]) {
    let scene = Scene { layout: before.to_vec(), ..Default::default() };
    let Ok(now) = machine.monitors() else { return };
    let Some(plan) = layout::plan(&now, &scene).filter(|plan| !layout::is_same(&now, &plan.monitors)) else { return };
    let windows = machine.windows();
    if machine.arrange(&now, &plan.monitors).is_ok() {
        machine.place(&windows, true);
    }
}

/// Wartet auf das Gerät und darauf, dass es `steady` lang der Standard bleibt. Hört auf, sobald `go_on` falsch wird.
fn change_sound(machine: &impl Machine, wanted: &Device, steady: Duration, go_on: &AtomicBool) -> Result<(), String> {
    let started = machine.time();
    let mut since = None;
    let mut problem = tf!(
        "„{}“ ist nicht da, der Ton blieb unverändert.",
        "“{}” is not there, the sound stays as it was.",
        wanted.name
    );
    while go_on.load(Relaxed) {
        // Der Ton über HDMI kommt erst mit dem Bild und meldet sich nach einem Wechsel manchmal kurz ab. Dann wählt das
        // System von selbst ein anderes Gerät.
        match wanted.find(&machine.sounds().unwrap_or_default()) {
            Some(device) if machine.sound().as_ref() == Some(&device.id) => {
                if machine.time() - *since.get_or_insert_with(|| machine.time()) >= steady {
                    return Ok(());
                }
            }
            Some(device) => {
                since = None;
                if let Err(error) = machine.make_current(device) {
                    problem = error;
                } else if steady.is_zero() {
                    return Ok(());
                }
            }
            None => since = None,
        }
        if machine.time() - started > SOUND_COMES {
            return if since.is_some() { Ok(()) } else { Err(problem) };
        }
        machine.wait(Duration::from_millis(250));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Area, Conf};
    use crate::system::desktop::Windows;
    use rust_bausteine::settings;
    use std::time::Instant;

    fn places() -> Vec<(isize, Area)> {
        Windows::remember().places()
    }

    /// Schaltet wirklich um und wieder zurück, siehe CONTRIBUTING.md.
    #[test]
    #[ignore = "schaltet Monitore und Ton des Rechners um"]
    fn there_and_back() {
        crate::system::set_up();
        Computer.set_up_thread();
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
            let problems = to(&Computer, &other, || true);
            let is_active = other.is_active(&now());
            let on = other.layout.iter().filter(|monitor| monitor.on).count();
            println!("{:?} ({on}) {:?}: {:?} {problems:?}", other.monitor, other.sound, started.elapsed());
            let back = to(&Computer, &home, || true);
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

    /// Ohne Antwort geht alles zurück, auch der Ton, der da schon umgezogen ist.
    #[test]
    #[ignore = "schaltet Monitore und Ton des Rechners um"]
    fn no_answer_goes_back() {
        crate::system::set_up();
        Computer.set_up_thread();
        let (before, home) = (now(), as_scene(now()));
        // Der Ton eines Fernsehers, der gerade aus ist, steht nur noch in den eigenen Szenen
        let file = settings::folder(crate::NAME, "sofaswitch").unwrap_or_default().join("settings.json");
        let conf: Conf = settings::load(&file).ok().flatten().unwrap_or_default();
        let saved: Vec<Device> = conf.scenes.into_iter().filter_map(|scene| scene.sound).collect();
        let mut asked = 0;
        for monitor in &before.monitors {
            let mut layout = before.monitors.clone();
            layout.iter_mut().for_each(|other| other.on = other.device == monitor.device);
            // am liebsten der Ton, der zu diesem Monitor gehört und vielleicht erst mit ihm kommt
            let own = before.sounds.iter().chain(&saved).find(|sound| sound.name.starts_with(&monitor.device.name));
            let sound = own.or_else(|| before.sounds.iter().find(|sound| Some(&sound.id) != before.sound.as_ref()));
            let scene =
                Scene { monitor: Some(monitor.device.clone()), layout, sound: sound.cloned(), ..Default::default() };
            let problems = to(&Computer, &scene, || {
                asked += 1;
                let started = Instant::now();
                while !scene.is_active(&now()) {
                    assert!(started.elapsed() < Duration::from_secs(15), "{:?}", now());
                    std::thread::sleep(Duration::from_millis(100));
                }
                println!("{} und {:?} nach {:?}", monitor.device.name, scene.sound, started.elapsed());
                // manche Geräte melden sich nach dem Umschalten noch einmal ab
                std::thread::sleep(Duration::from_secs(4));
                assert!(scene.is_active(&now()), "{:?}", now());
                false
            });
            println!("{problems:?}");
            assert!(home.is_active(&now()), "{:?}", now());
        }
        assert!(asked > 0 || before.monitors.len() < 2);
    }
}
