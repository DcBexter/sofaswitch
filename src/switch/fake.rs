//! Ein ausgedachter Rechner für die Tests. Seine Zeit vergeht nur, wenn der Wechsel wartet.
use super::Machine;
use crate::layout::{Monitor, tests::home};
use crate::scene::{Device, Now};
use crate::shared::lock;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct State {
    pub now: Now,
    /// die Anordnung, die auch nach einem Neustart gilt
    pub saved: Vec<Monitor>,
    pub clock: Duration,
    /// Die Zeit steht, egal wie lange der Wechsel wartet.
    pub stands_still: bool,
    /// So oft lassen sich die Monitore ab jetzt nicht lesen.
    pub unreadable: u32,
    /// Warum der Ton nicht zu lesen ist.
    pub no_sound: Option<String>,
    /// Was die nächsten Umschaltungen ergeben; danach klappt jede.
    pub answers: VecDeque<Result<(), String>>,
    /// Die nächste Umschaltung scheitert, nachdem sie schon alles geändert hat.
    pub stops_halfway: bool,
    pub panics: bool,
    pub started: Vec<String>,
    /// Das geschieht, gleich nachdem jemand den Ton gelesen hat.
    pub meanwhile: Option<Box<dyn FnOnce() + Send>>,
}

/// So lange dauert kein Test, auch nicht unter Last. Danach scheitert er, statt für immer zu hängen.
pub const LONGEST: Duration = Duration::from_secs(30);

pub fn wait_until(is_ready: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_ready() {
        assert!(started.elapsed() < LONGEST, "darauf wartet der Test vergeblich");
        std::thread::yield_now();
    }
}

pub struct Fake {
    start: Instant,
    state: Mutex<State>,
}

pub fn device(name: &str) -> Device {
    Device { id: name.into(), name: name.into() }
}

impl Fake {
    /// Drei Monitore, alle an, und der Ton kommt aus den Lautsprechern.
    pub fn new() -> Self {
        let sounds = vec![device("Speakers"), device("TV sound")];
        let now = Now { monitors: home(), sounds, sound: Some("Speakers".into()), ..Default::default() };
        let state = State {
            saved: now.monitors.clone(),
            now,
            clock: Duration::ZERO,
            stands_still: false,
            unreadable: 0,
            no_sound: None,
            answers: VecDeque::new(),
            stops_halfway: false,
            panics: false,
            started: Vec::new(),
            meanwhile: None,
        };
        Fake { start: Instant::now(), state: Mutex::new(state) }
    }

    pub fn set<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut lock(&self.state))
    }

    /// Die Monitore, die an sind.
    pub fn on(&self) -> Vec<String> {
        self.set(|state| on(&state.now.monitors))
    }

    pub fn saved(&self) -> Vec<String> {
        self.set(|state| on(&state.saved))
    }
}

fn on(all: &[Monitor]) -> Vec<String> {
    all.iter().filter(|monitor| monitor.on).map(|monitor| monitor.device.name.clone()).collect()
}

impl Machine for Fake {
    type Windows = ();

    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        self.set(|state| {
            if state.unreadable > 0 {
                state.unreadable -= 1;
                return Err("unreadable".into());
            }
            Ok(state.now.monitors.clone())
        })
    }

    fn arrange(&self, _: &[Monitor], wanted: &[Monitor], lasting: bool) -> Result<(), String> {
        self.set(|state| {
            state.answers.pop_front().unwrap_or(Ok(()))?;
            state.now.monitors = wanted.to_vec();
            if lasting {
                state.saved = wanted.to_vec();
            }
            if std::mem::take(&mut state.stops_halfway) { Err("halfway".into()) } else { Ok(()) }
        })
    }

    fn make_lasting(&self) -> Result<(), String> {
        self.set(|state| state.saved = state.now.monitors.clone());
        Ok(())
    }

    fn windows(&self) {}

    fn place(&self, (): &(), _: bool) {
        assert!(!self.set(|state| std::mem::take(&mut state.panics)), "Panik mitten im Wechsel, gewollt");
    }

    fn pointer_to_main(&self) {}

    fn sounds(&self) -> Result<Vec<Device>, String> {
        self.set(|state| state.no_sound.clone().map_or(Ok(state.now.sounds.clone()), Err))
    }

    fn sound(&self) -> Option<String> {
        let (sound, meanwhile) =
            self.set(|state| (state.now.sound.clone().filter(|_| state.no_sound.is_none()), state.meanwhile.take()));
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        sound
    }

    fn make_current(&self, sound: &Device) -> Result<(), String> {
        self.set(|state| state.now.sound = Some(sound.id.clone()));
        Ok(())
    }

    fn controllers(&self) -> Vec<Device> {
        self.set(|state| state.now.controllers.clone())
    }

    fn start(&self, program: &str, _: &str) -> Result<(), String> {
        self.set(|state| state.started.push(program.into()));
        Ok(())
    }

    fn time(&self) -> Instant {
        self.start + self.set(|state| state.clock)
    }

    fn wait(&self, time: Duration) {
        assert!(self.start.elapsed() < LONGEST, "der Wechsel wird nicht fertig");
        self.set(|state| state.clock += if state.stands_still { Duration::ZERO } else { time });
        std::thread::yield_now();
    }
}
