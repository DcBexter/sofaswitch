//! Welcher Controller welche Szene startet und wann es wieder zurückgeht. Welche es gibt und was auf ihnen gedrückt ist,
//! sagt `system::controllers`.
use crate::scene::{Device, Scene};
use crate::text::t;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Die Kennung eines Controllers beginnt damit, wie er verbunden ist.
pub const BLUETOOTH: &str = "bt:";
pub const USB: &str = "usb:";

/// Kommt er schneller zurück, war er nicht wirklich aus: Beim Wechsel zwischen Kabel und Funk fehlt er kurz.
const BLINK: Duration = Duration::from_secs(10);
/// So lange muss man die Tasten halten. Kürzer käme es beim Spielen aus Versehen vor.
const HOLD: Duration = Duration::from_secs(1);

/// Auf welchen Controller eine Szene hört.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Wanted {
    Any,
    Bluetooth,
    Usb,
    One(Device),
}

impl Wanted {
    pub fn fits(&self, controller: &Device) -> bool {
        match self {
            Wanted::Any => true,
            Wanted::Bluetooth => controller.id.starts_with(BLUETOOTH),
            Wanted::Usb => controller.id.starts_with(USB),
            // Nur die Kennung zählt, zwei gleiche Controller heißen auch gleich
            Wanted::One(device) => device.id == controller.id,
        }
    }

    /// Je genauer, desto höher.
    fn rank(&self) -> u8 {
        match self {
            Wanted::Any => 0,
            Wanted::Bluetooth | Wanted::Usb => 1,
            Wanted::One(_) => 2,
        }
    }

    pub fn text(&self) -> String {
        match self {
            Wanted::Any => t("Jeder Controller", "Any controller").into(),
            Wanted::Bluetooth => t("Jeder per Bluetooth", "Any via Bluetooth").into(),
            Wanted::Usb => t("Jeder per USB", "Any via USB").into(),
            Wanted::One(device) => name(device),
        }
    }
}

/// Mit dem Ende der Bluetooth-Adresse, sonst wären zwei gleiche nicht zu unterscheiden.
pub fn name(controller: &Device) -> String {
    match controller.id.strip_prefix(BLUETOOTH) {
        Some(address) if address.len() > 4 && address.is_ascii() => {
            format!("{} (…{})", controller.name, &address[address.len() - 4..])
        }
        _ => controller.name.clone(),
    }
}

/// Die Szenen, die dieser Controller startet. Wer ihn genauer meint, geht vor.
pub fn scenes_for<'a>(controller: &Device, scenes: &'a [Scene]) -> Vec<&'a Scene> {
    let rank = |scene: &Scene| scene.controller.as_ref().filter(|it| it.fits(controller)).map(Wanted::rank);
    let best = scenes.iter().filter_map(rank).max();
    scenes.iter().filter(|scene| best.is_some() && rank(scene) == best).collect()
}

/// Merkt, wenn ein Controller angeht. Manche Programme und Tastaturen melden dauernd einen, deshalb zählt nur, was
/// dazukommt.
#[derive(Default)]
pub struct Watch {
    /// Mit dem Zeitpunkt, seit dem er fehlt. None vor dem ersten Blick.
    known: Option<Vec<(Device, Option<Instant>)>>,
}

impl Watch {
    pub fn look(&mut self, present: &[Device], now: Instant) -> Vec<Device> {
        let is_first = self.known.is_none();
        let known = self.known.get_or_insert_default();
        for (device, gone) in known.iter_mut() {
            let is_there = present.iter().any(|other| other.id == device.id);
            *gone = if is_there { None } else { gone.or(Some(now)) };
        }
        known.retain(|(_, gone)| gone.is_none_or(|since| now.duration_since(since) < BLINK));
        let mut new = Vec::new();
        for device in present {
            if !known.iter().any(|(other, _)| other.id == device.id) {
                known.push((device.clone(), None));
                new.push(device.clone());
            }
        }
        if is_first { Vec::new() } else { new }
    }
}

/// Merkt, wann eine Szene vorbei ist, weil ihr Controller lange genug aus ist. Wie sie begann, ist egal.
#[derive(Default)]
pub struct Leave {
    scene: Option<Scene>,
    wanted: Option<Wanted>,
    /// Er war an, solange die Szene läuft.
    was_on: bool,
    gone: Option<Instant>,
}

impl Leave {
    /// `running` ist die laufende Szene, wie sie beim Wechsel war, und dieselbe, wie sie jetzt eingestellt ist.
    pub fn is_over(&mut self, running: Option<(&Scene, &Scene)>, present: &[Device], now: Instant) -> bool {
        let (scene, rules) = running.unzip();
        let wanted = rules.and_then(|rules| rules.controller.as_ref());
        if self.scene.as_ref() != scene || self.wanted.as_ref() != wanted {
            *self = Leave { scene: scene.cloned(), wanted: wanted.cloned(), ..Default::default() };
        }
        let Some(wanted) = wanted else { return false };
        if present.iter().any(|device| wanted.fits(device)) {
            (self.was_on, self.gone) = (true, None);
            return false;
        }
        let gone = *self.gone.get_or_insert(now);
        let after = rules.and_then(|rules| rules.back_after).map(|after| Duration::from_secs(after.into()));
        let is_over = self.was_on && after.is_some_and(|after| now.duration_since(gone) >= after);
        self.was_on &= !is_over;
        is_over
    }
}

/// Gedrückte Tasten, je eine ein Bit, so gezählt wie in XInput.
pub mod button {
    use crate::text::is_german;

    pub const UP: u16 = 1;
    pub const DOWN: u16 = 1 << 1;
    pub const LEFT: u16 = 1 << 2;
    pub const RIGHT: u16 = 1 << 3;
    pub const A: u16 = 1 << 12;
    pub const B: u16 = 1 << 13;

    const NAMES: [&str; 16] =
        ["Up", "Down", "Left", "Right", "Menu", "View", "L3", "R3", "LB", "RB", "LT", "RT", "A", "B", "X", "Y"];
    const GERMAN: [&str; 6] = ["Hoch", "Runter", "Links", "Rechts", "Menü", "Ansicht"];

    /// „Menü + Ansicht“
    pub fn text(held: u16) -> String {
        let name = |at: usize| GERMAN.get(at).filter(|_| is_german()).unwrap_or(&NAMES[at]);
        let names = (0..NAMES.len()).filter(|at| held >> at & 1 == 1).map(|at| *name(at));
        names.collect::<Vec<_>>().join(" + ")
    }

    /// Eine Taste allein hält man beim Spielen ständig.
    pub fn is_usable(held: u16) -> bool {
        held.count_ones() >= 2
    }
}

/// Meldet Tasten, die lange genug zusammen gehalten sind, und zwar einmal.
pub struct Hold {
    held: u16,
    since: Instant,
    told: bool,
}

impl Hold {
    /// Was beim Start schon gedrückt ist, zählt nicht.
    pub fn new(held: u16, now: Instant) -> Self {
        Hold { held, since: now, told: true }
    }

    pub fn look(&mut self, held: u16, now: Instant) -> Option<u16> {
        if held != self.held {
            *self = Hold { held, since: now, told: false };
        }
        let is_long = button::is_usable(held) && !self.told && now.duration_since(self.since) >= HOLD;
        self.told |= is_long;
        is_long.then_some(held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(id: &str) -> Device {
        Device { id: id.into(), name: "Xbox".into() }
    }

    fn scene(name: &str, controller: Option<Wanted>) -> Scene {
        Scene { name: name.into(), controller, back_after: Some(30), ..Default::default() }
    }

    #[test]
    fn the_scene_that_means_it_most_exactly_wins() {
        let all = [
            scene("Any", Some(Wanted::Any)),
            scene("None", None),
            scene("Bluetooth", Some(Wanted::Bluetooth)),
            scene("Red", Some(Wanted::One(pad("bt:AA01")))),
            scene("Red too", Some(Wanted::One(pad("bt:AA01")))),
        ];
        let names = |id: &str| scenes_for(&pad(id), &all).iter().map(|scene| scene.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("bt:AA01"), ["Red", "Red too"]);
        // derselbe Name, aber ein anderer
        assert_eq!(names("bt:BB02"), ["Bluetooth"]);
        assert_eq!(names("usb:045E:0B12"), ["Any"]);
        assert!(scenes_for(&pad("bt:AA01"), &all[1..2]).is_empty());
        assert_eq!((name(&pad("bt:AABB01")), name(&pad("usb:1:2"))), ("Xbox (…BB01)".into(), "Xbox".into()));
    }

    #[test]
    fn only_a_controller_that_comes_new_counts() {
        let (mut watch, start) = (Watch::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        let (one, two) = (pad("bt:1"), pad("bt:2"));
        assert!(watch.look(std::slice::from_ref(&one), at(0)).is_empty());
        assert_eq!(watch.look(&[one.clone(), two.clone()], at(2)), std::slice::from_ref(&two));
        // kurz weg, dann lange weg
        assert!(watch.look(std::slice::from_ref(&two), at(4)).is_empty());
        assert!(watch.look(&[one.clone(), two.clone()], at(8)).is_empty());
        assert!(watch.look(std::slice::from_ref(&two), at(10)).is_empty());
        assert!(watch.look(std::slice::from_ref(&two), at(30)).is_empty());
        assert_eq!(watch.look(&[one.clone(), two], at(32)), [one]);
    }

    #[test]
    fn a_scene_ends_when_its_controller_stays_off() {
        let (mut leave, start) = (Leave::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        let (red, blue) = (pad("bt:1"), pad("bt:2"));
        let game = scene("Game", Some(Wanted::One(red.clone())));
        // ohne Controller begonnen: erst muss er einmal an gewesen sein
        assert!(!leave.is_over(Some((&game, &game)), &[], at(0)));
        assert!(!leave.is_over(Some((&game, &game)), &[], at(100)));
        assert!(!leave.is_over(Some((&game, &game)), &[red.clone(), blue.clone()], at(102)));
        assert!(!leave.is_over(Some((&game, &game)), std::slice::from_ref(&blue), at(104)));
        assert!(!leave.is_over(Some((&game, &game)), std::slice::from_ref(&red), at(120)));
        assert!(!leave.is_over(Some((&game, &game)), std::slice::from_ref(&blue), at(122)));
        assert!(leave.is_over(Some((&game, &game)), std::slice::from_ref(&blue), at(152)));
        assert!(!leave.is_over(Some((&game, &game)), std::slice::from_ref(&blue), at(154)));
        // „nie zurück“ und eine andere Szene
        let stays = Scene { back_after: None, ..game.clone() };
        assert!(!leave.is_over(Some((&stays, &stays)), &[red], at(200)));
        assert!(!leave.is_over(Some((&stays, &stays)), &[], at(900)));
        assert!(!leave.is_over(None, &[], at(999)));
    }

    #[test]
    fn buttons_have_to_be_held_together() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let combo = 0x30;
        assert_eq!(button::text(combo), "Menü + Ansicht");
        let mut hold = Hold::new(combo, at(0));
        assert_eq!(hold.look(combo, at(2000)), None);
        assert_eq!(hold.look(0, at(2100)), None);
        assert_eq!(hold.look(combo, at(2200)), None);
        assert_eq!(hold.look(combo, at(3100)), None);
        assert_eq!(hold.look(combo, at(3200)), Some(combo));
        assert_eq!(hold.look(combo, at(5000)), None);
        // eine allein genügt nicht
        assert_eq!(hold.look(button::A, at(5100)), None);
        assert_eq!(hold.look(button::A, at(9000)), None);
    }
}
