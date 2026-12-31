//! Das Programm läuft nur einmal, ein zweiter Start gibt an das erste weiter. Beide finden sich über einen Namen im
//! D-Bus der Sitzung.
use super::{bus, complain, end, has_owner, is_wayland, tray::say};
use crate::scene::{Conf, Scene};
use crate::shared::{Shared, lock};
use crate::switch::{self, Computer};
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
use zbus::message::Body;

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

/// Was das laufende Programm auf den Auftrag zum Wechseln antwortet.
#[derive(Debug, PartialEq)]
enum Answer {
    Unknown,
    /// die Nummer, unter der es das Ergebnis sagt
    Number(u32),
    /// Bis v0.4.0 sagte es nur, dass es die Szene gibt. Nach einem Update läuft es weiter, bis es jemand neu startet.
    Older,
}

impl Answer {
    fn read(body: &Body) -> zbus::Result<Self> {
        if let Ok(is_known) = body.deserialize::<bool>() {
            return Ok(if is_known { Answer::Older } else { Answer::Unknown });
        }
        Ok(match body.deserialize()? {
            0 => Answer::Unknown,
            number => Answer::Number(number),
        })
    }
}

/// Das laufende Programm wechselt. Gibt zurück, was nicht geklappt hat, sobald es fertig ist.
fn switch_there(name: &str) -> zbus::Result<Vec<String>> {
    let other = other()?;
    let number = match Answer::read(&other.call_method("Switch", &(name,))?.body())? {
        Answer::Unknown => return Ok(unknown(name)),
        Answer::Number(number) => number,
        Answer::Older => {
            complain(&older(name));
            return Ok(Vec::new());
        }
    };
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

fn older(name: &str) -> String {
    tf!(
        "Der Auftrag für „{name}“ ist übergeben. Es läuft noch die ältere Fassung von {0}, sie kann nicht melden, ob der \
         Wechsel klappt. Nach einem Neustart von {0} übernimmt die neue.",
        "The request for “{name}” has been handed over. The older version of {0} is still running and cannot report \
         whether the switch works. Once you restart {0}, the new one takes over.",
        crate::NAME
    )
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
        switch_there(name).unwrap_or_else(|error| vec![error.to_string()])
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
    use std::path::PathBuf;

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

    /// Was D-Bus als Antwort überbringt
    fn answer(answer: &(impl serde::Serialize + zbus::zvariant::DynamicType)) -> zbus::Result<Answer> {
        Answer::read(&zbus::Message::signal("/", "a.b", "C")?.build(answer)?.body())
    }

    #[test]
    fn the_answer_of_an_older_program_is_understood() {
        assert_eq!(answer(&true).unwrap(), Answer::Older);
        assert_eq!(answer(&false).unwrap(), Answer::Unknown);
        assert_eq!(answer(&0_u32).unwrap(), Answer::Unknown);
        assert_eq!(answer(&7_u32).unwrap(), Answer::Number(7));
        assert!(answer(&"TV").is_err());
        assert!(!older("TV").contains('\n'));
    }

    /// Der Thread, der wechselt, ist weg oder die Nummer gibt es nicht: Das ist kein Erfolg.
    #[test]
    fn an_unknown_outcome_is_no_success() {
        let (is_done, problems) = remote().outcome(7);
        assert!(is_done && !problems.is_empty());
    }
}
