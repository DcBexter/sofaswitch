//! KDE Plasma: der Hauptmonitor über `kscreen-doctor`, die Fenster unter Wayland über ein Skript für KWin.
use super::display::Monitor;
use super::{bus, edid, output_of};
use crate::scene::{Area, Device};
use serde_json::Value;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use zbus::blocking::Proxy;

const DOCTOR: &str = "kscreen-doctor";

fn whole(value: &Value) -> i32 {
    value.as_f64().unwrap_or_default().round() as i32
}

/// Der mit der kleinsten Rangfolge ist der Hauptmonitor, 0 heißt aus.
fn list(text: &str, edid_of: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Vec<Monitor>> {
    let all: Value = serde_json::from_str(text).ok()?;
    let outputs: Vec<&Value> = all["outputs"]
        .as_array()?
        .iter()
        .filter(|output| output["enabled"] == true && output["connected"] == true)
        .collect();
    let rank = |output: &Value| output["priority"].as_u64().filter(|rank| *rank > 0).unwrap_or(u64::MAX);
    let first = outputs.iter().map(|output| rank(output)).min()?;
    let monitor = |output: &&Value| -> Option<Monitor> {
        let connector = output["name"].as_str()?;
        let edid = edid_of(connector);
        let id = edid.as_deref().and_then(edid::id).unwrap_or_default();
        let (left, top) = (whole(&output["pos"]["x"]), whole(&output["pos"]["y"]));
        let scale = output["scale"].as_f64().filter(|scale| *scale > 0.0).unwrap_or(1.0);
        let side = |name: &str| (output["size"][name].as_f64().unwrap_or_default() / scale).round() as i32;
        Some(Monitor {
            device: Device { id: format!("{connector}:{id}"), name: edid::name_or(edid.as_deref(), connector) },
            connector: connector.into(),
            area: Area { left, top, right: left + side("width"), bottom: top + side("height") },
            main: rank(output) == first,
        })
    };
    Some(outputs.iter().filter_map(monitor).collect())
}

pub fn monitors() -> Result<Vec<Monitor>, String> {
    let text = output_of(DOCTOR, &["-j"])?;
    // davor stehen manchmal Meldungen
    let json = text.find('{').map_or("", |start| &text[start..]);
    list(json, edid::read).ok_or_else(|| "Die Monitore ließen sich nicht abfragen.".into())
}

pub fn make_main(connector: &str) -> Result<(), String> {
    output_of(DOCTOR, &[&format!("output.{connector}.priority.1")]).map(|_| ())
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

/// Schickt alle Fenster eines Monitors auf einen anderen. KWin behält dabei Größe und Zustand.
pub fn move_windows(from: Area, to: Area) -> Result<(), String> {
    const NAME: &str = "szenenwechsel";
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, Into::into);
    let file = folder.join(format!("szenenwechsel-{}.js", std::process::id()));
    std::fs::write(&file, script(from, to)).map_err(|error| error.to_string())?;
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
    done.map_err(|error| format!("Die Fenster ließen sich nicht verschieben. ({error})"))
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
        pointer.authenticate("Szenenwechsel".into(), "Mauszeiger auf den neuen Hauptmonitor setzen".into());
        pointer.pointer_motion_absolute(x.into(), y.into());
        // wartet, bis KWin damit fertig ist
        let _ = queue.roundtrip(&mut Ignore);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_in_rank_is_the_main_monitor() {
        let text = r#"{"outputs": [
            {"name": "DP-1", "enabled": true, "connected": true, "priority": 2, "scale": 1,
             "pos": {"x": 0, "y": 0}, "size": {"width": 2560, "height": 1440}},
            {"name": "HDMI-A-1", "enabled": true, "connected": true, "priority": 1, "scale": 2,
             "pos": {"x": 2560, "y": 0}, "size": {"width": 3840, "height": 2160}},
            {"name": "DP-2", "enabled": false, "connected": true, "priority": 0}]}"#;
        let all = list(text, |_| None).unwrap();
        assert_eq!(all.iter().map(|monitor| monitor.main).collect::<Vec<_>>(), [false, true]);
        assert_eq!(all[1].area, Area { left: 2560, top: 0, right: 4480, bottom: 1080 });
        assert_eq!(all[1].device, Device { id: "HDMI-A-1:".into(), name: "HDMI-A-1".into() });
        assert!(list("nichts", |_| None).is_none());
    }
}
