//! Der Hauptmonitor in GNOME und Cinnamon, über `DisplayConfig` ihrer Fensterverwaltung.
use super::bus;
use super::display::Monitor;
use crate::scene::{Area, Device};
use std::collections::HashMap;
use zbus::blocking::Proxy;
use zbus::zvariant::{OwnedValue, Value};

pub struct Service {
    pub name: &'static str,
    path: &'static str,
}

pub const GNOME: Service = Service { name: "org.gnome.Mutter.DisplayConfig", path: "/org/gnome/Mutter/DisplayConfig" };
pub const CINNAMON: Service =
    Service { name: "org.cinnamon.Muffin.DisplayConfig", path: "/org/cinnamon/Muffin/DisplayConfig" };

type Props = HashMap<String, OwnedValue>;
/// Anschluss, Hersteller, Modell, Seriennummer
type Spec = (String, String, String, String);
/// Kennung, Breite, Höhe, Bildrate, bevorzugte Skalierung, mögliche Skalierungen, Eigenschaften
type Mode = (String, i32, i32, f64, f64, Vec<f64>, Props);
type Physical = (Spec, Vec<Mode>, Props);
/// x, y, Skalierung, Drehung, Hauptmonitor, Monitore darin, Eigenschaften
type Logical = (i32, i32, f64, u32, bool, Vec<Spec>, Props);
type State = (u32, Vec<Physical>, Vec<Logical>, Props);

/// ohne Rückfrage, gilt bis zum Abmelden
const TEMPORARY: u32 = 1;
/// Flächen zählen in echten Bildpunkten statt in skalierten
const PHYSICAL: u32 = 2;

fn proxy(service: &Service) -> Result<Proxy<'static>, String> {
    Proxy::new(bus()?, service.name, service.path, service.name).map_err(|error| error.to_string())
}

fn state(service: &Service) -> Result<State, String> {
    let read = proxy(service)?.call("GetCurrentState", &());
    read.map_err(|error| format!("Die Monitore ließen sich nicht abfragen. ({error})"))
}

fn is_set(props: &Props, name: &str) -> bool {
    props.get(name).is_some_and(|value| bool::try_from(value).unwrap_or(false))
}

fn number(props: &Props, name: &str) -> Option<u32> {
    props.get(name).and_then(|value| u32::try_from(value).ok())
}

fn current(monitor: &Physical) -> Option<&Mode> {
    monitor.1.iter().find(|mode| is_set(&mode.6, "is-current"))
}

fn name((spec, _, props): &Physical) -> String {
    let (connector, _, product, _) = spec;
    if is_set(props, "is-builtin") {
        return "Eingebauter Bildschirm".into();
    }
    // ohne Namen steht dort die Nummer des Modells oder „unknown“
    if !product.is_empty() && !product.starts_with("0x") && product != "unknown" {
        return product.clone();
    }
    let shown = props.get("display-name").and_then(|name| String::try_from(name.clone()).ok());
    shown.filter(|name| !name.is_empty()).unwrap_or_else(|| connector.clone())
}

fn list((_, physical, logical, props): &State) -> Vec<Monitor> {
    let is_physical = number(props, "layout-mode") == Some(PHYSICAL);
    let mut all = Vec::new();
    for (x, y, scale, turned, main, specs, _) in logical {
        // gespiegelte Monitore teilen sich eine Fläche, für Szenen zählt der erste
        let Some(monitor) = specs.first().and_then(|spec| physical.iter().find(|monitor| monitor.0 == *spec)) else {
            continue;
        };
        let Some(mode) = current(monitor) else { continue };
        let scale = if is_physical { 1.0 } else { *scale };
        let size = [mode.1, mode.2].map(|side| (f64::from(side) / scale).round() as i32);
        let [width, height] = if turned % 2 == 1 { [size[1], size[0]] } else { size };
        let (connector, vendor, product, serial) = &monitor.0;
        all.push(Monitor {
            device: Device {
                id: [connector, vendor, product, serial].map(String::as_str).join(":"),
                name: name(monitor),
            },
            connector: connector.clone(),
            area: Area { left: *x, top: *y, right: x + width, bottom: y + height },
            main: *main,
        });
    }
    all
}

pub fn monitors(service: &Service) -> Result<Vec<Monitor>, String> {
    let mut all = list(&state(service)?);
    // GNOME 50 nennt jeden Monitor Hauptmonitor. Xwayland weiß es richtig, mit denselben Namen für die Anschlüsse.
    if all.iter().filter(|monitor| monitor.main).count() > 1
        && let Some(main) = super::x11::monitors()?.into_iter().find(Monitor::is_main)
    {
        all.iter_mut().for_each(|monitor| monitor.main = monitor.connector == main.connector);
    }
    Ok(all)
}

type NewMonitor<'a> = (&'a str, &'a str, HashMap<&'a str, Value<'a>>);
type NewLogical<'a> = (i32, i32, f64, u32, bool, Vec<NewMonitor<'a>>);

/// Alles bleibt, nur der Hauptmonitor wechselt.
fn with_main<'a>((_, physical, logical, _): &'a State, main: &str) -> Vec<NewLogical<'a>> {
    let again = |spec: &Spec| -> Option<NewMonitor<'a>> {
        let monitor = physical.iter().find(|monitor| monitor.0 == *spec)?;
        // sonst schaltete der Wechsel etwa HDR ab
        let keep = [("color-mode", "color-mode"), ("rgb-range", "rgb-range")];
        let mut props: HashMap<&str, Value> =
            keep.into_iter().filter_map(|(from, to)| Some((to, Value::from(number(&monitor.2, from)?)))).collect();
        if let Some(value) = monitor.2.get("is-underscanning").and_then(|value| bool::try_from(value).ok()) {
            props.insert("underscanning", Value::from(value));
        }
        Some((&monitor.0.0, &current(monitor)?.0, props))
    };
    let shows = |specs: &[Spec]| specs.iter().any(|spec| spec.0 == main);
    logical
        .iter()
        .map(|(x, y, scale, turned, _, specs, _)| {
            (*x, *y, *scale, *turned, shows(specs), specs.iter().filter_map(again).collect())
        })
        .collect()
}

pub fn make_main(service: &Service, connector: &str) -> Result<(), String> {
    let state = state(service)?;
    let mut props: HashMap<&str, Value> = HashMap::new();
    if is_set(&state.3, "supports-changing-layout-mode")
        && let Some(mode) = number(&state.3, "layout-mode")
    {
        props.insert("layout-mode", Value::from(mode));
    }
    let wanted = (state.0, TEMPORARY, with_main(&state, connector), props);
    let done: zbus::Result<()> = proxy(service)?.call("ApplyMonitorsConfig", &wanted);
    done.map_err(|error| format!("Der Desktop hat den neuen Hauptmonitor abgelehnt. ({error})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(all: &[(&str, Value)]) -> Props {
        all.iter().map(|(name, value)| ((*name).into(), value.try_to_owned().unwrap())).collect()
    }

    fn example() -> State {
        let spec =
            |connector: &str, product: &str| -> Spec { (connector.into(), "GSM".into(), product.into(), "1".into()) };
        let mode = |id: &str, width, height, now: bool| -> Mode {
            (id.into(), width, height, 60.0, 1.0, vec![1.0, 2.0], props(&[("is-current", now.into())]))
        };
        let (pc, tv) = (spec("DP-1", "LG ULTRAGEAR"), spec("HDMI-1", "0x0001"));
        let physical = vec![
            (pc.clone(), vec![mode("a", 2560, 1440, true)], props(&[("color-mode", 1u32.into())])),
            (
                tv.clone(),
                vec![mode("b", 1920, 1080, false), mode("c", 3840, 2160, true)],
                props(&[("display-name", "LG 65\"".into())]),
            ),
        ];
        let logical =
            vec![(0, 0, 1.0, 1, true, vec![pc], Props::new()), (1440, 0, 2.0, 0, false, vec![tv], Props::new())];
        (7, physical, logical, props(&[("layout-mode", 1u32.into())]))
    }

    #[test]
    fn monitors_with_name_and_place() {
        let all = list(&example());
        assert_eq!((all[0].device.name.as_str(), all[1].device.name.as_str()), ("LG ULTRAGEAR", "LG 65\""));
        // gedreht und skaliert
        assert_eq!(all[0].area, Area { left: 0, top: 0, right: 1440, bottom: 2560 });
        assert_eq!(all[1].area, Area { left: 1440, top: 0, right: 3360, bottom: 1080 });
        assert_eq!((all[0].main, all[1].main), (true, false));
    }

    #[test]
    fn only_the_main_monitor_changes() {
        let state = example();
        let new = with_main(&state, "HDMI-1");
        assert_eq!((new[0].4, new[1].4), (false, true));
        assert_eq!((new[1].0, new[1].2, new[1].5[0].1), (1440, 2.0, "c"));
        assert_eq!(new[0].5[0].2.get("color-mode"), Some(&Value::from(1u32)));
    }
}
