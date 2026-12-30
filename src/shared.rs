//! Was Fenster und Infobereich gemeinsam benutzen: die Szenen, der Thread, der wechselt, und was dabei herauskam.
//! Den Infobereich selbst und die Tastenkürzel ergänzt `system::tray`.
use crate::controller::{Hold, Leave, Wanted, Watch, scenes_for};
use crate::scene::{Conf, Device, Hotkey, Scene, set_hotkey_ids};
use crate::switch::{self, Computer, Haste, Machine};
use crate::system::{controllers, tray::Tray};
use crate::text::{t, tf};
use rust_bausteine::settings;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering::Relaxed};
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

/// Ein Wechsel, der noch aussteht.
struct Order {
    scene: Scene,
    tell: Option<Sender<Vec<String>>>,
}

pub struct Shared {
    file: PathBuf,
    conf: Mutex<Conf>,
    /// Szenen, deren Tastenkürzel schon vergeben war
    taken: Mutex<Vec<usize>>,
    report: Mutex<Option<Report>>,
    question: Mutex<Option<Question>>,
    choice: Mutex<Option<Choice>>,
    /// Zu diesen Szenen geht es noch, zur ersten gerade.
    pending: Mutex<VecDeque<String>>,
    /// Will das Programm enden, beginnt kein Wechsel mehr, und eine offene Frage zählt als Nein.
    haste: Haste,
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
    work: OnceLock<Sender<Order>>,
    /// Nur einer speichert zugleich, sonst könnte ein älterer Stand zuletzt kommen.
    saving: Mutex<()>,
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
    /// Diese Szene ist vorbei, zurück ging es aber noch nicht.
    over: Option<Scene>,
}

/// Gehört dem Thread mit dem Fenster und endet mit ihm: nach einem Update, ohne Infobereich und auch nach einem Fehler.
pub struct End<'a>(pub &'a Shared);

impl Drop for End<'_> {
    fn drop(&mut self) {
        self.0.wind_up();
        self.0.remove_icon();
    }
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

    pub fn build(file: PathBuf, mut conf: Conf, open: Sender<()>) -> Self {
        // bevor jemand sortiert oder löscht: Danach wäre nicht mehr zu sehen, welche Szene welche Kennung hatte
        set_hotkey_ids(&mut conf.scenes);
        Shared {
            file,
            conf: Mutex::new(conf),
            taken: Mutex::default(),
            report: Mutex::default(),
            question: Mutex::default(),
            choice: Mutex::default(),
            pending: Mutex::default(),
            haste: Haste::default(),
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
            saving: Mutex::default(),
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
        let _saving = lock(&self.saving);
        // eine Kopie: Schreiben kann dauern, und solange wartete jeder, der die Szenen braucht
        let copy = {
            let mut conf = self.conf();
            // für neue Szenen
            set_hotkey_ids(&mut conf.scenes);
            conf.clone()
        };
        settings::save(&self.file, &copy)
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
        self.switch_and_tell(scene, None);
    }

    /// Dasselbe, und `tell` erfährt am Ende, was nicht geklappt hat.
    pub fn switch_and_tell(&self, scene: Scene, tell: Option<Sender<Vec<String>>>) {
        if let Some(work) = self.work.get() {
            let mut pending = lock(&self.pending);
            pending.push_back(scene.name.clone());
            self.haste.next.store(pending.len() > 1, Relaxed);
            let _ = work.send(Order { scene, tell });
        }
    }

    /// Der Wechsel wartet nur noch auf ein Tongerät, und noch hat ihn keiner abgelöst.
    pub fn only_waits(&self) -> bool {
        self.haste.only_sound.load(Relaxed) && !self.haste.next.load(Relaxed)
    }

    /// Zu dieser Szene geht es gerade.
    pub fn switching(&self) -> Option<String> {
        lock(&self.pending).front().cloned()
    }

    /// Die Szene mit diesem Tastenkürzel. Die Nummer wäre kurz nach dem Umsortieren die einer anderen.
    pub fn switch_by(&self, hotkey: Hotkey) {
        let scene = self.conf().scenes.iter().find(|scene| scene.hotkey == Some(hotkey)).cloned();
        if let Some(scene) = scene {
            self.switch(scene);
        }
    }

    /// Bevor das Programm endet: Wo noch niemand ein Bild bestätigt hat, geht es erst zurück.
    pub fn wind_up(&self) {
        // länger als ein Fernseher zum Umschalten braucht, danach endet das Programm trotzdem
        const LONGEST: Duration = Duration::from_secs(25);
        self.haste.closing.store(true, Relaxed);
        self.decline();
        let started = Instant::now();
        while self.switching().is_some() && started.elapsed() < LONGEST {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn can_undo(&self) -> bool {
        lock(&self.before).is_some()
    }

    /// Erst muss ein laufender Wechsel fertig sein: Bis dahin führte es zum Stand vor dem vorigen.
    pub fn is_undo_free(&self) -> bool {
        self.switching().is_none()
    }

    /// Zurück zu dem Stand vor dem letzten Wechsel. Noch einmal führt wieder hierher.
    pub fn undo(&self) {
        let before = lock(&self.before).clone();
        // das Menü kann schon offen gewesen sein, als der Wechsel begann
        if let Some(before) = before.filter(|_| self.is_undo_free()) {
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
        // erst nach der Frage: So übersieht `wind_up` keine, die gerade erst beginnt
        if self.haste.closing.load(Relaxed) {
            return false;
        }
        self.show();
        let is_seen = answered.recv_timeout(ANSWER).unwrap_or(false);
        *lock(&self.question) = None;
        is_seen
    }

    /// Einmal bestätigt, fragt das Programm bei dieser Anordnung nicht mehr.
    fn set_kept(&self, seen: &Scene) {
        for scene in self.conf().scenes.iter_mut().filter(|scene| scene.is_arranged_like(seen)) {
            scene.kept = true;
        }
        let _ = self.save();
    }

    /// Als Test: Die Frage ist offen, und hier kommt die Antwort an.
    #[cfg(test)]
    pub fn pose_question(&self) -> std::sync::mpsc::Receiver<bool> {
        let (answer, answered) = channel();
        *lock(&self.question) = Some(Question { until: Instant::now() + ANSWER, answer });
        answered
    }

    #[cfg(test)]
    pub fn end_question(&self) {
        *lock(&self.question) = None;
    }

    #[cfg(test)]
    pub fn pose_choice(&self, choice: Choice) {
        *lock(&self.choice) = Some(choice);
    }

    #[cfg(test)]
    pub fn pose_switch(&self, scene: Option<&str>) {
        *lock(&self.pending) = scene.map(str::to_owned).into_iter().collect();
        self.haste.only_sound.store(false, Relaxed);
        *lock(&self.before) = None;
    }

    /// Als Test: Dem Wechsel fehlt nur noch ein Tongerät. Davor gab es schon einen.
    #[cfg(test)]
    pub fn pose_wait(&self, before: Scene) {
        *lock(&self.before) = Some(before);
        self.haste.only_sound.store(true, Relaxed);
    }

    /// Braucht noch jemand das Fenster für eine Antwort?
    pub fn is_asking(&self) -> bool {
        self.switching().is_some() || lock(&self.choice).is_some() || lock(&self.question).is_some()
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

    /// Das Fenster geht zu: Was es gerade fragt, beantwortet niemand mehr. Das heißt überall Nein.
    pub fn decline(&self) {
        if let Some(question) = lock(&self.question).take() {
            let _ = question.answer.send(false);
        }
        self.choose(None);
    }

    /// Das Fenster ist zu. Eine Frage, die erst währenddessen kam, hat niemand gesehen: Für sie geht es noch einmal auf.
    pub fn window_closed(&self) {
        self.is_open.store(false, Relaxed);
        if self.question().is_some() || self.choice().is_some() {
            self.open_window();
        }
    }

    /// Wechselt zu der einen Szene, die passt. Bei mehreren fragt das Fenster, welche.
    fn offer(&self, machine: &impl Machine, scenes: Vec<Scene>, controller: Option<Device>) {
        if let [scene] = scenes.as_slice() {
            if !scene.is_active(&switch::look(machine, false, false).unwrap_or_default()) {
                self.switch(scene.clone());
            }
        } else if !scenes.is_empty() {
            *lock(&self.choice) = Some(Choice { scenes, controller });
            self.show();
        }
    }

    /// Ein Auftrag aus [`Self::switch`]. Was dabei auch schiefgeht, der nächste kommt trotzdem an die Reihe.
    fn carry_out(&self, machine: &impl Machine, scene: &Scene) -> Vec<String> {
        // AssertUnwindSafe: Die Sperren hier kommen mit einer Panik zurecht, siehe `lock`
        let problems = catch_unwind(AssertUnwindSafe(|| self.change(machine, scene)))
            .unwrap_or_else(|_| vec![switch::unexpected()]);
        *lock(&self.question) = None;
        self.haste.only_sound.store(false, Relaxed);
        {
            let mut pending = lock(&self.pending);
            pending.pop_front();
            self.haste.next.store(pending.len() > 1, Relaxed);
        }
        *lock(&self.report) = Some(Report { scene: scene.name.clone(), problems: problems.clone() });
        self.done();
        problems
    }

    fn change(&self, machine: &impl Machine, scene: &Scene) -> Vec<String> {
        if self.haste.closing.load(Relaxed) {
            return vec![tf!(
                "{} wird gerade beendet, es wurde nichts geändert.",
                "{} is just quitting, nothing was changed.",
                crate::NAME
            )];
        }
        let now = match switch::look(machine, scene.has_monitors(), false) {
            Ok(now) => now,
            Err(problem) => return vec![problem],
        };
        // War es der Stand einer Szene, gehört auf dem Weg zurück auch ihr Programm dazu, etwa um Steam Big Picture zu
        // schließen.
        let was = self.conf().scenes.iter().find(|scene| scene.is_active(&now)).cloned();
        let mut before = switch::as_scene(now.clone());
        if let Some(was) = was {
            (before.name, before.program, before.arguments) = (was.name, was.program, was.arguments);
        }
        let mut is_seen = false;
        let mut ask = || {
            is_seen = self.ask();
            is_seen
        };
        let done = switch::to(machine, scene, &now, &self.haste, Some(&mut ask));
        if is_seen {
            self.set_kept(scene);
        }
        // beim Abmelden bleiben nur Sekunden, und den Stand danach braucht niemand mehr
        if self.haste.closing.load(Relaxed) {
            return done.problems;
        }
        let after = switch::look(machine, before.has_monitors(), before.sound.is_some());
        let is_known = before.has_monitors() || before.sound.is_some();
        if is_known && after.map_or(done.reached.is_some(), |after| !before.is_active(&after)) {
            *lock(&self.before) = Some(before);
        }
        // ein Wechsel, der nichts geändert hat, beendet auch nichts
        if done.reached.is_some() {
            *lock(&self.running) = done.reached;
        }
        done.problems
    }

    /// Szenen, die ein Controller startet und beendet.
    fn watch_controllers(&self, machine: &impl Machine) {
        let mut follow = Follow::default();
        loop {
            machine.wait(Duration::from_secs(2));
            self.follow_controllers(machine, &mut follow);
        }
    }

    fn follow_controllers(&self, machine: &impl Machine, Follow { watch, leave, over }: &mut Follow) {
        let scenes = self.conf().scenes.clone();
        if !scenes.iter().any(|scene| scene.controller.is_some()) {
            (*watch, *leave, *over) = Default::default();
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
        // Wann sie endet, steht in der Liste: Vielleicht hat sie inzwischen jemand bearbeitet.
        let listed = |own: &Scene| scenes.iter().find(|scene| scene.hotkey_id == own.hotkey_id).cloned();
        let rules = running.as_ref().map(|own| listed(own).unwrap_or_else(|| own.clone()));
        if leave.is_over(running.as_ref().zip(rules.as_ref()), &present, now) {
            over.clone_from(&running);
        }
        let is_on = |wanted: &Wanted| present.iter().any(|device| wanted.fits(device));
        let still_ends =
            rules.is_some_and(|rules| rules.back_after.is_some() && !rules.controller.is_none_or(|it| is_on(&it)));
        over.take_if(|scene| running.as_ref() != Some(scene) || !still_ends);
        let Some(scene) = over.as_ref().filter(|_| !self.paused.load(Relaxed)) else { return };
        // lässt es sich gerade nicht lesen, dann beim nächsten Blick
        let Ok(now) = switch::look(machine, scene.has_monitors(), scene.sound.is_some()) else { return };
        // Steht noch ein Wechsel an, hat gerade jemand selbst gewählt. Klappt der nicht, zählt es beim nächsten Blick.
        if self.switching().is_some() || *lock(&self.running) != running {
            return;
        }
        // wer inzwischen selbst etwas umgestellt hat, will nicht zurück
        if scene.is_active(&now) {
            self.undo();
        }
        *over = None;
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
        let (work, orders) = channel::<Order>();
        let _ = self.work.set(work);
        std::thread::spawn(move || {
            Computer.set_up_thread();
            for Order { scene, tell } in orders {
                let problems = self.carry_out(&Computer, &scene);
                // vielleicht wartet inzwischen niemand mehr darauf
                let _ = tell.map(|tell| tell.send(problems));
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
    use crate::controller::USB;
    use crate::layout::tests::only;
    use crate::switch::fake::{Fake, device, wait_until};
    use crate::test_folder::TestFolder;
    use std::sync::Arc;

    /// mit einem eigenen Ordner für die Einstellungen
    struct Own {
        shared: Shared,
        _folder: TestFolder,
    }

    impl std::ops::Deref for Own {
        type Target = Shared;

        fn deref(&self) -> &Shared {
            &self.shared
        }
    }

    fn shared(scenes: &[Scene]) -> Own {
        static COUNT: AtomicU16 = AtomicU16::new(0);
        let folder = TestFolder::new(&format!("shared-{}", COUNT.fetch_add(1, Relaxed)));
        let conf = Conf { scenes: scenes.to_vec(), ..Default::default() };
        Own { shared: Shared::build(folder.join("settings.json"), conf, channel().0), _folder: folder }
    }

    impl Shared {
        /// Wie im Programm, nur gleich hier.
        fn now_to(&self, machine: &Fake, scene: &Scene) -> Vec<String> {
            lock(&self.pending).push_back(scene.name.clone());
            self.carry_out(machine, scene)
        }

        /// Wechselt und tut `then`, sobald die Frage nach dem Bild kommt.
        fn asked(&self, machine: &Fake, scene: &Scene, then: impl FnOnce(&Question)) -> Vec<String> {
            std::thread::scope(|threads| {
                let done = threads.spawn(|| self.now_to(machine, scene));
                wait_until(|| self.question().is_some() || done.is_finished());
                then(&self.question().expect("ohne Frage"));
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

    /// Die Frage kommt genau dann, wenn das Fenster zugeht.
    #[test]
    fn a_question_nobody_saw_opens_the_window_again() {
        let (open, wanted) = channel();
        let shared = Shared::build(PathBuf::new(), Conf::default(), open);
        shared.is_open.store(true, Relaxed);
        shared.decline();
        let answered = shared.pose_question();
        shared.window_closed();
        assert!(wanted.try_recv().is_ok() && answered.try_recv().is_err());
        // eine beantwortete holt es nicht zurück
        shared.decline();
        shared.window_closed();
        assert!(wanted.try_recv().is_err() && answered.try_recv() == Ok(false));
    }

    /// Unter Wayland ohne Portal und unter X11 ohne Zugriff
    #[cfg(not(windows))]
    #[test]
    fn where_no_hotkey_works_every_scene_with_one_knows() {
        let with = |hotkey| Scene { hotkey, ..tv() };
        let shared = shared(&[with(Some(Hotkey::default())), with(None), with(Some(Hotkey::default()))]);
        crate::system::tray::Hotkeys::None.register(&shared);
        assert_eq!([0, 1, 2].map(|scene| shared.is_taken(scene)), [true, false, true]);
    }

    /// Zwischen dem Wechsel und dem Ja bekommt die Szene einen anderen Namen.
    #[test]
    fn a_new_name_does_not_lose_the_yes() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        shared.asked(&machine, &tv(), |question| {
            shared.conf().scenes[0].name = "Sofa".into();
            question.answer.send(true).unwrap();
        });
        assert!(shared.conf().scenes[0].kept);
    }

    /// Bis zum Ja darf ein Neustart nicht wieder schwarz beginnen.
    #[test]
    fn only_a_yes_makes_it_last() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        shared.asked(&machine, &tv(), |question| {
            assert_eq!((machine.on(), machine.saved()), (vec!["TV".to_owned()], ALL.map(String::from).to_vec()));
            question.answer.send(true).unwrap();
        });
        assert_eq!(machine.saved(), ["TV"]);
        // was schon bestätigt ist, bleibt gleich
        let machine = Fake::new();
        shared.now_to(&machine, &kept());
        assert_eq!(machine.saved(), ["TV"]);
    }

    /// Beenden, Abmelden oder das Setup, während die Frage noch offen ist
    #[test]
    fn whoever_quits_gets_the_old_picture_back() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        shared.asked(&machine, &tv(), |_| {
            assert_eq!(shared.switching().as_deref(), Some("Living room"));
            shared.wind_up();
            assert_eq!((machine.on(), shared.switching()), (ALL.map(String::from).to_vec(), None));
        });
        assert_eq!(machine.saved(), ALL);
        // danach beginnt nichts mehr
        shared.now_to(&machine, &kept());
        assert_eq!(machine.on(), ALL);
    }

    /// Die neue Version läuft schon, oder das Fenster ist abgestürzt.
    #[test]
    fn the_end_of_the_window_thread_brings_the_old_picture_back_too() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        shared.asked(&machine, &tv(), |_| {
            let crash = catch_unwind(AssertUnwindSafe(|| {
                let _end = End(&shared);
                panic!("Absturz des Fensters, gewollt");
            }));
            assert!(crash.is_err());
            assert_eq!((machine.on(), shared.switching()), (ALL.map(String::from).to_vec(), None));
        });
    }

    /// Das Programm will schon enden, wenn die Frage erst beginnt.
    #[test]
    fn who_quits_is_not_asked_anymore() {
        let (shared, started) = (shared(&[]), Instant::now());
        shared.haste.closing.store(true, Relaxed);
        assert!(!shared.ask() && started.elapsed() < Duration::from_secs(5));
    }

    /// Der Wechsel wartet noch auf den Ton.
    #[test]
    fn whoever_quits_does_not_get_the_program_anymore() {
        let game = Scene { sound: Some(device("Gone")), program: "game".into(), ..kept() };
        let (machine, shared) = (Fake::new(), shared(&[]));
        machine.set(|state| state.stands_still = true);
        std::thread::scope(|threads| {
            let done = threads.spawn(|| shared.now_to(&machine, &game));
            wait_until(|| machine.on() == ["TV"]);
            shared.wind_up();
            done.join().unwrap();
        });
        assert_eq!(machine.set(|state| state.started.clone()), [""; 0]);
    }

    /// Nach einem Nein wartet niemand mehr auf den Ton des Fernsehers.
    #[test]
    fn a_no_does_not_wait_for_the_sound() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        machine.set(|state| (state.stands_still, state.now.sounds) = (true, vec![device("Speakers")]));
        shared.asked(&machine, &tv(), |question| {
            let started = Instant::now();
            question.answer.send(false).unwrap();
            while machine.on() != ALL && started.elapsed() < Duration::from_secs(5) {
                std::thread::yield_now();
            }
            let is_back = machine.on() == ALL;
            machine.set(|state| state.stands_still = false);
            assert!(is_back);
        });
    }

    #[test]
    fn a_way_back_that_fails_is_told() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        let problems = shared.asked(&machine, &tv(), |question| {
            machine.set(|state| state.answers = vec![Err("stuck".into()); 9].into());
            question.answer.send(false).unwrap();
        });
        assert_eq!(machine.on(), ["TV"]);
        let all = problems.join(" ");
        assert!(!all.contains("wieder wie vorher") && all.contains("stuck"), "{all}");
        // der alte Stand bleibt erreichbar
        assert!(shared.can_undo());
    }

    /// Der Rückweg gibt nicht beim ersten Lesefehler auf.
    #[test]
    fn the_way_back_tries_again() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        let problems = shared.asked(&machine, &tv(), |question| {
            machine.set(|state| state.unreadable = 1);
            question.answer.send(false).unwrap();
        });
        assert_eq!(machine.on(), ALL);
        assert!(problems[0].contains("Alles ist wieder wie vorher"), "{problems:?}");
    }

    /// Ein Lesefehler heißt nicht, dass kein Monitor da ist.
    #[test]
    fn unread_monitors_are_not_missing_monitors() {
        let (machine, shared) = (Fake::new(), shared(&[kept()]));
        machine.set(|state| state.unreadable = 1);
        assert_eq!(shared.now_to(&machine, &kept()), ["unreadable"]);
        assert_eq!((machine.on(), shared.can_undo()), (ALL.map(String::from).to_vec(), false));
        // nur Ton geht auch dort, wo sich Monitore nie lesen lassen
        machine.set(|state| state.unreadable = 9);
        let sound = Scene { sound: Some(device("TV sound")), ..Default::default() };
        assert!(shared.now_to(&machine, &sound).is_empty());
    }

    #[test]
    fn a_panic_does_not_end_the_switching() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        machine.set(|state| state.panics = true);
        let problems = std::thread::scope(|threads| threads.spawn(|| shared.now_to(&machine, &kept())).join());
        assert!(problems.is_ok_and(|problems| !problems.is_empty()));
        assert_eq!((machine.on(), shared.is_asking()), (ALL.map(String::from).to_vec(), false));
        assert!(shared.now_to(&machine, &kept()).is_empty());
    }

    #[test]
    fn nothing_changed_takes_no_time() {
        let (machine, shared) = (Fake::new(), shared(&[]));
        machine.set(|state| state.now.monitors.truncate(2));
        let problems = shared.now_to(&machine, &kept());
        assert!(problems[0].contains("Es wurde nichts geändert"), "{problems:?}");
        assert_eq!(machine.set(|state| state.clock), Duration::ZERO);
    }

    /// Fehlt nur ein Tongerät, kann es noch kommen. Wer inzwischen etwas anderes wählt, muss darauf nicht warten.
    #[test]
    fn a_missing_sound_does_not_hold_up_the_next_switch() {
        let (machine, shared, (work, _orders)) = (Fake::new(), shared(&[]), channel());
        shared.work.set(work).unwrap();
        machine.set(|state| state.stands_still = true);
        let headphones = Scene { sound: Some(device("Headphones")), program: "player".into(), ..Default::default() };
        let problems = std::thread::scope(|threads| {
            let done = threads.spawn(|| shared.now_to(&machine, &headphones));
            wait_until(|| shared.only_waits());
            shared.switch(kept());
            assert!(!shared.only_waits(), "ein Wechsel löst ihn ab, nicht mehrere");
            done.join().unwrap()
        });
        assert!(problems[0].contains("„Headphones“ ist nicht da"), "{problems:?}");
        assert!(!shared.only_waits());
        // dorthin will niemand mehr
        assert_eq!(machine.set(|state| state.started.len()), 0);
    }

    /// Es gilt nur, solange noch einer ansteht.
    #[test]
    fn the_last_switch_waits_for_its_sound_again() {
        let (machine, shared, (work, orders)) = (Fake::new(), shared(&[]), channel());
        shared.work.set(work).unwrap();
        shared.switch(kept());
        shared.switch(Scene { sound: Some(device("Headphones")), ..Default::default() });
        for order in orders.try_iter() {
            machine.set(|state| state.clock = Duration::ZERO);
            shared.carry_out(&machine, &order.scene);
        }
        assert!(machine.set(|state| state.clock) >= Duration::from_secs(15));
    }

    /// Der Ton eines Fernsehers, der gerade erst angeht, braucht seine Zeit.
    #[test]
    fn the_sound_of_a_new_monitor_may_take_longer() {
        let (machine, shared, (work, _orders)) = (Fake::new(), shared(&[]), channel());
        shared.work.set(work).unwrap();
        machine.set(|state| (state.stands_still, state.now.sounds) = (true, vec![device("Speakers")]));
        std::thread::scope(|threads| {
            let done = threads.spawn(|| shared.now_to(&machine, &kept()));
            wait_until(|| machine.on() == ["TV"]);
            shared.switch(tv());
            std::thread::sleep(Duration::from_millis(50));
            assert!(!shared.only_waits());
            machine.set(|state| (state.stands_still, state.now.sounds) = (false, vec![device("TV sound")]));
            assert_eq!(done.join().unwrap(), [""; 0]);
        });
        assert_eq!(machine.set(|state| state.now.sound.clone()), Some("TV sound".into()));
    }

    /// Eine Bluetooth-Box braucht manchmal, bis sie sich meldet. Wählt niemand etwas anderes, wartet der Wechsel darauf.
    #[test]
    fn a_missing_sound_may_still_come() {
        let (machine, shared) = (Fake::new(), shared(&[]));
        let headphones = Scene { sound: Some(device("Headphones")), ..Default::default() };
        assert!(shared.now_to(&machine, &headphones)[0].contains("ist nicht da"));
        assert!(machine.set(|state| state.clock) >= Duration::from_secs(15));
    }

    #[test]
    fn why_there_is_no_sound() {
        let (machine, shared) = (Fake::new(), shared(&[]));
        machine.set(|state| state.no_sound = Some("pactl fehlt".into()));
        assert_eq!(shared.now_to(&machine, &kept()), ["pactl fehlt"]);
        assert!(machine.set(|state| state.clock) < Duration::from_secs(5));
    }

    /// `--scene` ohne laufendes Programm: Dort ist niemand zu fragen.
    #[test]
    fn without_anyone_to_ask_only_known_scenes_switch() {
        let machine = Fake::new();
        let to = |scene: &Scene| {
            let now = switch::look(&machine, true, true).unwrap();
            switch::to(&machine, scene, &now, &switch::Haste::default(), None).problems
        };
        let problems = to(&tv());
        assert!(problems[0].contains("Es wurde nichts geändert"), "{problems:?}");
        assert_eq!((machine.on(), machine.set(|state| state.clock)), (ALL.map(String::from).to_vec(), Duration::ZERO));
        assert!(to(&kept()).is_empty());
        assert_eq!(machine.on(), ["TV"]);
    }

    #[test]
    fn a_hotkey_finds_its_scene_after_sorting() {
        let hotkey = |key| Hotkey { ctrl: true, key, ..Default::default() };
        let scenes = [1, 2].map(|key| Scene { name: key.to_string(), hotkey: Some(hotkey(key)), ..tv() });
        let (shared, (work, orders)) = (shared(&scenes), channel());
        shared.work.set(work).unwrap();
        shared.conf().scenes.reverse();
        shared.switch_by(hotkey(1));
        assert_eq!((orders.try_recv().unwrap().scene.name, shared.switching()), ("1".into(), Some("1".into())));
        shared.switch_by(hotkey(3));
        assert!(orders.try_recv().is_err());
    }

    /// Zwei gleichnamige Szenen, umsortiert, und danach fehlt die erste.
    #[test]
    fn same_names_do_not_swap_their_hotkeys() {
        let scenes = [1, 2].map(|key| Scene { hotkey: Some(Hotkey { key, ..Default::default() }), ..tv() });
        let shared = shared(&scenes);
        let id_of = |key| {
            let conf = shared.conf();
            conf.scenes.iter().find(|scene| scene.hotkey.unwrap().key == key).unwrap().hotkey_id.clone()
        };
        shared.conf().scenes.swap(0, 1);
        shared.save().unwrap();
        assert_eq!((id_of(1), id_of(2)), ("Living room".into(), "Living room-2".into()));
        shared.conf().scenes.pop();
        shared.conf().scenes.push(scenes[0].clone());
        shared.save().unwrap();
        assert_eq!((id_of(1), id_of(2)), ("Living room".into(), "Living room-2".into()));
        // und so stehen sie auch in der Datei
        let saved: Conf = settings::load(shared.file()).ok().flatten().unwrap();
        assert_eq!(saved.scenes[0].hotkey_id, "Living room-2");
    }

    /// Eine Szene, die mit dem Controller beginnt und endet.
    fn with_controller() -> Scene {
        Scene { controller: Some(Wanted::Any), back_after: Some(10), ..kept() }
    }

    struct Sofa {
        machine: Fake,
        shared: Arc<Own>,
        follow: Follow,
        orders: std::sync::mpsc::Receiver<Order>,
    }

    impl Sofa {
        fn new() -> Self {
            let (work, orders) = channel();
            let shared = Arc::new(shared(&[with_controller()]));
            let mut sofa = Sofa { machine: Fake::new(), shared, follow: Follow::default(), orders };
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
                while let Ok(order) = self.orders.try_recv() {
                    self.shared.carry_out(&self.machine, &order.scene);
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

    /// Der Ton des Fernsehers fehlt, zurück geht es trotzdem.
    #[test]
    fn a_scene_without_its_sound_still_ends() {
        let mut sofa = Sofa::new();
        sofa.machine.set(|state| state.now.sounds.truncate(1));
        sofa.sit_down();
        sofa.controller(false);
        sofa.look(7);
        assert_eq!(sofa.machine.on(), ALL);
    }

    /// Ein Wechsel, der nichts geändert hat, beendet die laufende Szene nicht.
    #[test]
    fn a_failed_switch_does_not_end_the_scene() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        assert!(!sofa.shared.now_to(&sofa.machine, &only("Gone")).is_empty());
        sofa.controller(false);
        sofa.look(7);
        assert_eq!(sofa.machine.on(), ALL);
    }

    #[test]
    fn an_unread_moment_only_delays_the_end() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.controller(false);
        sofa.look(5);
        sofa.machine.set(|state| state.unreadable = 1);
        sofa.look(1);
        assert_eq!(sofa.machine.on(), ["TV"]);
        sofa.look(1);
        assert_eq!(sofa.machine.on(), ALL);
    }

    #[test]
    fn nobody_is_moved_away_while_editing() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.shared.listen(false, true);
        sofa.controller(false);
        sofa.look(9);
        assert_eq!(sofa.machine.on(), ["TV"]);
        // danach holt es das nach, außer der Controller ist wieder an
        sofa.shared.listen(false, false);
        sofa.look(1);
        assert_eq!(sofa.machine.on(), ALL);
    }

    /// Wer die laufende Szene bearbeitet, meint auch die, die gerade läuft.
    #[test]
    fn what_someone_edits_counts_for_the_running_scene_too() {
        let after = |edit: fn(&mut Scene)| {
            let mut sofa = Sofa::new();
            sofa.sit_down();
            sofa.controller(false);
            sofa.look(3);
            edit(&mut sofa.shared.conf().scenes[0]);
            sofa.look(1);
            let soon = sofa.machine.on();
            sofa.look(20);
            (soon.len(), sofa.machine.on().len())
        };
        assert_eq!(after(|_| {}), (1, 3), "unverändert nach 10 Sekunden");
        assert_eq!(after(|scene| scene.back_after = Some(5)), (3, 3), "nach 5 Sekunden");
        assert_eq!(after(|scene| scene.back_after = Some(300)), (1, 1), "nach 5 Minuten");
        assert_eq!(after(|scene| scene.back_after = None), (1, 1), "gar nicht");
        // einer, der noch gar nicht an war, kann auch nicht ausgehen
        assert_eq!(after(|scene| scene.controller = Some(Wanted::Bluetooth)), (1, 1), "ein anderer Controller");
        // wo Monitore stehen, gilt erst beim nächsten Wechsel, zurück geht es trotzdem
        assert_eq!(after(|scene| scene.layout.clear()), (1, 3), "andere Monitore");
    }

    /// Die Frist ist schon um, es ging nur wegen des offenen Dialogs noch nicht zurück.
    #[test]
    fn an_edit_can_still_stop_the_way_back() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.shared.listen(false, true);
        sofa.controller(false);
        sofa.look(9);
        sofa.shared.conf().scenes[0].back_after = None;
        sofa.shared.listen(false, false);
        sofa.look(9);
        assert_eq!(sofa.machine.on(), ["TV"]);
    }

    #[test]
    fn a_scene_with_a_new_name_still_ends() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.shared.conf().scenes[0].name = "Sofa".into();
        sofa.controller(false);
        sofa.look(7);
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

    /// Die Frist des Controllers läuft ab, während ein selbst gewählter Wechsel noch ansteht.
    #[test]
    fn the_controller_does_not_undo_what_someone_just_chose() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.controller(false);
        sofa.look(5);
        sofa.shared.switch(Scene { kept: true, ..only("Dell") });
        sofa.look(3);
        assert_eq!(sofa.machine.on(), ["Dell"]);
    }

    /// Er wird genau in dem Augenblick fertig, in dem der Weg zurück beginnen soll.
    #[test]
    fn a_switch_that_is_just_done_counts_too() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.controller(false);
        sofa.look(5);
        let shared = sofa.shared.clone();
        let done = move || *lock(&shared.running) = Some(only("Dell"));
        sofa.machine.set(|state| state.meanwhile = Some(Box::new(done)));
        sofa.look(1);
        assert!(sofa.machine.set(|state| state.meanwhile.is_none()));
        assert_eq!(sofa.machine.on(), ["TV"]);
    }

    /// Klappt der eigene Wechsel nicht, geht es danach trotzdem zurück.
    #[test]
    fn a_failed_choice_only_delays_the_end() {
        let mut sofa = Sofa::new();
        sofa.sit_down();
        sofa.controller(false);
        sofa.look(5);
        sofa.shared.switch(only("Gone"));
        sofa.look(1);
        assert_eq!(sofa.machine.on(), ["TV"]);
        sofa.look(1);
        assert_eq!(sofa.machine.on(), ALL);
    }

    #[test]
    fn undo_waits_until_the_switch_is_done() {
        let (machine, shared, (work, orders)) = (Fake::new(), shared(&[]), channel());
        shared.work.set(work).unwrap();
        shared.now_to(&machine, &kept());
        assert!(shared.can_undo() && shared.is_undo_free());
        shared.switch(tv());
        shared.undo();
        assert!(shared.can_undo() && !shared.is_undo_free());
        assert_eq!(orders.try_iter().count(), 1, "nur der Wechsel selbst");
        shared.carry_out(&machine, &tv());
        shared.undo();
        assert!(orders.try_iter().count() == 1);
    }

    /// `--scene`, während das Programm gerade endet
    #[test]
    fn a_switch_while_closing_is_no_success() {
        let (machine, shared) = (Fake::new(), shared(&[kept()]));
        shared.wind_up();
        let problems = shared.now_to(&machine, &kept());
        assert!(problems[0].contains("nichts geändert"), "{problems:?}");
        assert_eq!(machine.on(), ALL);
    }

    /// Der Ton war am Anfang nicht zu lesen. Dann weiß niemand, wohin er zurück soll.
    #[test]
    fn a_sound_nobody_knew_is_not_called_as_before() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        // die Zeit steht, sonst gäbe der Wechsel den Ton auf, bevor er hier wieder zu lesen ist
        machine.set(|state| (state.stands_still, state.no_sound) = (true, Some("pactl hängt".into())));
        let problems = shared.asked(&machine, &tv(), |question| {
            machine.set(|state| (state.stands_still, state.no_sound) = (false, None));
            wait_until(|| machine.set(|state| state.now.sound.clone()) == Some("TV sound".into()));
            question.answer.send(false).unwrap();
        });
        let all = problems.join(" ");
        assert_eq!(machine.on(), ALL);
        assert!(!all.contains("wieder wie vorher") && all.contains("pactl hängt"), "{all}");
    }

    /// Die Geräte sind zu lesen, nur nicht, welches davon gerade gilt.
    #[test]
    fn an_unknown_current_sound_is_told_too() {
        let (machine, shared) = (Fake::new(), shared(&[tv()]));
        machine.set(|state| state.now.sound = None);
        let problems = shared.asked(&machine, &tv(), answer(false));
        assert!(!problems[0].contains("wieder wie vorher") && problems.len() == 2, "{problems:?}");
    }

    /// Das Umschalten bricht mittendrin ab, und ein Teil gilt schon.
    #[test]
    fn a_switch_that_stops_halfway_is_taken_back() {
        let (machine, shared) = (Fake::new(), shared(&[kept()]));
        machine.set(|state| state.stops_halfway = true);
        assert_eq!(shared.now_to(&machine, &kept()), ["halfway"]);
        assert_eq!((machine.on(), machine.saved()), (ALL.map(String::from).to_vec(), ALL.map(String::from).to_vec()));
        assert!(!shared.can_undo());
    }
}
