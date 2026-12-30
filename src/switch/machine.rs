//! Der Rechner, wie ihn der Wechsel sieht: Monitore, Fenster, Ton, Controller, Programme und die Zeit. Im Test steht dafür
//! eine Attrappe, damit sich Wechsel und Rückweg prüfen lassen, ohne etwas umzuschalten.
use crate::layout::Monitor;
use crate::scene::Device;
use crate::system::{controllers, desktop, display, launch, sound};
use std::time::{Duration, Instant};

pub trait Machine: Sync {
    type Windows;

    fn monitors(&self) -> Result<Vec<Monitor>, String>;
    /// Schaltet die Monitore um und wartet, bis sie so weit sind. Nur mit `lasting` gilt die Anordnung auch nach einem
    /// Neustart, soweit das System den Unterschied kennt.
    fn arrange(&self, now: &[Monitor], wanted: &[Monitor], lasting: bool) -> Result<(), String>;
    /// Die Anordnung, die gerade gilt, gilt ab jetzt auch nach einem Neustart.
    fn make_lasting(&self) -> Result<(), String>;
    /// Wo die Fenster gerade stehen.
    fn windows(&self) -> Self::Windows;
    fn place(&self, windows: &Self::Windows, along: bool);
    fn pointer_to_main(&self);
    fn sounds(&self) -> Result<Vec<Device>, String>;
    /// Kennung der Standardausgabe
    fn sound(&self) -> Option<String>;
    fn make_current(&self, sound: &Device) -> Result<(), String>;
    fn controllers(&self) -> Vec<Device>;
    fn start(&self, program: &str, arguments: &str) -> Result<(), String>;
    /// Einmal in jedem Thread, der nach dem Ton fragt.
    fn set_up_thread(&self) {}
    fn time(&self) -> Instant {
        Instant::now()
    }
    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Der Computer, auf dem das Programm läuft.
pub struct Computer;

impl Machine for Computer {
    type Windows = desktop::Windows;

    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        display::monitors()
    }

    fn arrange(&self, now: &[Monitor], wanted: &[Monitor], lasting: bool) -> Result<(), String> {
        display::apply(now, wanted, lasting)
    }

    fn make_lasting(&self) -> Result<(), String> {
        display::make_lasting()
    }

    fn windows(&self) -> desktop::Windows {
        desktop::Windows::remember()
    }

    fn place(&self, windows: &desktop::Windows, along: bool) {
        windows.place(along);
    }

    fn pointer_to_main(&self) {
        desktop::pointer_to_main();
    }

    fn sounds(&self) -> Result<Vec<Device>, String> {
        sound::devices().map_err(|error| error.to_string())
    }

    fn sound(&self) -> Option<String> {
        sound::current()
    }

    fn make_current(&self, sound: &Device) -> Result<(), String> {
        sound::make_current(sound)
    }

    fn controllers(&self) -> Vec<Device> {
        controllers::all()
    }

    fn start(&self, program: &str, arguments: &str) -> Result<(), String> {
        launch::start(program, arguments)
    }

    fn set_up_thread(&self) {
        sound::set_up_thread();
    }
}
