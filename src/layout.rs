//! Welche Monitore an sind und wie sie zueinander liegen. Rechnet nur, umschalten muss `system::display`.
use crate::scene::{Area, Device, Scene};
use crate::text::t;
use serde::{Deserialize, Serialize};

/// Ein angeschlossener Monitor, auch einer, der aus ist.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monitor {
    pub device: Device,
    /// wie das System den Anschluss nennt, gilt nur bis zum nächsten Umschalten
    #[serde(skip)]
    pub port: String,
    pub on: bool,
    pub main: bool,
    /// Fläche auf dem Desktop. Ist er aus, zählt nur die Größe.
    pub area: Area,
    /// Auflösung
    pub width: u32,
    pub height: u32,
    /// Bilder je tausend Sekunden
    pub rate: u32,
    /// Drehung, so gezählt wie im System; ungerade heißt hochkant
    pub turned: u32,
    pub scale: f64,
}

impl Monitor {
    /// Zeigt er dasselbe Bild, wenn auch vielleicht an anderer Stelle?
    pub fn shows_like(&self, other: &Monitor) -> bool {
        let mode = |m: &Monitor| (m.width, m.height, m.turned);
        // dieselbe Bildrate steht je nach Quelle mit 59,94 oder 60 da
        mode(self) == mode(other) && self.rate.abs_diff(other.rate) < 500 && (self.scale - other.scale).abs() < 0.01
    }
}

pub fn devices(all: &[Monitor]) -> Vec<Device> {
    all.iter().map(|monitor| monitor.device.clone()).collect()
}

const BUILT_IN: (&str, &str) = ("Eingebauter Bildschirm", "Built-in display");

/// Eingebaute Bildschirme haben oft keinen Namen.
pub fn built_in() -> String {
    t(BUILT_IN.0, BUILT_IN.1).into()
}

/// Szenen behalten den Namen in der Sprache, in der sie entstanden.
pub fn is_same_name(one: &str, other: &str) -> bool {
    let is_built_in = |name| name == BUILT_IN.0 || name == BUILT_IN.1;
    one == other || is_built_in(one) && is_built_in(other)
}

/// Welcher Monitor von `now` zu welchem der Szene gehört. Zuerst zählt die Kennung. Erst was dann übrig ist, findet sich
/// über den Namen, und nur, wenn auf beiden Seiten genau einer so heißt: Von zwei gleichen soll nicht der falsche ausgehen.
fn matched(wanted: &[Monitor], now: &[Monitor]) -> Vec<Option<usize>> {
    let mut found: Vec<_> =
        wanted.iter().map(|wanted| now.iter().position(|monitor| monitor.device.id == wanted.device.id)).collect();
    let by_id = found.clone();
    for (at, monitor) in wanted.iter().enumerate().filter(|(at, _)| by_id[*at].is_none()) {
        let is_it = |other: &Monitor| is_same_name(&other.device.name, &monitor.device.name);
        let mut left = (0..now.len()).filter(|at| !by_id.contains(&Some(*at)) && is_it(&now[*at]));
        let is_only = (0..wanted.len()).filter(|at| by_id[*at].is_none() && is_it(&wanted[*at])).count() == 1;
        found[at] = left.next().filter(|_| is_only && left.next().is_none());
    }
    found
}

/// Was eine Szene aus den Monitoren macht.
#[derive(Debug, PartialEq)]
pub struct Plan {
    /// dieselben Monitore in derselben Reihenfolge wie vorher
    pub monitors: Vec<Monitor>,
    /// sollten an sein, sind aber nicht da
    pub missing: Vec<String>,
}

/// None, wenn der gewünschte Hauptmonitor fehlt oder kein Monitor übrig bliebe: Dann soll sich nichts ändern.
pub fn plan(now: &[Monitor], scene: &Scene) -> Option<Plan> {
    let mut all = now.to_vec();
    let mut missing = Vec::new();
    let mut main = None;
    let matched = matched(&scene.layout, now);
    for (wanted, at) in scene.layout.iter().zip(&matched) {
        let Some(at) = *at else {
            missing.extend(wanted.on.then(|| wanted.device.name.clone()));
            continue;
        };
        if wanted.main && wanted.on {
            main = Some(at);
        }
        let (device, port) = (now[at].device.clone(), now[at].port.clone());
        // für einen, der aus bleibt, gibt es nichts einzustellen
        all[at] = if wanted.on && wanted.area.width() > 0 && wanted.area.height() > 0 {
            Monitor { device, port, ..wanted.clone() }
        } else {
            // auch für einen, dessen Platz in den Einstellungen beschädigt ist
            Monitor { on: wanted.on, ..now[at].clone() }
        };
    }
    if let Some(wanted) = &scene.monitor {
        main = Some(match scene.layout.iter().position(|monitor| monitor.device.id == wanted.id) {
            Some(at) => matched[at]?,
            None => {
                let devices = devices(now);
                let found = wanted.find(&devices)?;
                devices.iter().position(|device| device == found)?
            }
        });
    }
    let main = main
        .or_else(|| all.iter().position(|monitor| monitor.main && monitor.on))
        .or_else(|| all.iter().position(|monitor| monitor.on))?;
    all[main].on = true;
    for (at, monitor) in all.iter_mut().enumerate() {
        monitor.main = at == main;
    }
    tidy(&mut all);
    Some(Plan { monitors: all, missing })
}

/// Ist die Anordnung schon so? Verschoben zählt nur, was sich gegenüber dem Hauptmonitor verschiebt.
pub fn is_same(one: &[Monitor], other: &[Monitor]) -> bool {
    // Skalierte Flächen sind gerundet
    const NEAR: i32 = 8;
    let from_main = |all: &[Monitor], area: Area| {
        let main = all.iter().find(|monitor| monitor.main).map_or(Area::default(), |monitor| monitor.area);
        (area.left - main.left, area.top - main.top)
    };
    one.len() == other.len()
        && one.iter().zip(other).all(|(a, b)| {
            let (at, to) = (from_main(one, a.area), from_main(other, b.area));
            a.on == b.on
                && a.main == b.main
                && (!a.on || (a.shows_like(b) && (at.0 - to.0).abs() <= NEAR && (at.1 - to.1).abs() <= NEAR))
        })
}

/// Bleiben dieselben Monitore an, mit demselben Bild? Dann kann niemand vor einem schwarzen Bildschirm sitzen.
pub fn is_harmless(now: &[Monitor], wanted: &[Monitor]) -> bool {
    now.iter().zip(wanted).all(|(now, wanted)| now.on == wanted.on && (!now.on || now.shows_like(wanted)))
}

/// Schiebt alle gemeinsam so, dass `origin` bei (0, 0) liegt.
pub fn shift(all: &mut [Monitor], origin: (i32, i32)) {
    for monitor in all.iter_mut().filter(|monitor| monitor.on) {
        monitor.area = monitor.area.shifted(-origin.0, -origin.1);
    }
}

/// Wer aus ist, hat keinen Platz auf dem Desktop. Rechts neben allen anderen kommt er beim Einschalten keinem in die
/// Quere. Dazu eine feste Reihenfolge, die Systeme nennen oft die zuerst, die an sind.
pub fn park(all: &mut [Monitor]) {
    all.sort_by(|a, b| a.device.id.cmp(&b.device.id));
    let areas = || all.iter().filter(|monitor| monitor.on).map(|monitor| monitor.area);
    let (right, top) = (areas().map(|area| area.right).max(), areas().map(|area| area.top).min());
    for monitor in all.iter_mut().filter(|monitor| !monitor.on) {
        let (left, top) = (right.unwrap_or_default(), top.unwrap_or_default());
        monitor.area = monitor.area.shifted(left - monitor.area.left, top - monitor.area.top);
    }
}

fn overlap(a: Area, b: Area) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn touch(a: Area, b: Area) -> bool {
    a.left <= b.right && b.left <= a.right && a.top <= b.bottom && b.top <= a.bottom
}

/// Der nächste Platz, der an einen der anderen grenzt und keinen verdeckt. Kanten, die fast auf einer Höhe liegen,
/// rasten ein.
pub fn attach(area: Area, others: &[Area]) -> Area {
    let (width, height) = (area.width(), area.height());
    let mut best: Option<(i64, Area)> = None;
    for other in others {
        // entlang der Kante: mindestens ein Viertel des kleineren soll anliegen
        let along = |at: i32, size: i32, low: i32, high: i32| {
            let share = size.min(high - low) / 4;
            let free = at.clamp(low - size + share, high - share);
            let near =
                [low, high - size, low + (high - low - size) / 2].into_iter().min_by_key(|edge| (edge - free).abs());
            near.filter(|edge| (edge - free).abs() <= share / 2).unwrap_or(free)
        };
        let (left, top) =
            (along(area.left, width, other.left, other.right), along(area.top, height, other.top, other.bottom));
        for (x, y) in [(other.left - width, top), (other.right, top), (left, other.top - height), (left, other.bottom)]
        {
            let place = Area { left: x, top: y, right: x + width, bottom: y + height };
            if others.iter().any(|other| overlap(place, *other)) {
                continue;
            }
            let (across, down) = (i64::from(x - area.left), i64::from(y - area.top));
            let far = across * across + down * down;
            if best.is_none_or(|best| far < best.0) {
                best = Some((far, place));
            }
        }
    }
    best.map_or(area, |best| best.1)
}

/// Rückt zusammen, was nach dem Ein- und Ausschalten nicht mehr aneinander liegt: Lücken und Überdeckungen lehnen die
/// meisten Systeme ab. Eine Anordnung, die schon passt, bleibt.
pub fn tidy(all: &mut [Monitor]) {
    let Some(main) = all.iter().position(|monitor| monitor.main) else { return };
    let mut placed = vec![all[main].area];
    let mut left: Vec<usize> = (0..all.len()).filter(|at| *at != main && all[*at].on).collect();
    while !left.is_empty() {
        let fits = |at: &usize| {
            let area = all[*at].area;
            // gespiegelte haben genau dieselbe Fläche
            placed.contains(&area)
                || placed.iter().any(|other| touch(area, *other)) && !placed.iter().any(|other| overlap(area, *other))
        };
        // erst alle, die schon anliegen, denn an denen können weitere hängen
        let next = left.iter().position(fits);
        let at = left.remove(next.unwrap_or(0));
        if next.is_none() {
            all[at].area = attach(all[at].area, &placed);
        }
        placed.push(all[at].area);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn monitor(name: &str, left: i32, top: i32, width: i32, height: i32) -> Monitor {
        Monitor {
            device: Device { id: name.into(), name: name.into() },
            port: name.into(),
            on: true,
            area: Area { left, top, right: left + width, bottom: top + height },
            width: width as u32,
            height: height as u32,
            rate: 60_000,
            scale: 1.0,
            ..Default::default()
        }
    }

    /// zwei am Schreibtisch, einer im Wohnzimmer
    pub(crate) fn home() -> Vec<Monitor> {
        let mut all = vec![
            monitor("LG", 0, 0, 2560, 1440),
            monitor("Dell", 2560, 0, 1920, 1080),
            monitor("TV", 4480, 0, 3840, 2160),
        ];
        all[0].main = true;
        all
    }

    pub(crate) fn only(name: &str) -> Scene {
        let mut layout = home();
        layout.iter_mut().for_each(|monitor| {
            (monitor.on, monitor.main) = (monitor.device.name == name, monitor.device.name == name)
        });
        Scene { monitor: Some(Device { id: name.into(), name: name.into() }), layout, ..Default::default() }
    }

    fn on(all: &[Monitor]) -> Vec<&str> {
        all.iter().filter(|monitor| monitor.on).map(|monitor| monitor.device.name.as_str()).collect()
    }

    #[test]
    fn only_the_tv_and_back() {
        let desk = Scene { layout: home(), ..Default::default() };
        let tv = plan(&home(), &only("TV")).unwrap().monitors;
        assert_eq!(on(&tv), ["TV"]);
        assert!(tv[2].main && !is_harmless(&home(), &tv) && !is_same(&home(), &tv));
        // was aus war, steht danach wieder da, wo es stand
        let back = plan(&tv, &desk).unwrap().monitors;
        assert!(is_same(&back, &home()), "{back:?}");
    }

    #[test]
    fn without_a_layout_only_the_main_monitor_changes() {
        let scene = Scene { monitor: Some(home()[2].device.clone()), ..Default::default() };
        let all = plan(&home(), &scene).unwrap().monitors;
        assert_eq!(all.iter().map(|monitor| monitor.main).collect::<Vec<_>>(), [false, false, true]);
        assert!(all.iter().zip(home()).all(|(new, old)| new.area == old.area) && is_harmless(&home(), &all));
        // ein neuer Hauptmonitor, der aus ist, geht an und kommt an den Rand
        let mut now = home();
        now[2].on = false;
        now[2].area = Area { left: 0, top: 0, right: 3840, bottom: 2160 };
        park(&mut now);
        now.sort_by_key(|monitor| monitor.area.left);
        assert_eq!(now[2].area, home()[2].area);
        let all = plan(&now, &scene).unwrap().monitors;
        assert_eq!(on(&all).len(), 3);
        for (at, one) in all.iter().enumerate() {
            assert!(all[at + 1..].iter().all(|other| !overlap(one.area, other.area)), "{all:?}");
        }
    }

    #[test]
    fn what_is_not_there() {
        let without = |name: &str| home().into_iter().filter(|m| m.device.name != name).collect::<Vec<_>>();
        // ohne den Fernseher ändert sich nichts, sonst gingen alle anderen aus
        assert_eq!(plan(&without("TV"), &only("TV")), None);
        let mut only_tv = only("TV");
        only_tv.monitor = None;
        assert_eq!(plan(&without("TV"), &only_tv), None);
        // fehlt ein anderer, rückt der Rest zusammen
        let desk = Scene { layout: home(), ..Default::default() };
        let plan = plan(&without("Dell"), &desk).unwrap();
        assert_eq!(plan.missing, ["Dell"]);
        assert_eq!(plan.monitors[1].area.left, 2560);
    }

    /// zwei gleiche Monitore, einer ist abgezogen
    #[test]
    fn the_missing_twin_leaves_the_other_alone() {
        let twin = |id: &str, left| Monitor {
            device: Device { id: id.into(), name: "Twin".into() },
            ..monitor(id, left, 0, 1920, 1080)
        };
        let (a, b, mut tv) = (twin("A", 0), twin("B", 1920), monitor("TV", 3840, 0, 1920, 1080));
        tv.main = true;
        let off = |monitor: &Monitor| Monitor { on: false, ..monitor.clone() };
        let ids = |plan: &Plan| {
            let on = plan.monitors.iter().filter(|monitor| monitor.on);
            on.map(|monitor| monitor.device.id.clone()).collect::<Vec<_>>()
        };
        let scene = |layout: [Monitor; 3]| Scene { layout: layout.into(), ..Default::default() };
        let without_b = [a.clone(), tv.clone()];
        assert_eq!(ids(&plan(&without_b, &scene([a.clone(), off(&b), tv.clone()])).unwrap()), ["A", "TV"]);
        let plan_b = plan(&without_b, &scene([off(&a), b.clone(), tv.clone()])).unwrap();
        assert_eq!((ids(&plan_b), plan_b.missing), (vec!["TV".to_owned()], vec!["Twin".to_owned()]));
        // B hängt an einem anderen Anschluss: Da A feststeht, kann nur er es sein
        let moved = [a.clone(), twin("C", 1920), tv.clone()];
        assert_eq!(ids(&plan(&moved, &scene([a.clone(), off(&b), tv.clone()])).unwrap()), ["A", "TV"]);
        // beide neu: lieber keiner als der falsche
        let both = [twin("C", 0), twin("D", 1920), tv.clone()];
        assert_eq!(ids(&plan(&both, &scene([a, off(&b), tv])).unwrap()), ["C", "D", "TV"]);
    }

    /// Die Szene entstand auf Deutsch, jetzt ist das Programm auf Englisch und die Kennung auch eine andere.
    #[test]
    fn the_built_in_display_is_found_in_every_language() {
        let screen = |id: &str, name: &str| Monitor {
            device: Device { id: id.into(), name: name.into() },
            main: true,
            ..monitor(id, 0, 0, 1920, 1080)
        };
        let now = [screen("new", BUILT_IN.1), Monitor { main: false, ..monitor("TV", 1920, 0, 1920, 1080) }];
        let old = screen("old", BUILT_IN.0);
        for scene in [
            Scene { layout: vec![old.clone()], ..Default::default() },
            Scene { monitor: Some(old.device), ..Default::default() },
        ] {
            assert!(plan(&now, &scene).is_some_and(|plan| plan.missing.is_empty()), "{scene:?}");
        }
        assert!(!is_same_name("TV", BUILT_IN.0) && !is_same_name(BUILT_IN.1, "TV") && !is_same_name("TV", "LG"));
    }

    /// von Hand beschädigte Einstellungen
    #[test]
    fn a_reversed_area_is_no_reason_to_panic() {
        let mut layout = home();
        layout[1].area = Area { left: 9000, top: 900, right: 100, bottom: 0 };
        let plan = plan(&home(), &Scene { layout, ..Default::default() }).unwrap();
        assert!(is_same(&plan.monitors, &home()), "{plan:?}");
    }

    #[test]
    fn a_monitor_the_scene_does_not_know_stays() {
        let mut now = home();
        now.push(monitor("New", -1920, 0, 1920, 1080));
        assert_eq!(on(&plan(&now, &only("LG")).unwrap().monitors), ["LG", "New"]);
    }

    #[test]
    fn the_place_on_the_desktop_counts_from_the_main_monitor() {
        let mut moved = home();
        shift(&mut moved, (4480, 0));
        assert_eq!(moved[2].area.left, 0);
        assert!(is_same(&home(), &moved));
        moved[1].area = moved[1].area.shifted(0, 200);
        assert!(!is_same(&home(), &moved));
        // 59,94 ist dieselbe Bildrate wie 60
        let mut film = home();
        film[2].rate = 59_940;
        assert!(is_same(&home(), &film));
        film[2].rate = 24_000;
        assert!(!is_same(&home(), &film) && !is_harmless(&home(), &film));
    }

    #[test]
    fn a_dragged_monitor_snaps_to_the_next_edge() {
        let desk = [home()[0].area, home()[1].area];
        let dragged = Area { left: 100, top: -1500, right: 2020, bottom: -420 };
        // darüber, und die linke Kante rastet ein
        assert_eq!(attach(dragged, &desk), Area { left: 0, top: -1080, right: 1920, bottom: 0 });
        // auf einen anderen gezogen: daneben statt darauf
        let over = attach(desk[1].shifted(-300, 100), &desk[..1]);
        assert!(!overlap(over, desk[0]) && touch(over, desk[0]));
        assert_eq!(attach(dragged, &[]), dragged);
    }
}
