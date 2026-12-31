//! KDE Plasma: die Monitore über `kscreen-doctor`, die Fenster unter Wayland über ein Skript für KWin.
use super::{bus, edid, output_of, switch_with};
use crate::layout::Monitor;
use crate::scene::{Area, Device};
use crate::text::{t, tf};
use serde_json::Value;
use std::ffi::OsString;
use std::path::PathBuf;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use zbus::blocking::Proxy;

const DOCTOR: &str = "kscreen-doctor";

fn whole(value: &Value) -> i32 {
    value.as_f64().unwrap_or_default().round() as i32
}

/// Drehungen, wie `kscreen-doctor` sie nennt: die Zahl in seiner Antwort und das Wort in seinen Befehlen. Der Platz in
/// der Liste zählt Vierteldrehungen.
const TURNS: [(u64, &str); 4] = [(1, "none"), (2, "left"), (4, "inverted"), (8, "right")];

/// Der mit der kleinsten Rangfolge ist der Hauptmonitor, 0 heißt aus.
fn list(text: &str, edid_of: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Vec<Monitor>> {
    let all: Value = serde_json::from_str(text).ok()?;
    let outputs: Vec<&Value> = all["outputs"].as_array()?.iter().filter(|output| output["connected"] == true).collect();
    let is_on = |output: &Value| output["enabled"] == true;
    let rank = |output: &Value| output["priority"].as_u64().filter(|rank| *rank > 0).unwrap_or(u64::MAX);
    let first = outputs.iter().filter(|output| is_on(output)).map(|output| rank(output)).min()?;
    let monitor = |output: &&Value| -> Option<Monitor> {
        let connector = output["name"].as_str()?;
        let edid = edid_of(connector);
        let id = edid.as_deref().and_then(edid::id).unwrap_or_default();
        let (left, top) = (whole(&output["pos"]["x"]), whole(&output["pos"]["y"]));
        let scale = output["scale"].as_f64().filter(|scale| *scale > 0.0).unwrap_or(1.0);
        let turned = TURNS.iter().position(|turn| Some(turn.0) == output["rotation"].as_u64()).unwrap_or(0);
        let modes = output["modes"].as_array().map(Vec::as_slice).unwrap_or_default();
        let mode = |id: &Value| modes.iter().find(|mode| mode["id"] == *id && !id.is_null());
        let mode = mode(&output["currentModeId"]).or_else(|| mode(&output["preferredModes"][0])).or(modes.first());
        let size = mode.map_or(&output["size"], |mode| &mode["size"]);
        let [width, height] = ["width", "height"].map(|side| whole(&size[side]));
        let shown = [width, height].map(|side| (f64::from(side) / scale).round() as i32);
        let [across, down] = if turned % 2 == 1 { [shown[1], shown[0]] } else { shown };
        Some(Monitor {
            device: Device { id: format!("{connector}:{id}"), name: edid::name_or(edid.as_deref(), connector) },
            port: connector.into(),
            on: is_on(output),
            main: is_on(output) && rank(output) == first,
            area: Area { left, top, right: left + across, bottom: top + down },
            width: width as u32,
            height: height as u32,
            rate: mode.map_or(60_000, |mode| whole_rate(&mode["refreshRate"])),
            turned: turned as u32,
            scale,
        })
    };
    Some(outputs.iter().filter_map(monitor).collect())
}

fn whole_rate(value: &Value) -> u32 {
    (value.as_f64().unwrap_or_default() * 1000.0).round() as u32
}

pub fn monitors() -> Result<Vec<Monitor>, String> {
    let text = output_of(DOCTOR, &["-j"])?;
    // davor stehen manchmal Meldungen
    let json = text.find('{').map_or("", |start| &text[start..]);
    list(json, edid::read)
        .ok_or_else(|| t("Die Monitore ließen sich nicht abfragen.", "The displays could not be read.").into())
}

/// Die Befehle für `kscreen-doctor`. Wer schon richtig läuft, bekommt nur seinen Platz genannt.
fn orders(now: &[Monitor], wanted: &[Monitor]) -> Vec<String> {
    let mut all = Vec::new();
    // Rang 1 ist der Hauptmonitor
    let mut next = 2;
    for (now, wanted) in now.iter().zip(wanted) {
        let mut add = |what: String| all.push(format!("output.{}.{what}", wanted.port));
        if !wanted.on {
            if now.on {
                add("disable".into());
            }
            continue;
        }
        if !now.on {
            add("enable".into());
        }
        if !now.on || !now.shows_like(wanted) {
            add(format!("mode.{}x{}@{:.0}", wanted.width, wanted.height, f64::from(wanted.rate) / 1000.0));
            add(format!("scale.{}", wanted.scale));
            add(format!("rotation.{}", TURNS[wanted.turned as usize % TURNS.len()].1));
        }
        if !now.on || now.area != wanted.area {
            add(format!("position.{},{}", wanted.area.left, wanted.area.top));
        }
        add(format!("priority.{}", if wanted.main { 1 } else { next }));
        next += u32::from(!wanted.main);
    }
    all
}

pub fn apply(now: &[Monitor], wanted: &[Monitor]) -> Result<(), String> {
    switch_with(DOCTOR, &orders(now, wanted))
}

/// Läuft in KWin. Plasma 5 nennt manches anders und zählt Monitore nur, deshalb zählt ihre Fläche.
fn script(from: Area, to: Area) -> String {
    let corner = |area: Area| format!("{{x: {}, y: {}}}", area.left, area.top);
    format!(
        "const from = {}, to = {};
const is = (area, corner) => Math.round(area.x) === corner.x && Math.round(area.y) === corner.y;
if (workspace.windowList) {{
    const target = workspace.screens.find(screen => is(screen.geometry, to));
    for (const window of workspace.windowList()) {{
        if (target && (window.normalWindow || window.dialog) && window.output && is(window.output.geometry, from))
            workspace.sendClientToScreen(window, target);
    }}
}} else {{
    const areas = [];
    for (let i = 0; i < workspace.numScreens; i++) areas.push(workspace.clientArea(KWin.ScreenArea, i, workspace.currentDesktop));
    const target = areas.findIndex(area => is(area, to));
    for (const window of workspace.clientList()) {{
        if (target >= 0 && (window.normalWindow || window.dialog) && is(areas[window.screen], from))
            workspace.sendClientToScreen(window, target);
    }}
}}
",
        corner(from),
        corner(to)
    )
}

/// Aus `XDG_RUNTIME_DIR`, dem Ordner der Sitzung
fn private_folder(named: Option<OsString>) -> Option<PathBuf> {
    named.map(PathBuf::from).filter(|folder| folder.is_absolute())
}

/// Schickt alle Fenster eines Monitors auf einen anderen. KWin behält dabei Größe und Zustand.
pub fn move_windows(from: Area, to: Area) -> Result<(), String> {
    const NAME: &str = "sofaswitch";
    let failed = |error: String| {
        tf!("Die Fenster ließen sich nicht verschieben. ({error})", "The windows could not be moved. ({error})")
    };
    let folder = private_folder(std::env::var_os("XDG_RUNTIME_DIR")).ok_or_else(|| failed("XDG_RUNTIME_DIR".into()))?;
    let file = folder.join(format!("sofaswitch-{}.js", std::process::id()));
    std::fs::write(&file, script(from, to)).map_err(|error| failed(error.to_string()))?;
    let run = || -> zbus::Result<()> {
        let bus = bus().map_err(zbus::Error::Failure)?;
        let scripting = Proxy::new(bus, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting")?;
        let _: bool = scripting.call("unloadScript", &(NAME,))?;
        let id: i32 = scripting.call("loadScript", &(file.to_string_lossy().as_ref(), NAME))?;
        // Plasma 6 und davor Plasma 5
        let started = [format!("/Scripting/Script{id}"), format!("/{id}")].iter().any(|path| {
            Proxy::new(bus, "org.kde.KWin", path.as_str(), "org.kde.kwin.Script")
                .and_then(|script| script.call::<_, _, ()>("run", &()))
                .is_ok()
        });
        let _: bool = scripting.call("unloadScript", &(NAME,))?;
        if started { Ok(()) } else { Err(zbus::Error::Failure("run".into())) }
    };
    let done = run();
    let _ = std::fs::remove_file(&file);
    done.map_err(|error| failed(error.to_string()))
}

/// Nimmt die Antworten des Desktops entgegen, auf die es hier nicht ankommt.
struct Ignore;

impl Dispatch<WlRegistry, GlobalListContents> for Ignore {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Ignore: ignore OrgKdeKwinFakeInput);

type Pointer = (Connection, wayland_client::EventQueue<Ignore>, OrgKdeKwinFakeInput);

/// KWin bietet das nur Programmen an, deren installierter Starter danach fragt (`X-KDE-Wayland-Interfaces`).
fn pointer() -> Option<Pointer> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, queue) = registry_queue_init::<Ignore>(&connection).ok()?;
    let pointer = globals.bind(&queue.handle(), 3..=4, ()).ok()?;
    Some((connection, queue, pointer))
}

pub fn can_move_pointer() -> bool {
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CAN.get_or_init(|| pointer().is_some())
}

pub fn move_pointer((x, y): (i32, i32)) {
    if let Some((_connection, mut queue, pointer)) = pointer() {
        pointer.authenticate(
            "SofaSwitch".into(),
            t("Mauszeiger auf den neuen Hauptmonitor setzen", "Move the mouse pointer to the new main display").into(),
        );
        pointer.pointer_motion_absolute(x.into(), y.into());
        // wartet, bis KWin damit fertig ist
        let _ = queue.roundtrip(&mut Ignore);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nur ein vollständiger Pfad zählt.
    #[test]
    fn only_a_whole_path_is_a_private_folder() {
        assert_eq!(private_folder(Some("/run/user/1000".into())), Some("/run/user/1000".into()));
        for none in [None, Some("".into()), Some("run".into())] {
            assert_eq!(private_folder(none), None);
        }
    }

    #[test]
    fn the_first_in_rank_is_the_main_monitor() {
        let text = r#"{"outputs": [
            {"name": "DP-1", "enabled": true, "connected": true, "priority": 2, "scale": 1,
             "pos": {"x": 0, "y": 0}, "size": {"width": 2560, "height": 1440}},
            {"name": "HDMI-A-1", "enabled": true, "connected": true, "priority": 1, "scale": 2,
             "pos": {"x": 2560, "y": 0}, "size": {"width": 3840, "height": 2160}},
            {"name": "DP-2", "enabled": false, "connected": true, "priority": 0, "scale": 1, "preferredModes": ["7"],
             "modes": [{"id": "3", "size": {"width": 640, "height": 480}, "refreshRate": 60},
                       {"id": "7", "size": {"width": 1920, "height": 1080}, "refreshRate": 59.94}]}]}"#;
        let all = list(text, |_| None).unwrap();
        assert_eq!(all.iter().map(|monitor| monitor.main).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!((all[2].on, all[2].width, all[2].rate), (false, 1920, 59_940));
        assert_eq!(all[1].area, Area { left: 2560, top: 0, right: 4480, bottom: 1080 });
        assert_eq!(all[1].device, Device { id: "HDMI-A-1:".into(), name: "HDMI-A-1".into() });
        assert!(list("nichts", |_| None).is_none());

        // nur noch der zweite, dann alle
        let mut wanted = all.clone();
        (wanted[0].on, wanted[1].area) = (false, all[1].area.shifted(-2560, 0));
        let only = ["output.DP-1.disable", "output.HDMI-A-1.position.0,0", "output.HDMI-A-1.priority.1"];
        assert_eq!(orders(&all, &wanted), only);
        wanted = all.clone();
        (wanted[2].on, wanted[2].area) = (true, wanted[2].area.shifted(4480, 0));
        let more = ["enable", "mode.1920x1080@60", "scale.1", "rotation.none", "position.4480,0", "priority.3"];
        assert_eq!(orders(&all, &wanted)[2..], more.map(|what| format!("output.DP-2.{what}")));
    }
}
