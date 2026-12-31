//! Der Wechsel selbst: Monitore, Fenster, Mauszeiger, Ton, Programm, in dieser Reihenfolge.
use crate::layout::{self, Monitor};
use crate::scene::{Device, Now, Scene};
use crate::text::{t, tf};
use std::panic::{AssertUnwindSafe, catch_unwind};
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
/// Lässt sich der Ton so lange nicht einmal abfragen, wird es auch danach nichts.
const SOUND_ANSWERS: Duration = Duration::from_secs(3);

/// Wann ein Wechsel nicht mehr auf den Ton warten soll.
#[derive(Default)]
pub struct Haste {
    /// Das Programm will enden.
    pub closing: AtomicBool,
    /// Der nächste Wechsel steht schon an.
    pub next: AtomicBool,
    /// An den Monitoren ändert sich nichts mehr, es fehlt nur noch der Ton. Dann darf der nächste Wechsel diesen ablösen.
    pub only_sound: AtomicBool,
}

impl Haste {
    fn is_replaced(&self) -> bool {
        self.only_sound.load(Relaxed) && self.next.load(Relaxed)
    }

    /// Lohnt es sich noch, nach dem Ton auch das Programm zu starten?
    fn is_wanted(&self, has_sound: bool) -> bool {
        !self.closing.load(Relaxed) && (has_sound || !self.is_replaced())
    }

    /// So lange darf ein Tongerät noch auf sich warten lassen.
    fn sound_comes(&self) -> Duration {
        if self.is_replaced() { Duration::ZERO } else { SOUND_COMES }
    }
}

/// Was ein Wechsel ergeben hat.
pub struct Outcome {
    pub problems: Vec<String>,
    /// Was von der Szene jetzt gilt. None, wenn alles blieb oder wieder ist, wie es war.
    pub reached: Option<Scene>,
}

/// Zum Anzeigen: Was sich nicht lesen lässt, fehlt einfach.
pub fn now() -> Now {
    look(&Computer, false, false).unwrap_or_default()
}

/// Was gerade gilt. Der Fehler kommt nur, wenn jemand die Monitore oder den Ton wirklich braucht: Manche Desktops
/// verraten gar nichts über Monitore, und der Ton lässt sich dort trotzdem umschalten.
pub fn look(machine: &impl Machine, needs_monitors: bool, needs_sound: bool) -> Result<Now, String> {
    let monitors = match machine.monitors() {
        Err(problem) if needs_monitors => return Err(problem),
        read => read.unwrap_or_default(),
    };
    let (sounds, mut unread_sound) = match machine.sounds() {
        Err(problem) if needs_sound => return Err(problem),
        Err(problem) => (Vec::new(), Some(problem)),
        Ok(sounds) => (sounds, None),
    };
    // ohne Geräte ist auch der Standard nicht zu erfragen, und ein hängendes Hilfsprogramm hinge gleich noch einmal
    let sound = if sounds.is_empty() { None } else { machine.sound() };
    if !sounds.is_empty() && !sounds.iter().any(|device| Some(&device.id) == sound.as_ref()) {
        unread_sound =
            Some(t("Das Standardgerät fehlt in der Liste.", "The default device is not in the list.").into());
    }
    Ok(Now { monitors, sounds, sound, unread_sound, controllers: machine.controllers() })
}

fn current_sound(now: &Now) -> Option<&Device> {
    now.sounds.iter().find(|device| Some(&device.id) == now.sound.as_ref())
}

/// Dieser Stand als Szene, damit es dorthin einen Weg zurück gibt.
pub fn as_scene(now: Now) -> Scene {
    Scene {
        name: t("Vorheriger Stand", "Previous state").into(),
        monitor: now.main().map(|monitor| monitor.device.clone()),
        sound: current_sound(&now).cloned(),
        layout: now.monitors,
        kept: true,
        ..Default::default()
    }
}

pub fn unexpected() -> String {
    t("Dabei gab es einen unerwarteten Fehler.", "There was an unexpected error.").into()
}

/// Lassen sich die Monitore nicht umschalten, ändert sich nichts: Sonst käme etwa der Ton aus dem Fernseher, während das
/// Bild am Schreibtisch bleibt.
///
/// `ask` fragt, ob ein Bild zu sehen ist. Das geschieht nur, wenn die Szene Monitore ein- oder ausschaltet und es noch
/// niemand bestätigt hat. Bei Nein geht alles zurück, auch der Ton. Kann niemand antworten, wechselt eine solche Szene
/// gar nicht erst.
///
/// `haste` kann das Warten auf den Ton abkürzen.
pub fn to(
    machine: &impl Machine,
    scene: &Scene,
    now: &Now,
    haste: &Haste,
    ask: Option<&mut dyn FnMut() -> bool>,
) -> Outcome {
    // AssertUnwindSafe: Danach zählt nur noch `now`, und das ändert hier niemand
    catch_unwind(AssertUnwindSafe(|| change(machine, scene, now, haste, ask))).unwrap_or_else(|_| {
        let mut problems = vec![unexpected()];
        problems.extend(go_back(machine, now, &haste.closing));
        Outcome { problems, reached: None }
    })
}

fn change(
    machine: &impl Machine,
    scene: &Scene,
    now: &Now,
    haste: &Haste,
    ask: Option<&mut dyn FnMut() -> bool>,
) -> Outcome {
    let closing = &haste.closing;
    let change = match change_monitors(machine, scene, now, closing, ask.is_some()) {
        Ok(change) => change,
        Err(problems) => return Outcome { problems, reached: None },
    };
    let steady = if change.is_new { STEADY } else { Duration::ZERO };
    haste.only_sound.store(!change.is_new, Relaxed);
    let longest = || haste.sound_comes();
    let goes_on = AtomicBool::new(true);
    // Der Ton zieht um, während die Frage noch offen ist: Bis zur Antwort käme er sonst aus dem falschen Raum.
    let (sound, is_seen, lasting) = std::thread::scope(|threads| {
        let sound = threads.spawn(|| {
            machine.set_up_thread();
            let goes_on = || goes_on.load(Relaxed) && !closing.load(Relaxed);
            scene.sound.as_ref().map_or(Ok(()), |device| change_sound(machine, device, steady, longest, goes_on))
        });
        let is_seen = !change.is_daring || ask.is_some_and(|ask| ask());
        goes_on.store(is_seen, Relaxed);
        let lasting = if change.is_daring && is_seen { machine.make_lasting() } else { Ok(()) };
        (sound.join().unwrap_or_else(|_| Err(unexpected())), is_seen, lasting)
    });
    if !is_seen {
        return Outcome { problems: nobody_saw_it(go_back(machine, now, closing)), reached: None };
    }
    let has_program = !scene.program.is_empty() && haste.is_wanted(sound.is_ok());
    let program = if has_program { machine.start(&scene.program, &scene.arguments) } else { Ok(()) };
    let reached = Scene { sound: scene.sound.clone().filter(|_| sound.is_ok()), ..scene.clone() };
    let missing = change.missing.iter().map(|name| not_there(name));
    Outcome {
        problems: missing.chain([lasting, sound, program].into_iter().filter_map(Result::err)).collect(),
        reached: Some(reached).filter(|scene| scene.has_monitors() || scene.sound.is_some()),
    }
}

fn not_there(name: &str) -> String {
    tf!("„{name}“ ist nicht da.", "“{name}” is not there.")
}

/// Die Meldung nach einem Nein. `problems` nennt, was auf dem Weg zurück nicht geklappt hat.
fn nobody_saw_it(problems: Vec<String>) -> Vec<String> {
    let mut all = vec![if problems.is_empty() {
        t(
            "Niemand hat bestätigt, dass ein Bild zu sehen ist. Alles ist wieder wie vorher.",
            "Nobody confirmed that there is a picture. Everything is back as it was.",
        )
        .into()
    } else {
        t("Niemand hat bestätigt, dass ein Bild zu sehen ist.", "Nobody confirmed that there is a picture.").into()
    }];
    all.extend(problems);
    all
}

/// Was mit den Monitoren geschah.
#[derive(Default)]
struct Change {
    /// die an sein sollten, aber fehlen
    missing: Vec<String>,
    is_new: bool,
    /// Vielleicht ist jetzt nirgends ein Bild zu sehen.
    is_daring: bool,
}

fn change_monitors(
    machine: &impl Machine,
    scene: &Scene,
    now: &Now,
    closing: &AtomicBool,
    can_ask: bool,
) -> Result<Change, Vec<String>> {
    if !scene.has_monitors() {
        return Ok(Change::default());
    }
    let before = &now.monitors;
    let Some(plan) = layout::plan(before, scene) else {
        let wanted = scene.monitor.as_ref().or_else(|| scene.layout.iter().find(|m| m.on).map(|m| &m.device));
        return Err(vec![tf!(
            "„{}“ ist nicht da. Ist der Monitor angeschlossen und eingeschaltet? Es wurde nichts geändert.",
            "“{}” is not there. Is the display connected and switched on? Nothing was changed.",
            wanted.map_or("", |device| &device.name)
        )]);
    };
    let is_new = !layout::is_same(before, &plan.monitors);
    let is_daring = is_new && !scene.kept && !layout::is_harmless(before, &plan.monitors);
    if is_daring && !can_ask {
        return Err(vec![tf!(
            "Bei „{}“ hat noch niemand bestätigt, dass ein Bild zu sehen ist. Öffnen Sie {} und wechseln Sie einmal dort \
             zu dieser Szene. Es wurde nichts geändert.",
            "Nobody has confirmed yet that there is a picture with “{}”. Open {} and switch to this scene there once. \
             Nothing was changed.",
            scene.name,
            crate::NAME
        )]);
    }
    if is_new {
        let windows = machine.windows();
        // Was noch niemand gesehen hat, soll einen Neustart nicht überstehen
        if let Err(problem) = machine.arrange(before, &plan.monitors, !is_daring) {
            return Err(std::iter::once(problem).chain(go_back(machine, now, closing)).collect());
        }
        machine.place(&windows, scene.move_windows);
    }
    if scene.move_pointer {
        machine.pointer_to_main();
    }
    Ok(Change { missing: plan.missing, is_new, is_daring })
}

/// Zurück zu dem, was vorher war. Gibt zurück, was dabei nicht geklappt hat.
fn go_back(machine: &impl Machine, before: &Now, closing: &AtomicBool) -> Vec<String> {
    let mut problems = if before.monitors.is_empty() {
        Vec::new()
    } else {
        monitors_back(machine, &before.monitors).unwrap_or_else(|problem| {
            vec![tf!(
                "Die Monitore ließen sich nicht zurückschalten: {problem}",
                "The displays could not be switched back: {problem}"
            )]
        })
    };
    let steady = if closing.load(Relaxed) { Duration::ZERO } else { STEADY };
    problems.extend(match current_sound(before) {
        Some(device) => change_sound(machine, device, steady, || SOUND_COMES, || true).err(),
        None => before.unread_sound.as_ref().map(|problem| {
            tf!(
                "Welches Gerät vorher den Ton hatte, ließ sich nicht abfragen, er bleibt jetzt, wie er ist. ({problem})",
                "Which device had the sound before could not be read, so it stays as it is now. ({problem})"
            )
        }),
    });
    problems
}

/// Zurück zu dieser Anordnung, falls sie nicht mehr gilt. Gibt zurück, was davon inzwischen fehlt.
fn monitors_back(machine: &impl Machine, before: &[Monitor]) -> Result<Vec<String>, String> {
    // Gleich nach einem Wechsel antwortet das System manchmal noch nicht
    const TRIES: u32 = 3;
    let scene = Scene { layout: before.to_vec(), ..Default::default() };
    let try_once = || -> Result<Vec<String>, String> {
        let now = machine.monitors()?;
        let plan =
            layout::plan(&now, &scene).ok_or_else(|| not_there(before.first().map_or("", |m| &m.device.name)))?;
        if !layout::is_same(&now, &plan.monitors) {
            let windows = machine.windows();
            machine.arrange(&now, &plan.monitors, true)?;
            machine.place(&windows, true);
        }
        Ok(plan.missing.iter().map(|name| not_there(name)).collect())
    };
    for _ in 1..TRIES {
        if let Ok(done) = try_once() {
            return Ok(done);
        }
        machine.wait(Duration::from_secs(1));
    }
    try_once()
}

/// Wie es um den Ton steht, nachdem jemand ihn umstellen wollte.
enum Sound {
    /// Das Gerät war schon der Standard.
    Stays,
    Moved,
    /// Das Gerät ist nicht da.
    Missing,
    Refused(String),
    /// Das System gibt keine Auskunft.
    Unread(String),
}

fn move_sound(machine: &impl Machine, wanted: &Device) -> Sound {
    let all = match machine.sounds() {
        Ok(all) => all,
        Err(problem) => return Sound::Unread(problem),
    };
    let Some(device) = wanted.find(&all) else { return Sound::Missing };
    if machine.sound().as_ref() == Some(&device.id) {
        return Sound::Stays;
    }
    machine.make_current(device).map_or_else(Sound::Refused, |()| Sound::Moved)
}

/// Wartet auf das Gerät, höchstens `longest`, und darauf, dass es `steady` lang der Standard bleibt. Hört auf, sobald
/// `goes_on` falsch wird.
fn change_sound(
    machine: &impl Machine,
    wanted: &Device,
    steady: Duration,
    longest: impl Fn() -> Duration,
    goes_on: impl Fn() -> bool,
) -> Result<(), String> {
    let started = machine.time();
    let mut since = None;
    let mut problem = tf!(
        "„{}“ ist nicht da, der Ton blieb unverändert.",
        "“{}” is not there, the sound stays as it was.",
        wanted.name
    );
    while goes_on() {
        // Der Ton über HDMI kommt erst mit dem Bild und meldet sich nach einem Wechsel manchmal kurz ab. Dann wählt das
        // System von selbst ein anderes Gerät.
        let sound = move_sound(machine, wanted);
        let now = machine.time();
        since = if matches!(sound, Sound::Stays) { since.or(Some(now)) } else { None };
        match sound {
            Sound::Stays if since.is_some_and(|since| now - since >= steady) => return Ok(()),
            Sound::Moved if steady.is_zero() => return Ok(()),
            Sound::Unread(error) if now - started >= SOUND_ANSWERS => return Err(error),
            Sound::Refused(error) => problem = error,
            _ => {}
        }
        if now - started >= longest() {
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

    fn to(scene: &Scene, ask: &mut dyn FnMut() -> bool) -> Vec<String> {
        super::to(&Computer, scene, &now(), &Haste::default(), Some(ask)).problems
    }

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
            let problems = to(&other, &mut || true);
            let is_active = other.is_active(&now());
            let on = other.layout.iter().filter(|monitor| monitor.on).count();
            println!("{:?} ({on}) {:?}: {:?} {problems:?}", other.monitor, other.sound, started.elapsed());
            let back = to(&home, &mut || true);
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
            let problems = to(&scene, &mut || {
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
