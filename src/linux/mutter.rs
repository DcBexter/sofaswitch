//! Die Monitore in GNOME und Cinnamon, über `DisplayConfig` ihrer Fensterverwaltung.
use super::bus;
use crate::layout::Monitor;
use crate::scene::{Area, Device};
use crate::text::tf;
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
    read.map_err(|error| {
        tf!("Die Monitore ließen sich nicht abfragen. ({error})", "The displays could not be read. ({error})")
    })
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

fn preferred(monitor: &Physical) -> Option<&Mode> {
    monitor.1.iter().find(|mode| is_set(&mode.6, "is-preferred")).or(monitor.1.first())
}

/// Der Modus, der dem gewünschten am nächsten kommt. Kennt der Monitor die Auflösung nicht mehr, sein liebster.
fn closest<'a>(monitor: &'a Physical, wanted: &Monitor) -> Option<&'a Mode> {
    let far = |mode: &&Mode| (mode.3 * 1000.0 - f64::from(wanted.rate)).abs();
    let same_size = monitor.1.iter().filter(|mode| (mode.1 as u32, mode.2 as u32) == (wanted.width, wanted.height));
    same_size.min_by(|a, b| far(a).total_cmp(&far(b))).or_else(|| preferred(monitor))
}

fn id((connector, vendor, product, serial): &Spec) -> String {
    [connector, vendor, product, serial].map(String::as_str).join(":")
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
    let look = |monitor: &Physical, mode: &Mode, scale: f64, turned: u32| {
        let shown = if is_physical { 1.0 } else { scale };
        let size = [mode.1, mode.2].map(|side| (f64::from(side) / shown).round() as i32);
        let [right, bottom] = if turned % 2 == 1 { [size[1], size[0]] } else { size };
        Monitor {
            device: Device { id: id(&monitor.0), name: name(monitor) },
            port: monitor.0.0.clone(),
            area: Area { left: 0, top: 0, right, bottom },
            width: mode.1 as u32,
            height: mode.2 as u32,
            rate: (mode.3 * 1000.0).round() as u32,
            turned,
            scale,
            ..Default::default()
        }
    };
    let mut all = Vec::new();
    for (x, y, scale, turned, main, specs, _) in logical {
        // gespiegelte Monitore teilen sich eine Fläche, für Szenen zählt der erste
        let monitor = specs.first().and_then(|spec| physical.iter().find(|monitor| monitor.0 == *spec));
        if let Some((monitor, mode)) = monitor.and_then(|monitor| Some((monitor, current(monitor)?))) {
            let found = look(monitor, mode, *scale, *turned);
            all.push(Monitor { on: true, main: *main, area: found.area.shifted(*x, *y), ..found });
        }
    }
    let is_off = |monitor: &&Physical| !logical.iter().any(|logical| logical.5.contains(&monitor.0));
    let off = physical.iter().filter(is_off).filter_map(|monitor| Some((monitor, preferred(monitor)?)));
    all.extend(off.map(|(monitor, mode)| look(monitor, mode, mode.4, 0)));
    all
}

pub fn monitors(service: &Service) -> Result<Vec<Monitor>, String> {
    let mut all = list(&state(service)?);
    // GNOME 50 nennt jeden Monitor Hauptmonitor. Xwayland weiß es richtig, mit denselben Namen für die Anschlüsse.
    if all.iter().filter(|monitor| monitor.main).count() > 1
        && let Some(main) = super::x11::monitors()?.into_iter().find(|monitor| monitor.main)
    {
        all.iter_mut().for_each(|monitor| monitor.main = monitor.port == main.port);
    }
    Ok(all)
}

type NewMonitor<'a> = (&'a str, &'a str, HashMap<&'a str, Value<'a>>);
type NewLogical<'a> = (i32, i32, f64, u32, bool, Vec<NewMonitor<'a>>);

/// Ein Eintrag für jeden Monitor, der an sein soll. Wer schon richtig läuft, behält sein Bild und die, die es spiegeln.
fn arranged<'a>((_, physical, logical, _): &'a State, wanted: &[Monitor]) -> Vec<NewLogical<'a>> {
    let settings = |monitor: &'a Physical, mode: &'a Mode| -> NewMonitor<'a> {
        // sonst schaltete der Wechsel etwa HDR ab
        let keep = [("color-mode", "color-mode"), ("rgb-range", "rgb-range")];
        let mut props: HashMap<&str, Value> =
            keep.into_iter().filter_map(|(from, to)| Some((to, Value::from(number(&monitor.2, from)?)))).collect();
        if let Some(value) = monitor.2.get("is-underscanning").and_then(|value| bool::try_from(value).ok()) {
            props.insert("underscanning", Value::from(value));
        }
        (&monitor.0.0, &mode.0, props)
    };
    let one = |wanted: &Monitor| -> Option<NewLogical<'a>> {
        let own = physical.iter().find(|monitor| monitor.0.0 == wanted.port)?;
        let now = logical.iter().find(|logical| logical.5.first() == Some(&own.0));
        let mode = closest(own, wanted)?;
        let keeps = now.is_some() && current(own).is_some_and(|now| now.0 == mode.0);
        let specs = if keeps { now?.5.as_slice() } else { std::slice::from_ref(&own.0) };
        let monitors = specs.iter().filter_map(|spec| {
            let monitor = physical.iter().find(|monitor| monitor.0 == *spec)?;
            Some(settings(monitor, if monitor.0 == own.0 { mode } else { current(monitor)? }))
        });
        // GNOME nimmt nur Skalierungen, die es selbst vorschlägt
        let far = |scale: &&f64| (**scale - wanted.scale).abs();
        let scale = mode.5.iter().min_by(|a, b| far(a).total_cmp(&far(b))).copied().unwrap_or(mode.4);
        Some((wanted.area.left, wanted.area.top, scale, wanted.turned, wanted.main, monitors.collect()))
    };
    wanted.iter().filter(|monitor| monitor.on).filter_map(one).collect()
}

pub fn apply(service: &Service, wanted: &[Monitor]) -> Result<(), String> {
    let state = state(service)?;
    let mut props: HashMap<&str, Value> = HashMap::new();
    if is_set(&state.3, "supports-changing-layout-mode")
        && let Some(mode) = number(&state.3, "layout-mode")
    {
        props.insert("layout-mode", Value::from(mode));
    }
    let wanted = (state.0, TEMPORARY, arranged(&state, wanted), props);
    let done: zbus::Result<()> = proxy(service)?.call("ApplyMonitorsConfig", &wanted);
    done.map_err(|error| {
        tf!(
            "Der Desktop hat die Anordnung der Monitore abgelehnt. ({error})",
            "The desktop rejected the arrangement of the displays. ({error})"
        )
    })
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
        let mut wanted = list(&state);
        wanted.iter_mut().for_each(|monitor| monitor.main = monitor.port == "HDMI-1");
        let new = arranged(&state, &wanted);
        assert_eq!((new[0].4, new[1].4), (false, true));
        assert_eq!((new[1].0, new[1].2, new[1].5[0].1), (1440, 2.0, "c"));
        assert_eq!(new[0].5[0].2.get("color-mode"), Some(&Value::from(1u32)));
    }

    #[test]
    fn a_monitor_goes_off_and_on_again() {
        let mut state = example();
        let both = list(&state);
        let mut only_pc = both.clone();
        only_pc[1].on = false;
        assert_eq!(arranged(&state, &only_pc).len(), 1);
        // aus steht er in keinem Eintrag mehr, aber noch in der Liste
        state.2.pop();
        state.1[1].1[1].6 = Props::new();
        let now = list(&state);
        assert_eq!((now.len(), now[1].on, now[1].port.as_str()), (2, false, "HDMI-1"));
        let new = arranged(&state, &both);
        assert_eq!((new[1].0, new[1].2, new[1].5[0].1), (1440, 2.0, "c"));
    }
}
