//! Was Fenster und Infobereich gemeinsam benutzen: die Szenen, der Thread, der wechselt, und was dabei herauskam.
//! Den Infobereich selbst und die Tastenkürzel ergänzt `system::tray`.
use crate::controller::{Hold, Leave, Watch, scenes_for};
use crate::scene::{Conf, Device, Scene};
use crate::switch::{self, Computer, Machine};
use crate::system::{controllers, tray::Tray};
use crate::text::t;
use rust_bausteine::settings;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// So lange wartet das Programm auf die Antwort, ob ein Bild da ist. Der Fernseher kann ein paar Räume weiter stehen.
const ANSWER: Duration = Duration::from_secs(60);

/// Was der letzte Wechsel ergeben hat.
#[derive(Clone)]
pub struct Report {
    pub scene: String,
    pub problems: Vec<String>,
}

/// Ist nach dem Umschalten ein Bild zu sehen?
#[derive(Clone)]
pub struct Question {
    pub until: Instant,
    pub answer: Sender<bool>,
}

/// Zu einem Controller oder einer Tastenkombination passen mehrere Szenen: Welche soll es sein?
#[derive(Clone)]
pub struct Choice {
    pub scenes: Vec<Scene>,
    /// der Controller, mit dem es begann; geht er aus, erledigt sich die Frage
    pub controller: Option<Device>,
}

pub struct Shared {
    file: PathBuf,
    conf: Mutex<Conf>,
    /// Szenen, deren Tastenkürzel schon vergeben war
    taken: Mutex<Vec<usize>>,
    report: Mutex<Option<Report>>,
    question: Mutex<Option<Question>>,
    choice: Mutex<Option<Choice>>,
    /// so viele Wechsel stehen noch aus oder laufen gerade
    pending: AtomicUsize,
    /// der Stand vor dem letzten Wechsel
    before: Mutex<Option<Scene>>,
    /// die Szene, zu der es zuletzt ging
    running: Mutex<Option<Scene>>,
    /// Das Fenster will wissen, was auf Controllern gedrückt wird.
    listening: AtomicBool,
    /// Gerade bearbeitet jemand eine Szene. Dafür geht vielleicht ein Controller an, und der soll nichts auslösen.
    paused: AtomicBool,
    held: AtomicU16,
    /// gedrückt, seit das Fenster zuletzt nachgesehen hat
    pressed: AtomicU16,
    /// Das Fenster ist offen. Dann holt es ein Klick nach vorn, statt ein zweites zu öffnen.
    pub is_open: AtomicBool,
    /// Gerade kann ein Update laufen, dann beendet das Menü nichts.
    pub updating: AtomicBool,
    /// Das Fenster soll nach Updates suchen.
    pub look_for_updates: AtomicBool,
    open: Sender<()>,
    work: OnceLock<Sender<Scene>>,
    pub tray: Tray,
}

/// im Menü des Infobereichs
pub fn look_for_updates() -> &'static str {
    t("Nach Updates suchen", "Look for updates")
}

/// Was der Thread für die Controller von einem Blick zum nächsten behält.
#[derive(Default)]
struct Follow {
    watch: Watch,
    leave: Leave,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

/// Eine Panik in einem Thread soll die anderen nicht mitreißen.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Shared {
    /// Aus dem Thread, dem das Fenster gehört. Über `open` bittet der Infobereich um das Fenster.
    pub fn new(file: PathBuf, conf: Conf, open: Sender<()>) -> &'static Self {
        SHARED.get_or_init(|| Self::build(file, conf, open))
    }

    fn build(file: PathBuf, conf: Conf, open: Sender<()>) -> Self {
        Shared {
            file,
            conf: Mutex::new(conf),
            taken: Mutex::default(),
            report: Mutex::default(),
            question: Mutex::default(),
            choice: Mutex::default(),
            pending: AtomicUsize::new(0),
            before: Mutex::default(),
            running: Mutex::default(),
            listening: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            held: AtomicU16::new(0),
            pressed: AtomicU16::new(0),
            is_open: AtomicBool::new(false),
            updating: AtomicBool::new(false),
            look_for_updates: AtomicBool::new(false),
            open,
            work: OnceLock::new(),
            tray: Tray::new(),
        }
    }

    #[cfg(windows)]
    pub fn get() -> Option<&'static Self> {
        SHARED.get()
    }

    pub fn conf(&self) -> MutexGuard<'_, Conf> {
        lock(&self.conf)
    }

    pub fn file(&self) -> &std::path::Path {
        &self.file
    }

    pub fn save(&self) -> std::io::Result<()> {
        settings::save(&self.file, &*self.conf())
    }

    pub fn is_taken(&self, scene: usize) -> bool {
        lock(&self.taken).contains(&scene)
    }

    pub fn set_taken(&self, scenes: Vec<usize>) {
        *lock(&self.taken) = scenes;
    }

    pub fn take_report(&self) -> Option<Report> {
        lock(&self.report).take()
    }

    pub fn report(&self) -> Option<Report> {
        lock(&self.report).clone()
    }

    /// Wechselt im Hintergrund. Was dazukommt, solange noch ein Wechsel läuft, kommt danach an die Reihe.
    pub fn switch(&self, scene: Scene) {
        if let Some(work) = self.work.get() {
            self.pending.fetch_add(1, Relaxed);
            let _ = work.send(scene);
        }
    }

    pub fn switch_to(&self, index: usize) {
        let scene = self.conf().scenes.get(index).cloned();
        if let Some(scene) = scene {
            self.switch(scene);
        }
    }

    pub fn can_undo(&self) -> bool {
        lock(&self.before).is_some()
    }

    /// Zurück zu dem Stand vor dem letzten Wechsel. Noch einmal führt wieder hierher.
    pub fn undo(&self) {
        let before = lock(&self.before).clone();
        if let Some(before) = before {
            self.switch(before);
        }
    }

    pub fn question(&self) -> Option<Question> {
        lock(&self.question).clone()
    }

    /// Fragt im Fenster, ob ein Bild zu sehen ist. Keine Antwort heißt Nein.
    fn ask(&self) -> bool {
        let (answer, answered) = channel();
        *lock(&self.question) = Some(Question { until: Instant::now() + ANSWER, answer });
        self.show();
        let is_seen = answered.recv_timeout(ANSWER).unwrap_or(false);
        *lock(&self.question) = None;
        is_seen
    }

    /// Einmal bestätigt, fragt das Programm bei dieser Szene nicht mehr.
    fn set_kept(&self, kept: &Scene) {
        let mut conf = self.conf();
        let Some(scene) = conf.scenes.iter_mut().find(|scene| *scene == kept) else { return };
        scene.kept = true;
        drop(conf);
        let _ = self.save();
    }

    /// Braucht noch jemand das Fenster für eine Antwort?
    pub fn is_asking(&self) -> bool {
        self.pending.load(Relaxed) > 0 || lock(&self.choice).is_some() || lock(&self.question).is_some()
    }

    pub fn choice(&self) -> Option<Choice> {
        lock(&self.choice).clone()
    }

    pub fn choose(&self, scene: Option<Scene>) {
        // erst der Auftrag, dann die Frage weg: Sonst schlösse sich das Fenster dazwischen
        if let Some(scene) = scene {
            self.switch(scene);
        }
        *lock(&self.choice) = None;
    }

    /// Wechselt zu der einen Szene, die passt. Bei mehreren fragt das Fenster, welche.
    fn offer(&self, machine: &impl Machine, scenes: Vec<Scene>, controller: Option<Device>) {
        if let [scene] = scenes.as_slice() {
            if !scene.is_active(&switch::look(machine)) {
                self.switch(scene.clone());
            }
        } else if !scenes.is_empty() {
            *lock(&self.choice) = Some(Choice { scenes, controller });
            self.show();
        }
    }

    /// Ein Auftrag aus [`Self::switch`].
    fn carry_out(&self, machine: &impl Machine, scene: &Scene) {
        let now = switch::look(machine);
        // War es der Stand einer Szene, gehört auf dem Weg zurück auch ihr Programm dazu, etwa um Steam Big Picture zu
        // schließen.
        let was = self.conf().scenes.iter().find(|scene| scene.is_active(&now)).cloned();
        let mut before = switch::as_scene(now);
        if let Some(was) = was {
            (before.name, before.program, before.arguments) = (was.name, was.program, was.arguments);
        }
        let mut is_seen = false;
        let problems = switch::to(machine, scene, || {
            is_seen = self.ask();
            is_seen
        });
        if is_seen {
            self.set_kept(scene);
        }
        let now = switch::look(machine);
        if !before.is_active(&now) {
            *lock(&self.before) = Some(before);
        }
        *lock(&self.running) = Some(scene.clone()).filter(|scene| scene.is_active(&now));
        self.pending.fetch_sub(1, Relaxed);
        *lock(&self.report) = Some(Report { scene: scene.name.clone(), problems });
        self.done();
    }

    /// Szenen, die ein Controller startet und beendet.
    fn watch_controllers(&self, machine: &impl Machine) {
        let mut follow = Follow::default();
        loop {
            machine.wait(Duration::from_secs(2));
            self.follow_controllers(machine, &mut follow);
        }
    }

    fn follow_controllers(&self, machine: &impl Machine, Follow { watch, leave }: &mut Follow) {
        let scenes = self.conf().scenes.clone();
        if !scenes.iter().any(|scene| scene.controller.is_some()) {
            (*watch, *leave) = Default::default();
            return;
        }
        let (present, now) = (machine.controllers(), machine.time());
        let is_gone = |device: &Device| !present.iter().any(|other| other.id == device.id);
        lock(&self.choice).take_if(|choice| choice.controller.as_ref().is_some_and(is_gone));
        let new = watch.look(&present, now);
        for device in new.into_iter().filter(|_| !self.paused.load(Relaxed)) {
            self.offer(machine, scenes_for(&device, &scenes).into_iter().cloned().collect(), Some(device));
        }
        let running = lock(&self.running).clone();
        // wer inzwischen selbst etwas umgestellt hat, will nicht zurück
        if leave.is_over(running.as_ref(), &present, now)
            && running.is_some_and(|scene| scene.is_active(&switch::look(machine)))
        {
            self.undo();
        }
    }

    /// Tasten auf dem Controller, für Szenen und für die Fragen im Fenster.
    fn watch_buttons(&self, machine: &impl Machine) {
        loop {
            let is_needed =
                || self.listening.load(Relaxed) || self.conf().scenes.iter().any(|scene| scene.buttons != 0);
            if !is_needed() {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
            let mut buttons = controllers::Buttons::new();
            let mut last = buttons.read();
            let mut hold = Hold::new(last, Instant::now());
            while is_needed() {
                std::thread::sleep(Duration::from_millis(30));
                let held = buttons.read();
                self.held.store(held, Relaxed);
                self.pressed.fetch_or(held & !last, Relaxed);
                last = held;
                if let Some(combination) = hold.look(held, Instant::now())
                    && !self.paused.load(Relaxed)
                {
                    let scenes = self.conf().scenes.clone();
                    self.offer(
                        machine,
                        scenes.into_iter().filter(|scene| scene.buttons == combination).collect(),
                        None,
                    );
                }
            }
            self.held.store(0, Relaxed);
        }
    }

    /// Das Fenster sagt, ob es Tasten von Controllern braucht und ob Controller gerade nichts auslösen sollen.
    pub fn listen(&self, wanted: bool, paused: bool) {
        self.paused.store(paused, Relaxed);
        if self.listening.swap(wanted, Relaxed) != wanted {
            self.pressed.store(0, Relaxed);
        }
    }

    /// Welche Tasten seit dem letzten Mal dazukamen.
    pub fn take_pressed(&self) -> u16 {
        self.pressed.swap(0, Relaxed)
    }

    pub fn held(&self) -> u16 {
        self.held.load(Relaxed)
    }

    /// Bittet den Thread, dem das Fenster gehört, es zu öffnen.
    pub fn open_window(&self) {
        let _ = self.open.send(());
    }

    /// Aus dem Menü im Infobereich. Was dabei herauskommt, zeigt das Fenster.
    pub fn show_updates(&self) {
        self.look_for_updates.store(true, Relaxed);
        self.show();
    }

    /// Sagt einmal, dass das Programm ohne Fenster weiterläuft.
    pub fn tell_it_stays(&self) {
        if !std::mem::replace(&mut self.conf().told_tray, true) {
            let _ = self.save();
            self.tell();
        }
    }

    /// Startet den Infobereich und wartet, bis es ihn gibt.
    pub fn start(&'static self) {
        let (work, orders) = channel::<Scene>();
        let _ = self.work.set(work);
        std::thread::spawn(move || {
            Computer.set_up_thread();
            for scene in orders {
                self.carry_out(&Computer, &scene);
            }
        });
        std::thread::spawn(move || {
            Computer.set_up_thread();
            self.watch_controllers(&Computer);
        });
        std::thread::spawn(move || {
            Computer.set_up_thread();
            self.watch_buttons(&Computer);
        });
        self.start_tray();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{USB, Wanted};
    use crate::layout::tests::only;
    use crate::switch::fake::{Fake, device};

    fn shared(scenes: &[Scene]) -> Shared {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("sofaswitch-shared-{}-{}.json", std::process::id(), COUNT.fetch_add(1, Relaxed));
        let conf = Conf { scenes: scenes.to_vec(), ..Default::default() };
        Shared::build(std::env::temp_dir().join(name), conf, channel().0)
    }

    impl Shared {
        /// Wie im Programm, nur gleich hier.
        fn now_to(&self, machine: &Fake, scene: &Scene) -> Vec<String> {
            self.pending.fetch_add(1, Relaxed);
            self.carry_out(machine, scene);
            self.take_report().unwrap().problems
        }

        /// Wechselt und tut `then`, sobald die Frage nach dem Bild kommt.
        fn asked(&self, machine: &Fake, scene: &Scene, then: impl FnOnce(&Question)) -> Vec<String> {
            std::thread::scope(|threads| {
                let done = threads.spawn(|| self.now_to(machine, scene));
                let question = loop {
                    if let Some(question) = self.question() {
                        break question;
                    }
                    assert!(!done.is_finished(), "ohne Frage");
                    std::thread::yield_now();
                };
                then(&question);
                done.join().unwrap()
            })
        }
    }

    fn answer(is_seen: bool) -> impl Fn(&Question) {
        move |question| question.answer.send(is_seen).unwrap()
    }

    /// Nur der Fernseher, mit seinem Ton.
    fn tv() -> Scene {
        Scene { name: "Living room".into(), sound: Some(device("TV sound")), ..only("TV") }
    }

    fn kept() -> Scene {
        Scene { kept: true, ..tv() }
    }

    const ALL: [&str; 3] = ["LG", "Dell", "TV"];

    #[test]
    fn there_and_back() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        assert!(shared.asked(&machine, &tv(), answer(true)).is_empty());
        assert_eq!(machine.on(), ["TV"]);
        assert_eq!(machine.set(|state| state.now.sound.clone()), Some("TV sound".into()));
        // einmal bestätigt, fragt es nicht mehr
        assert!(shared.conf().scenes[0].kept);
        let before = lock(&shared.before).clone().unwrap();
        assert!(shared.now_to(&machine, &before).is_empty());
        assert_eq!(machine.on(), ALL);
        assert_eq!(machine.set(|state| state.now.sound.clone()), Some("Speakers".into()));
        std::fs::remove_file(shared.file()).unwrap();
    }

    #[test]
    fn nobody_sees_a_picture() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        let problems = shared.asked(&machine, &tv(), answer(false));
        assert!(problems[0].contains("Alles ist wieder wie vorher"), "{problems:?}");
        assert_eq!(machine.on(), ALL);
        assert_eq!(machine.set(|state| state.now.sound.clone()), Some("Speakers".into()));
        assert!(!shared.can_undo() && !shared.conf().scenes[0].kept);
    }

    /// Eine Szene, die mit dem Controller beginnt und endet.
    fn with_controller() -> Scene {
        Scene { controller: Some(Wanted::Any), back_after: Some(10), ..kept() }
    }

    struct Sofa {
        machine: Fake,
        shared: Shared,
        follow: Follow,
        orders: std::sync::mpsc::Receiver<Scene>,
    }

    impl Sofa {
        fn new() -> Self {
            let (work, orders) = channel();
            let mut sofa =
                Sofa { machine: Fake::new(), shared: shared(&[with_controller()]), follow: Follow::default(), orders };
            sofa.shared.work.set(work).unwrap();
            sofa.look(1);
            sofa
        }

        fn controller(&self, is_on: bool) {
            let all = if is_on { vec![device(&format!("{USB}1"))] } else { Vec::new() };
            self.machine.set(|state| state.now.controllers = all);
        }

        /// So viele Blicke zu je zwei Sekunden, danach die Aufträge daraus.
        fn look(&mut self, times: u32) {
            for _ in 0..times {
                self.machine.wait(Duration::from_secs(2));
                self.shared.follow_controllers(&self.machine, &mut self.follow);
                while let Ok(scene) = self.orders.try_recv() {
                    self.shared.carry_out(&self.machine, &scene);
                }
            }
        }

        /// Der Controller geht an, die Szene läuft.
        fn sit_down(&mut self) {
            self.controller(true);
            self.look(2);
            assert_eq!(self.machine.on(), ["TV"]);
        }
    }

    #[test]
    fn the_controller_starts_and_ends_a_scene() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.controller(false);
        sofa.look(4);
        assert_eq!(sofa.machine.on(), ["TV"]);
        sofa.look(3);
        assert_eq!(sofa.machine.on(), ALL);
    }

    #[test]
    fn who_changed_something_stays_there() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.machine.set(|state| state.now.monitors[0].on = true);
        sofa.controller(false);
        sofa.look(9);
        assert_eq!(sofa.machine.on(), ["LG", "TV"]);
    }
}
