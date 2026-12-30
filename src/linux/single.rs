//! Das Programm läuft nur einmal, ein zweiter Start gibt an das erste weiter. Beide finden sich über einen Namen im
//! D-Bus der Sitzung.
use super::{bus, complain, end, has_owner, is_wayland, tray::say};
use crate::layout;
use crate::scene::{Conf, Scene};
use crate::shared::{Shared, lock};
use crate::switch::{self, Computer, Machine};
use crate::text::tf;
use rust_bausteine::settings;
use std::collections::HashMap;
use std::io::{PipeReader, PipeWriter, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use zbus::blocking::Proxy;
use zbus::fdo::RequestNameFlags;

const NAME: &str = "io.github.dcbexter.SofaSwitch";
const PATH: &str = "/io/github/dcbexter/SofaSwitch";

fn wait_until_gone(longest: Duration) -> bool {
    let started = Instant::now();
    while has_owner(NAME) {
        if started.elapsed() > longest {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Läuft das Programm schon? Dann übernimmt das andere. Der Name bleibt vergeben, bis das Programm endet.
pub fn is_second(wait: bool) -> bool {
    // mit Ablauf der Zeit läuft die alte Version noch, dann bleibt es bei ihr
    if wait && !wait_until_gone(Duration::from_secs(60)) {
        return true;
    }
    let Ok(bus) = bus() else { return false };
    matches!(bus.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into()), Err(zbus::Error::NameTaken))
}

fn other() -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus().map_err(zbus::Error::Failure)?, NAME, PATH, NAME)
}

/// Das Programm läuft schon: Es soll sein Fenster zeigen.
pub fn show_other() {
    let _: zbus::Result<()> = other().and_then(|other| other.call("Show", &()));
}

pub fn quit_other() {
    if has_owner(NAME) {
        // ältere Fassungen antworten nichts und enden immer
        if other().and_then(|other| other.call::<_, _, bool>("Quit", &())).unwrap_or(true) {
            // länger, als `Shared::wind_up` für den Weg zurück braucht
            wait_until_gone(Duration::from_secs(30));
        }
    }
}

fn unknown(name: &str) -> Vec<String> {
    vec![tf!("Die Szene „{name}“ gibt es nicht.", "There is no scene “{name}”.")]
}

/// Das laufende Programm wechselt. Gibt zurück, was nicht geklappt hat, sobald es fertig ist.
fn switch_there(name: &str, file: &Path) -> zbus::Result<Vec<String>> {
    let other = other()?;
    if !tells_outcome(&other.introspect()?) {
        return switch_older(&other, name, file);
    }
    let number: u32 = other.call("Switch", &(name,))?;
    if number == 0 {
        return Ok(unknown(name));
    }
    // Immer wieder fragen statt auf eine Antwort zu warten: Bis jemand das Bild bestätigt, kann eine Minute vergehen
    loop {
        let outcome: zbus::Result<(bool, Vec<String>)> = other.call("Outcome", &(number,));
        let Ok((is_done, problems)) = outcome else {
            return Ok(vec![tf!("{} wurde inzwischen beendet.", "{} was closed in the meantime.", crate::NAME)]);
        };
        if is_done {
            return Ok(problems);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Bis v0.4.0 sagte das Programm nur, ob es die Szene gibt. Nach einem Update läuft es so lange weiter, bis es jemand neu
/// startet.
fn tells_outcome(interface: &str) -> bool {
    interface.contains("\"Outcome\"")
}

fn switch_older(other: &Proxy, name: &str, file: &Path) -> zbus::Result<Vec<String>> {
    let saved = || saved_scene(name, file);
    let now = switch::now();
    // Dann gilt die Szene erst, wenn jemand bestätigt hat, dass ein Bild zu sehen ist
    let is_asking = saved().is_some_and(|scene| {
        let plan = layout::plan(&now.monitors, &scene);
        !scene.kept && plan.is_some_and(|plan| !layout::is_harmless(&now.monitors, &plan.monitors))
    });
    if !other.call::<_, _, bool>("Switch", &(name,))? {
        return Ok(unknown(name));
    }
    Ok(if comes_true(&Computer, saved, is_asking) {
        Vec::new()
    } else {
        vec![tf!(
            "Der Wechsel zu „{name}“ hat nicht ganz geklappt. Warum, steht im Fenster von {}.",
            "Switching to “{name}” did not fully work. The window of {} says why.",
            crate::NAME
        )]
    })
}

/// Sieht an Monitoren und Ton selbst nach, ob die Szene am Ende gilt.
fn comes_true(machine: &impl Machine, saved: impl Fn() -> Option<Scene>, is_asking: bool) -> bool {
    // jeweils etwas länger, als v0.4.0 auf den Ton und auf die Antwort wartet
    const SOUND: Duration = Duration::from_secs(20);
    const ANSWER: Duration = Duration::from_secs(65);
    let (mut was_active, mut since) = (false, machine.time());
    while let Some(scene) = saved() {
        if !scene.has_monitors() && scene.sound.is_none() {
            return true;
        }
        let is_active = switch::look(machine, false, false).is_ok_and(|now| scene.is_active(&now));
        if is_active != was_active {
            (was_active, since) = (is_active, machine.time());
        }
        let lasted = machine.time() - since;
        if is_active && (!is_asking || scene.kept || lasted >= ANSWER) {
            return true;
        }
        if !is_active && lasted >= SOUND {
            return false;
        }
        machine.wait(Duration::from_millis(250));
    }
    false
}

fn saved_scene(name: &str, file: &Path) -> Option<Scene> {
    let conf: Conf = settings::load(file).ok().flatten().unwrap_or_default();
    conf.scenes.into_iter().find(|scene| scene.name == name)
}

/// Dieser Aufruf wechselt selbst. Ohne Fenster kann niemand bestätigen, dass ein Bild zu sehen ist: Eine Szene, die noch
/// nie jemand bestätigt hat, lehnt `switch::to` dann ab.
fn switch_here(name: &str, file: &Path) -> Vec<String> {
    crate::former::copy_settings(file);
    let Some(scene) = saved_scene(name, file) else { return unknown(name) };
    let problems = switch::look(&Computer, scene.has_monitors(), false).map_or_else(
        |problem| vec![problem],
        |now| switch::to(&Computer, &scene, &now, &switch::Haste::default(), None).problems,
    );
    if !problems.is_empty() {
        // wer ein Tastenkürzel gedrückt hat, sieht keine Ausgabe
        say(&tf!("Szene „{name}“", "Scene “{name}”"), &problems.join("\n"));
    }
    problems
}

/// `--scene`: Läuft das Programm, wechselt es selbst, sonst dieser Aufruf.
pub fn switch_other(name: &str, file: &Path) -> Option<ExitCode> {
    let problems = if has_owner(NAME) {
        switch_there(name, file).unwrap_or_else(|error| vec![error.to_string()])
    } else {
        switch_here(name, file)
    };
    problems.iter().for_each(|problem| complain(problem));
    Some(if problems.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Ein Wechsel, dessen Ergebnis noch jemand abholt.
struct Open {
    outcome: Receiver<Vec<String>>,
    /// wann zuletzt jemand danach gefragt hat
    asked: Instant,
}

/// Wer so lange nicht nach dem Ergebnis fragt, ist nicht mehr da: [`switch_there`] fragt alle 100 ms.
const FORGOTTEN: Duration = Duration::from_secs(60);

struct Remote {
    shared: &'static Shared,
    /// mit ihrer Nummer
    open: Mutex<HashMap<u32, Open>>,
    count: AtomicU32,
}

impl Remote {
    fn new(shared: &'static Shared) -> Self {
        Remote { shared, open: Mutex::default(), count: AtomicU32::new(0) }
    }
}

#[zbus::interface(name = "io.github.dcbexter.SofaSwitch")]
impl Remote {
    fn show(&self) {
        self.shared.show();
    }

    /// Gibt eine Nummer für [`Self::outcome`] zurück, 0 heißt, die Szene gibt es nicht.
    fn switch(&self, name: &str) -> u32 {
        let scene = self.shared.conf().scenes.iter().find(|scene| scene.name == name).cloned();
        let Some(scene) = scene else { return 0 };
        let number = self.count.fetch_add(1, Relaxed) + 1;
        let (tell, outcome) = channel();
        {
            let mut open = lock(&self.open);
            open.retain(|_, open| open.asked.elapsed() < FORGOTTEN);
            open.insert(number, Open { outcome, asked: Instant::now() });
        }
        self.shared.switch_and_tell(scene, Some(tell));
        number
    }

    /// Ist der Wechsel fertig, und was hat nicht geklappt?
    fn outcome(&self, number: u32) -> (bool, Vec<String>) {
        let mut all = lock(&self.open);
        let outcome = all.get_mut(&number).map_or(Err(TryRecvError::Disconnected), |open| {
            open.asked = Instant::now();
            open.outcome.try_recv()
        });
        if outcome == Err(TryRecvError::Empty) {
            return (false, Vec::new());
        }
        all.remove(&number);
        (true, outcome.unwrap_or_else(|_| vec![switch::unexpected()]))
    }

    /// Falsch, wenn das Programm weiterläuft.
    fn quit(&self) -> bool {
        self.shared.quit()
    }
}

/// Ab jetzt antwortet das Programm auf die Aufrufe oben und darauf, dass die Sitzung endet.
pub fn serve(shared: &'static Shared) {
    if let Ok(bus) = bus() {
        let _ = bus.object_server().at(PATH, Remote::new(shared));
    }
    quit_on_signal(shared);
}

/// Die schreibende Seite der Leitung, über die [`told_to_end`] Bescheid gibt.
static WAKE: OnceLock<PipeWriter> = OnceLock::new();

/// Während eines Signals ist fast nichts erlaubt, in eine Leitung zu schreiben schon.
extern "C" fn told_to_end(number: i32) {
    if let Some(mut wake) = WAKE.get() {
        let _ = wake.write(&[number as u8]);
    }
}

const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

/// Was schon jemand ignoriert, bleibt so: Mit `nohup` soll das Programm das Terminal überleben.
fn listen_to(number: i32) {
    const IGNORE: usize = 1;
    unsafe extern "C" {
        fn signal(number: i32, handler: usize) -> usize;
    }
    // SAFETY: `told_to_end` passt zur erwarteten Signatur und tut nur, was in einem Signal erlaubt ist
    unsafe {
        if signal(number, IGNORE) != IGNORE {
            signal(number, told_to_end as extern "C" fn(i32) as usize);
        }
    }
}

/// Beim Abmelden schickt das System SIGTERM, Strg + C im Terminal SIGINT, und wer es schließt, SIGHUP. KDE merkt sich jede
/// Anordnung sofort, deshalb muss eine, die noch niemand bestätigt hat, vorher wieder weg.
fn quit_on_signal(shared: &'static Shared) {
    let Ok((mut woken, wake)) = std::io::pipe() else { return };
    let _ = WAKE.set(wake);
    [SIGHUP, SIGINT, SIGTERM].into_iter().for_each(listen_to);
    std::thread::spawn(move || {
        if woken.read_exact(&mut [0]).is_err() {
            return;
        }
        std::thread::spawn(|| {
            shared.wind_up();
            end(0);
        });
        std::thread::spawn(move || end_when_asked_again(woken));
        // Ist der Desktop vorher weg, lässt sich nichts mehr zurückschalten. Warten hielte nur das Abmelden auf.
        while !is_wayland() || wayland_client::Connection::connect_to_env().is_ok() {
            std::thread::sleep(Duration::from_millis(200));
        }
        end(0);
    });
}

/// Noch einmal Strg + C beendet das Programm sofort. Nicht gleich in den ersten Sekunden: Wer gerade kein Bild hat, drückt
/// es womöglich mehrmals, und dann bliebe es dunkel.
fn end_when_asked_again(mut woken: PipeReader) {
    const WAY_BACK: Duration = Duration::from_secs(5);
    let (started, mut number) = (Instant::now(), [0]);
    while woken.read_exact(&mut number).is_ok() {
        if i32::from(number[0]) == SIGINT && started.elapsed() > WAY_BACK {
            end(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::only;
    use crate::switch::fake::{self, Fake, device};
    use std::path::PathBuf;
    use zbus::object_server::Interface;

    fn remote() -> Remote {
        let scene = Scene { name: "TV".into(), ..Default::default() };
        let conf = Conf { scenes: vec![scene], ..Default::default() };
        Remote::new(Box::leak(Box::new(Shared::build(PathBuf::new(), conf, channel().0))))
    }

    #[test]
    fn a_switch_nobody_asks_about_is_forgotten() {
        let remote = remote();
        assert_eq!((remote.switch("Gone"), remote.switch("TV"), remote.switch("TV")), (0, 1, 2));
        assert_eq!(lock(&remote.open).len(), 2);
        lock(&remote.open).get_mut(&1).unwrap().asked = Instant::now().checked_sub(FORGOTTEN).unwrap();
        remote.switch("TV");
        let mut left: Vec<u32> = lock(&remote.open).keys().copied().collect();
        left.sort_unstable();
        assert_eq!(left, [2, 3]);
    }

    #[test]
    fn the_running_program_says_whether_it_tells_the_outcome() {
        let mut interface = String::new();
        remote().introspect_to_writer(&mut interface, 0);
        assert!(tells_outcome(&interface), "{interface}");
        // v0.4.0
        assert!(!tells_outcome("<method name=\"Switch\"><arg type=\"b\" direction=\"out\"/></method>"));
    }

    type Change = fn(&mut fake::State);

    /// Das laufende v0.4.0 tut nach so vielen Sekunden etwas. Zurück kommt, ob es geklappt hat und wie lange das dauerte.
    fn older(scene: &Scene, is_asking: bool, does: &[(u64, Change)]) -> (bool, u64) {
        let machine = Fake::new();
        let done = std::cell::Cell::new(0);
        let saved = || {
            let now = machine.set(|state| state.clock.as_secs());
            for (_, change) in does.iter().filter(|(at, _)| (done.get()..=now).contains(at)) {
                machine.set(change);
            }
            done.set(now + 1);
            // ein Ja, siehe `yes`
            let kept = scene.kept || machine.set(|state| !state.started.is_empty());
            Some(Scene { kept, ..scene.clone() })
        };
        let is_done = comes_true(&machine, saved, is_asking);
        (is_done, machine.set(|state| state.clock.as_secs()))
    }

    #[test]
    fn what_an_older_program_does_not_say_can_be_seen() {
        let sound = Scene { sound: Some(device("TV sound")), ..Default::default() };
        let tv = Scene { sound: sound.sound.clone(), ..only("TV") };
        let to_sound = |state: &mut fake::State| state.now.sound = Some("TV sound".into());
        let to_tv = |state: &mut fake::State| {
            state.now.monitors.iter_mut().for_each(|monitor| {
                (monitor.on, monitor.main) = (monitor.device.name == "TV", monitor.device.name == "TV");
            });
            state.now.sound = Some("TV sound".into());
        };
        let back = |state: &mut fake::State| state.now.sound = Some("Speakers".into());
        assert_eq!(older(&sound, false, &[(14, to_sound)]), (true, 14));
        assert_eq!(older(&sound, false, &[]), (false, 20));
        assert_eq!(older(&tv, false, &[(3, to_tv)]), (true, 3));
        assert_eq!(older(&tv, true, &[(3, to_tv), (63, back)]), (false, 83), "niemand hat geantwortet");
        let yes = |state: &mut fake::State| state.started.push("ja".into());
        assert_eq!(older(&tv, true, &[(3, to_tv), (30, yes)]), (true, 30));
        // ein Programm allein lässt sich nicht nachsehen
        assert!(older(&Scene { program: "game".into(), ..Default::default() }, false, &[]).0);
    }

    /// Der Thread, der wechselt, ist weg oder die Nummer gibt es nicht: Das ist kein Erfolg.
    #[test]
    fn an_unknown_outcome_is_no_success() {
        let (is_done, problems) = remote().outcome(7);
        assert!(is_done && !problems.is_empty());
    }
}
