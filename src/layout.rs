//! Welche Monitore an sind und wie sie zueinander liegen. Rechnet nur, umschalten muss `system::display`.
use crate::scene::{Area, Device, Scene};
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

fn position(device: &Device, all: &[Monitor]) -> Option<usize> {
    let devices = devices(all);
    let found = device.find(&devices)?;
    devices.iter().position(|other| other == found)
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
    for wanted in &scene.layout {
        let Some(at) = position(&wanted.device, now) else {
            missing.extend(wanted.on.then(|| wanted.device.name.clone()));
            continue;
        };
        if wanted.main && wanted.on {
            main = Some(at);
        }
        let (device, port) = (now[at].device.clone(), now[at].port.clone());
        // für einen, der aus bleibt, gibt es nichts einzustellen
        all[at] = if wanted.on {
            Monitor { device, port, ..wanted.clone() }
        } else {
            Monitor { on: false, ..now[at].clone() }
        };
    }
    if let Some(wanted) = &scene.monitor {
        main = Some(position(wanted, now)?);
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
