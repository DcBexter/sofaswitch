//! Was Fenster und Infobereich gemeinsam benutzen: die Szenen, der Thread, der wechselt, und was dabei herauskam.
//! Den Infobereich selbst und die Tastenkürzel ergänzt `system::tray`.
use crate::scene::{Conf, Scene};
use crate::switch;
use crate::system::{sound, tray::Tray};
use rust_bausteine::settings;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Was der letzte Wechsel ergeben hat.
#[derive(Clone)]
pub struct Report {
    pub scene: String,
    pub problems: Vec<String>,
}

pub struct Shared {
    file: PathBuf,
    conf: Mutex<Conf>,
    /// Szenen, deren Tastenkürzel schon vergeben war
    taken: Mutex<Vec<usize>>,
    report: Mutex<Option<Report>>,
    /// Das Fenster ist offen. Dann holt es ein Klick nach vorn, statt ein zweites zu öffnen.
    pub is_open: AtomicBool,
    /// Gerade kann ein Update laufen, dann beendet das Menü nichts.
    pub updating: AtomicBool,
    open: Sender<()>,
    work: OnceLock<Sender<Scene>>,
    pub tray: Tray,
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
            is_open: AtomicBool::new(false),
            updating: AtomicBool::new(false),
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
            let _ = work.send(scene);
        }
    }

    pub fn switch_to(&self, index: usize) {
        let scene = self.conf().scenes.get(index).cloned();
        if let Some(scene) = scene {
            self.switch(scene);
        }
    }

    /// Bittet den Thread, dem das Fenster gehört, es zu öffnen.
    pub fn open_window(&self) {
        let _ = self.open.send(());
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
                let problems = switch::to(&scene);
                *lock(&self.report) = Some(Report { scene: scene.name, problems });
                self.done();
            }
        });
        self.start_tray();
    }
}
