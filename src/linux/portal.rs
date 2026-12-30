//! Tastenkürzel unter Wayland. Dort vergibt sie der Desktop, das Programm schlägt nur welche vor und erfährt, wenn eines
//! gedrückt wurde (`GlobalShortcuts`, gibt es in KDE Plasma und in GNOME ab 48).
use super::{bus, keys};
use crate::scene::Scene;
use crate::text::{t, tf};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::time::Duration;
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

/// So lange darf der Dialog des Desktops offen bleiben.
const ANSWERS: Duration = Duration::from_secs(300);

/// Unter diesem Namen merkt sich der Desktop das Tastenkürzel jeder Szene. Heißen mehrere gleich, bekommt nur die erste
/// den einfachen Namen, die anderen eine Nummer dazu.
fn ids(scenes: &[Scene]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for (at, scene) in scenes.iter().enumerate() {
        let plain = format!("scene-{}", scene.name);
        let is_first = !scenes[..at].iter().any(|other| other.name == scene.name);
        // eine andere Szene kann schon so heißen
        let is_used =
            |id: &String| all.contains(id) || scenes.iter().any(|other| *id == format!("scene-{}", other.name));
        let numbered = || (2..).map(|number| format!("{plain}-{number}")).find(|id| !is_used(id));
        let id = if is_first { None } else { numbered() };
        all.push(id.unwrap_or(plain));
    }
    all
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
    let (heard, is_heard) = channel();
    let _: OwnedObjectPath = shortcuts()?.call(method, &body(Options::from([("handle_token", token.into())])))?;
    std::thread::spawn(move || heard.send(answers.next()));
    let Ok(Some(answer)) = is_heard.recv_timeout(ANSWERS) else {
        let _: zbus::Result<()> = request.call("Close", &());
        return Err(zbus::Error::Failure(t("keine Antwort", "no answer").into()));
    };
    let (code, results): (u32, Answer) = answer.body().deserialize()?;
    if code == 0 { Ok(results) } else { Err(zbus::Error::Failure(tf!("abgelehnt ({code})", "rejected ({code})"))) }
}

pub struct Session(OwnedObjectPath);

impl Session {
    fn open() -> zbus::Result<Self> {
        let answer = ask("CreateSession", |mut options| {
            options.insert("session_handle_token", "sofaswitch".into());
            (options,)
        })?;
        let handle =
            answer.get("session_handle").ok_or(zbus::Error::Failure(t("keine Sitzung", "no session").into()))?;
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
    let ids = ids(scenes);
    let has_hotkey = |index: &usize| scenes[*index].hotkey.is_some();
    let trigger = |index: usize| Some((index, keys::trigger(scenes[index].hotkey?)?));
    let wanted: Vec<(usize, String)> = (0..scenes.len()).filter_map(trigger).collect();
    if wanted.is_empty() {
        // manche Taste kennt das Portal nicht
        return Ok((None, (0..scenes.len()).filter(has_hotkey).collect()));
    }
    let session = Session::open()?;
    let list: Vec<(String, Options)> = wanted
        .iter()
        .map(|(index, trigger)| {
            let text = tf!("Szene „{}“", "Scene “{}”", scenes[*index].name);
            (
                ids[*index].clone(),
                Options::from([("description", text.into()), ("preferred_trigger", trigger.as_str().into())]),
            )
        })
        .collect();
    let path = session.0.clone();
    let answer = ask("BindShortcuts", |options| (path, list, "", options))?;
    let bound: Vec<(String, Answer)> = match answer.get("shortcuts") {
        Some(bound) => bound.try_clone()?.try_into()?,
        None => Vec::new(),
    };
    let is_bound = |index: &usize| bound.iter().any(|(name, _)| *name == ids[*index]);
    let missing = (0..scenes.len()).filter(has_hotkey).filter(|index| !is_bound(index)).collect();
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

pub fn scene_of<'a>(scenes: &'a [Scene], pressed: &str) -> Option<&'a Scene> {
    ids(scenes).iter().position(|id| id == pressed).map(|index| &scenes[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_with_the_same_name_keep_their_own_hotkey() {
        let scenes = ["TV", "TV", "TV-2", "Desk", "TV"].map(|name| Scene { name: name.into(), ..Default::default() });
        assert_eq!(ids(&scenes), ["scene-TV", "scene-TV-3", "scene-TV-2", "scene-Desk", "scene-TV-4"]);
        assert!(std::ptr::eq(scene_of(&scenes, "scene-TV-3").unwrap(), &scenes[1]));
        assert!(scene_of(&scenes, "scene-Gone").is_none());
    }
}
