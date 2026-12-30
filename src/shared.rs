//! Was Fenster und Infobereich gemeinsam benutzen: die Szenen, der Thread, der wechselt, und was dabei herauskam.
//! Den Infobereich selbst und die Tastenkürzel ergänzt `system::tray`.
use crate::controller::{Hold, Leave, Watch, scenes_for};
use crate::scene::{Conf, Device, Scene};
use crate::switch;
use crate::system::{controllers, sound, tray::Tray};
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

static SHARED: OnceLock<Shared> = OnceLock::new();

/// Eine Panik in einem Thread soll die anderen nicht mitreißen.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Shared {
    /// Aus dem Thread, dem das Fenster gehört. Über `open` bittet der Infobereich um das Fenster.
    pub fn new(file: PathBuf, conf: Conf, open: Sender<()>) -> &'static Self {
        SHARED.get_or_init(|| Shared {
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
        })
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
    fn offer(&self, scenes: Vec<Scene>, controller: Option<Device>) {
        if let [scene] = scenes.as_slice() {
            if !scene.is_active(&switch::now()) {
                self.switch(scene.clone());
            }
        } else if !scenes.is_empty() {
            *lock(&self.choice) = Some(Choice { scenes, controller });
            self.show();
        }
    }

    /// Szenen, die ein Controller startet und beendet.
    fn watch_controllers(&self) {
        let (mut watch, mut leave) = (Watch::default(), Leave::default());
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let scenes = self.conf().scenes.clone();
            if !scenes.iter().any(|scene| scene.controller.is_some()) {
                (watch, leave) = Default::default();
                continue;
            }
            let (present, now) = (controllers::all(), Instant::now());
            let is_gone = |device: &Device| !present.iter().any(|other| other.id == device.id);
            lock(&self.choice).take_if(|choice| choice.controller.as_ref().is_some_and(is_gone));
            let new = watch.look(&present, now);
            for device in new.into_iter().filter(|_| !self.paused.load(Relaxed)) {
                self.offer(scenes_for(&device, &scenes).into_iter().cloned().collect(), Some(device));
            }
            let running = lock(&self.running).clone();
            // wer inzwischen selbst etwas umgestellt hat, will nicht zurück
            if leave.is_over(running.as_ref(), &present, now)
                && running.is_some_and(|scene| scene.is_active(&switch::now()))
            {
                self.undo();
            }
        }
    }

    /// Tasten auf dem Controller, für Szenen und für die Fragen im Fenster.
    fn watch_buttons(&self) {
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
                    self.offer(scenes.into_iter().filter(|scene| scene.buttons == combination).collect(), None);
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
            sound::set_up_thread();
            for scene in orders {
                let now = switch::now();
                // War es der Stand einer Szene, gehört auf dem Weg zurück auch ihr Programm dazu, etwa um Steam Big
                // Picture zu schließen.
                let was = self.conf().scenes.iter().find(|scene| scene.is_active(&now)).cloned();
                let mut before = switch::as_scene(now);
                if let Some(was) = was {
                    (before.name, before.program, before.arguments) = (was.name, was.program, was.arguments);
                }
                let mut is_seen = false;
                let problems = switch::to(&scene, || {
                    is_seen = self.ask();
                    is_seen
                });
                if is_seen {
                    self.set_kept(&scene);
                }
                let now = switch::now();
                if !before.is_active(&now) {
                    *lock(&self.before) = Some(before);
                }
                *lock(&self.running) = Some(scene.clone()).filter(|scene| scene.is_active(&now));
                self.pending.fetch_sub(1, Relaxed);
                *lock(&self.report) = Some(Report { scene: scene.name, problems });
                self.done();
            }
        });
        std::thread::spawn(move || {
            sound::set_up_thread();
            self.watch_controllers();
        });
        std::thread::spawn(move || {
            sound::set_up_thread();
            self.watch_buttons();
        });
        self.start_tray();
    }
}
