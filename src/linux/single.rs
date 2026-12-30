//! Das Programm läuft nur einmal, ein zweiter Start gibt an das erste weiter. Beide finden sich über einen Namen im
//! D-Bus der Sitzung.
use super::{bus, has_owner};
use crate::shared::Shared;
use crate::text::tf;
use crate::{scene::Conf, switch};
use rust_bausteine::settings;
use std::path::Path;
use std::process::ExitCode;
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
        let _: zbus::Result<()> = other().and_then(|other| other.call("Quit", &()));
        wait_until_gone(Duration::from_secs(10));
    }
}

/// `--scene`: Läuft das Programm, wechselt es selbst, sonst dieser Aufruf.
pub fn switch_other(name: &str, file: &Path) -> Option<ExitCode> {
    let problems = if has_owner(NAME) {
        match other().and_then(|other| other.call::<_, _, bool>("Switch", &(name,))) {
            Ok(true) => Vec::new(),
            Ok(false) => vec![tf!("Die Szene „{name}“ gibt es nicht.", "There is no scene “{name}”.")],
            Err(error) => vec![error.to_string()],
        }
    } else {
        crate::former::copy_settings(file);
        let conf: Conf = settings::load(file).ok().flatten().unwrap_or_default();
        match conf.scenes.iter().find(|scene| scene.name == name) {
            // ohne Fenster kann niemand antworten
            Some(scene) => switch::to(&switch::Computer, scene, || true),
            None => vec![tf!("Die Szene „{name}“ gibt es nicht.", "There is no scene “{name}”.")],
        }
    };
    for problem in &problems {
        eprintln!("{problem}");
    }
    Some(if problems.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

struct Remote(&'static Shared);

#[zbus::interface(name = "io.github.dcbexter.SofaSwitch")]
impl Remote {
    fn show(&self) {
        self.0.show_window();
    }

    fn switch(&self, name: &str) -> bool {
        let scene = self.0.conf().scenes.iter().find(|scene| scene.name == name).cloned();
        let found = scene.is_some();
        if let Some(scene) = scene {
            self.0.switch(scene);
        }
        found
    }

    fn quit(&self) {
        std::process::exit(0)
    }
}

/// Ab jetzt antwortet das Programm auf die Aufrufe oben.
pub fn serve(shared: &'static Shared) {
    if let Ok(bus) = bus() {
        let _ = bus.object_server().at(PATH, Remote(shared));
    }
}
