//! Tastenkürzel unter Wayland. Dort vergibt sie der Desktop, das Programm schlägt nur welche vor und erfährt, wenn eines
//! gedrückt wurde (`GlobalShortcuts`, gibt es in KDE Plasma und in GNOME ab 48).
use super::{bus, keys};
use crate::scene::Scene;
use crate::text::tf;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use zbus::blocking::Proxy;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Answer = HashMap<String, OwnedValue>;

fn shortcuts() -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus().map_err(zbus::Error::Failure)?, PORTAL, PATH, SHORTCUTS)
}

pub fn is_there() -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| {
        // Der Desktop soll wissen, wem die Kürzel gehören. Muss vor allem anderen kommen, ältere kennen es nicht.
        let register = || -> zbus::Result<()> {
            let bus = bus().map_err(zbus::Error::Failure)?;
            let registry = Proxy::new(bus, PORTAL, PATH, "org.freedesktop.host.portal.Registry")?;
            registry.call("Register", &("sofaswitch", Options::new()))
        };
        let _ = register();
        shortcuts().and_then(|portal| portal.get_property::<u32>("version")).is_ok()
    })
}

/// Unter diesem Namen merkt sich der Desktop das Tastenkürzel einer Szene.
fn id(scene: &Scene) -> String {
    format!("scene-{}", scene.name)
}

/// Die Antwort auf eine Anfrage kommt als Signal, manchmal erst, wenn jemand einen Dialog beantwortet hat.
fn ask<B: serde::Serialize + DynamicType>(
    method: &str,
    body: impl FnOnce(Options<'static>) -> B,
) -> zbus::Result<Answer> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let bus = bus().map_err(zbus::Error::Failure)?;
    let token = format!("sofaswitch{}", COUNT.fetch_add(1, Relaxed));
    let sender = bus.unique_name().map(|name| name.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let path = format!("{PATH}/request/{sender}/{token}");
    let request = Proxy::new(bus, PORTAL, path, "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    let _: OwnedObjectPath = shortcuts()?.call(method, &body(Options::from([("handle_token", token.into())])))?;
    let answer = answers.next().ok_or(zbus::Error::Failure("keine Antwort".into()))?;
    let (code, results): (u32, Answer) = answer.body().deserialize()?;
    if code == 0 { Ok(results) } else { Err(zbus::Error::Failure(format!("abgelehnt ({code})"))) }
}

pub struct Session(OwnedObjectPath);

impl Session {
    fn open() -> zbus::Result<Self> {
        let answer = ask("CreateSession", |mut options| {
            options.insert("session_handle_token", "sofaswitch".into());
            (options,)
        })?;
        let handle = answer.get("session_handle").ok_or(zbus::Error::Failure("keine Sitzung".into()))?;
        // je nach Desktop ein Text oder ein Pfad
        let path = match &**handle {
            Value::ObjectPath(path) => path.to_string(),
            other => String::try_from(other.try_clone()?)?,
        };
        Ok(Session(ObjectPath::try_from(path)?.into()))
    }

    pub fn close(self) {
        let close = || -> zbus::Result<()> {
            let bus = bus().map_err(zbus::Error::Failure)?;
            Proxy::new(bus, PORTAL, self.0.clone(), "org.freedesktop.portal.Session")?.call("Close", &())
        };
        let _ = close();
    }
}

/// Meldet die Tastenkürzel an und gibt zurück, welche Szenen keines bekommen haben. Beim ersten Mal fragt der Desktop
/// nach.
pub fn register(scenes: &[Scene]) -> zbus::Result<(Option<Session>, Vec<usize>)> {
    let wanted: Vec<(usize, &Scene, String)> = scenes
        .iter()
        .enumerate()
        .filter_map(|(index, scene)| Some((index, scene, keys::trigger(scene.hotkey?)?)))
        .collect();
    if wanted.is_empty() {
        return Ok((None, Vec::new()));
    }
    let session = Session::open()?;
    let list: Vec<(String, Options)> = wanted
        .iter()
        .map(|(_, scene, trigger)| {
            let text = tf!("Szene „{}“", "Scene “{}”", scene.name);
            (id(scene), Options::from([("description", text.into()), ("preferred_trigger", trigger.as_str().into())]))
        })
        .collect();
    let path = session.0.clone();
    let answer = ask("BindShortcuts", |options| (path, list, "", options))?;
    let bound: Vec<(String, Answer)> = match answer.get("shortcuts") {
        Some(bound) => bound.try_clone()?.try_into()?,
        None => Vec::new(),
    };
    let missing = wanted.iter().filter(|(_, scene, _)| !bound.iter().any(|(name, _)| *name == id(scene)));
    let missing = missing.map(|(index, _, _)| *index).collect();
    Ok((Some(session), missing))
}

/// Kehrt erst zurück, wenn die Sitzung endet.
pub fn listen(pressed: impl Fn(&str)) -> zbus::Result<()> {
    for message in shortcuts()?.receive_signal("Activated")? {
        let body = message.body();
        let (_, id, _, _): (ObjectPath, &str, u64, HashMap<&str, Value>) = body.deserialize()?;
        pressed(id);
    }
    Ok(())
}

pub fn index_of(scenes: &[Scene], pressed: &str) -> Option<usize> {
    scenes.iter().position(|scene| id(scene) == pressed)
}
