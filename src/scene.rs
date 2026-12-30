//! Was eine Szene ist und was davon in den Einstellungen steht. Kennt weder das System noch das Fenster.
use crate::controller::Wanted;
use crate::layout::{self, Monitor};
use crate::text::t;
use rust_bausteine::update;
use serde::{Deserialize, Serialize};

/// Ein Monitor oder ein Audiogerät, wie das System es nennt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

impl Device {
    /// Dasselbe Gerät unter denen, die gerade da sind. Hängt es an einem anderen Anschluss, hat es eine neue Kennung:
    /// Dann zählt der Name, aber nur, wenn ihn genau eines trägt.
    pub fn find<'a>(&self, all: &'a [Device]) -> Option<&'a Device> {
        all.iter().find(|device| device.id == self.id).or_else(|| {
            let mut same = all.iter().filter(|device| layout::is_same_name(&device.name, &self.name));
            same.next().filter(|_| same.next().is_none())
        })
    }
}

/// Eine Taste mit dem, was dazu gedrückt ist. `key` ist der Tastencode von Windows (VK_…), auch unter Linux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: u16,
}

impl Hotkey {
    /// F1 bis F24, dazu die Sondertasten für Browser und Medien: Die dürfen allein stehen, sonst ließe sich nicht mehr
    /// normal tippen.
    pub fn is_usable(self) -> bool {
        self.ctrl || self.alt || self.win || matches!(self.key, 0x70..=0x87 | 0xA6..=0xB7)
    }

    /// Damit bedient man fast jedes Programm: Strg + C, Alt + F4. Systemweit vergeben, geht es dort nicht mehr.
    pub fn is_everyday(self) -> bool {
        const F4: u16 = 0x73;
        let is_f_key = matches!(self.key, 0x70..=0x87);
        !self.win && self.ctrl != self.alt && (!is_f_key || self.key == F4)
    }

    /// „Strg + Alt + P“; `key_name` nennt die Taste selbst.
    pub fn text(self, key_name: impl Fn(u16) -> String) -> String {
        let held = [
            (self.ctrl, t("Strg", "Ctrl")),
            (self.alt, "Alt"),
            (self.shift, t("Umschalt", "Shift")),
            (self.win, "Win"),
        ];
        let mut parts: Vec<String> = held.iter().filter(|part| part.0).map(|part| part.1.to_owned()).collect();
        parts.push(key_name(self.key));
        parts.join(" + ")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub name: String,
    /// der neue Hauptmonitor; ohne bleibt es der bisherige
    pub monitor: Option<Device>,
    /// welche Monitore an sind und wo sie liegen; leer heißt, alle bleiben, wie sie sind
    pub layout: Vec<Monitor>,
    /// Jemand hat nach dem Umschalten bestätigt, dass ein Bild da ist. Danach fragt das Programm nicht mehr.
    pub kept: bool,
    /// die neue Standardausgabe; ohne bleibt es die bisherige
    pub sound: Option<Device>,
    pub hotkey: Option<Hotkey>,
    /// siehe [`set_hotkey_ids`]; leer nur bei einer neuen und in Dateien älterer Versionen
    pub hotkey_id: String,
    pub move_windows: bool,
    pub move_pointer: bool,
    /// wechselt von selbst, sobald dieser Controller angeht
    pub controller: Option<Wanted>,
    /// und wieder zurück, wenn er so viele Sekunden aus ist; ohne bleibt es dabei
    pub back_after: Option<u32>,
    /// Wechselt, wenn man diese Tasten auf einem Controller hält; 0 heißt keine.
    pub buttons: u16,
    /// Programm, Verknüpfung oder Adresse wie `steam://…`; leer heißt keines
    pub program: String,
    pub arguments: String,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            name: String::new(),
            monitor: None,
            layout: Vec::new(),
            kept: false,
            sound: None,
            hotkey: None,
            hotkey_id: String::new(),
            move_windows: true,
            move_pointer: true,
            controller: None,
            back_after: Some(30),
            buttons: 0,
            program: String::new(),
            arguments: String::new(),
        }
    }
}

impl Scene {
    /// Ändert sie etwas an den Monitoren?
    pub fn has_monitors(&self) -> bool {
        self.monitor.is_some() || !self.layout.is_empty()
    }

    /// Stehen und leuchten die Monitore danach genauso? Dann gilt ein Ja zu der einen auch für die andere.
    pub fn is_arranged_like(&self, other: &Scene) -> bool {
        (&self.layout, &self.monitor) == (&other.layout, &other.monitor)
    }

    /// Gilt sie gerade? Eine Szene, die weder Monitore noch Ton ändert, gilt nie.
    pub fn is_active(&self, now: &Now) -> bool {
        let monitors = !self.has_monitors()
            || layout::plan(&now.monitors, self).is_some_and(|plan| layout::is_same(&plan.monitors, &now.monitors));
        let sound = self
            .sound
            .as_ref()
            .is_none_or(|device| device.find(&now.sounds).is_some_and(|found| Some(&found.id) == now.sound.as_ref()));
        (self.has_monitors() || self.sound.is_some()) && monitors && sound
    }

    /// Tut sie überhaupt etwas?
    pub fn does_something(&self) -> bool {
        self.has_monitors() || self.sound.is_some() || !self.program.trim().is_empty()
    }

    /// Schaltet sie einen Monitor ein, der gerade aus ist? Dann kommt vielleicht auch ihr Ton erst mit ihm.
    pub fn turns_on(&self, now: &Now) -> bool {
        let known = layout::devices(&now.monitors);
        let wanted =
            self.layout.iter().filter(|monitor| monitor.on).map(|monitor| &monitor.device).chain(&self.monitor);
        let mut found = wanted.filter_map(|device| device.find(&known));
        found.any(|device| now.monitors.iter().any(|monitor| monitor.device == *device && !monitor.on))
    }

    /// „spiel“ für `C:\Spiele\spiel.exe`, eine Adresse bleibt ganz
    pub fn program_name(&self) -> &str {
        if let Some((_, name)) = big_picture().iter().find(|entry| entry.0 == self.program) {
            return name;
        }
        if self.program.contains("://") {
            return &self.program;
        }
        let file = self.program.rsplit(['\\', '/']).next().unwrap_or_default();
        file.rsplit_once('.').map_or(file, |(name, _)| name)
    }
}

/// Gibt jeder Szene, die noch keine hat, eine Kennung für ihr Tastenkürzel. Die behält sie, auch mit anderem Namen und an
/// anderer Stelle: Unter Wayland merkt sich der Desktop das Kürzel dazu und fragte sonst noch einmal.
pub fn set_hotkey_ids(scenes: &mut [Scene]) {
    let ids = hotkey_ids(scenes);
    for (scene, id) in scenes.iter_mut().zip(ids) {
        scene.hotkey_id = id;
    }
}

/// Wer noch keine Kennung hat, bekommt seinen Namen. Wollen mehrere denselben, bekommt ihn die, die ihn schon hatte, sonst
/// die erste, und die anderen eine Nummer dazu.
fn hotkey_ids(scenes: &[Scene]) -> Vec<String> {
    let wanted = |scene: &Scene| if scene.hotkey_id.is_empty() { &scene.name } else { &scene.hotkey_id }.clone();
    let rank = |at: usize| (scenes[at].hotkey_id.is_empty(), at);
    let mut all: Vec<String> = Vec::new();
    for (at, scene) in scenes.iter().enumerate() {
        let plain = wanted(scene);
        let is_first = !(0..scenes.len()).any(|other| rank(other) < rank(at) && wanted(&scenes[other]) == plain);
        // eine andere Szene kann schon so heißen
        let is_used = |id: &String| all.contains(id) || scenes.iter().any(|other| *id == wanted(other));
        let numbered = || (2..).map(|number| format!("{plain}-{number}")).find(|id| !is_used(id));
        let number = if is_first { None } else { numbered() };
        all.push(number.unwrap_or(plain));
    }
    all
}

/// Der Sofamodus von Steam: Adresse und Beschriftung.
pub fn big_picture() -> [(&'static str, &'static str); 2] {
    [
        ("steam://open/bigpicture", t("Steam Big Picture öffnen", "Open Steam Big Picture")),
        ("steam://close/bigpicture", t("Steam Big Picture schließen", "Close Steam Big Picture")),
    ]
}

/// Was gerade angeschlossen und eingestellt ist.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    /// auch die, die aus sind
    pub monitors: Vec<Monitor>,
    pub sounds: Vec<Device>,
    /// Kennung der Standardausgabe
    pub sound: Option<String>,
    /// warum niemand weiß, welche Ausgabe gerade gilt
    pub unread_sound: Option<String>,
    pub controllers: Vec<Device>,
}

impl Now {
    pub fn main(&self) -> Option<&Monitor> {
        self.monitors.iter().find(|monitor| monitor.main)
    }
}

/// Ein Hinweis, die Aufschrift des Knopfs daneben und was er tut.
pub type Fix = (&'static str, &'static str, fn() -> Result<(), String>);

/// Was auf diesem Desktop nicht geht, jeweils mit dem Grund. Unter Windows geht alles.
#[derive(Clone, Debug, Default)]
pub struct Limits {
    /// Fenster mitnehmen
    pub windows: Option<&'static str>,
    /// Mauszeiger mitnehmen
    pub pointer: Option<&'static str>,
    /// Der Desktop zeigt gerade kein Symbol im Infobereich.
    pub no_icon: bool,
    /// Ohne Fenster käme niemand mehr an das Programm heran. Es endet dann mit ihm.
    pub ends: bool,
    /// was jemand sonst wissen sollte
    pub notes: Vec<&'static str>,
    /// was sich mit einem Klick ändern lässt
    pub fixes: Vec<Fix>,
}

/// Was das Programm behält. Eigene Felder kommen dazu, ältere Dateien lassen sich trotzdem laden.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Conf {
    pub scenes: Vec<Scene>,
    /// hat schon gesagt, dass es im Infobereich weiterläuft
    pub told_tray: bool,
    /// „de“ oder „en“; leer heißt wie im System
    pub language: String,
    /// „light“ oder „dark“; leer heißt wie im System
    pub theme: String,
    #[serde(flatten)]
    pub update: update::Settings,
}

/// Ein Rechteck auf dem Desktop: links, oben, rechts, unten.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub fn shifted(self, across: i32, down: i32) -> Area {
        Area { left: self.left + across, top: self.top + down, right: self.right + across, bottom: self.bottom + down }
    }

    pub fn center(self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }

    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// Dieselbe Stelle auf einer anderen Fläche, im selben Verhältnis. So sieht es dort genauso aus, und der Weg zurück
    /// führt wieder an den alten Platz.
    pub fn carried(self, from: Area, to: Area) -> Area {
        let along = |value: i32, from: (i32, i32), to: (i32, i32)| {
            let share = f64::from(value - from.0) / f64::from((from.1 - from.0).max(1));
            to.0 + (share * f64::from(to.1 - to.0)).round() as i32
        };
        let (across_from, across_to) = ((from.left, from.right), (to.left, to.right));
        let (down_from, down_to) = ((from.top, from.bottom), (to.top, to.bottom));
        Area {
            left: along(self.left, across_from, across_to),
            top: along(self.top, down_from, down_to),
            right: along(self.right, across_from, across_to),
            bottom: along(self.bottom, down_from, down_to),
        }
    }

    /// In der Mitte, für Fenster, deren gemerkter Platz nicht auf ihrem Monitor liegt.
    pub fn middle(self) -> Area {
        let (x, y) = (self.width() / 6, self.height() / 6);
        Area { left: self.left + x, top: self.top + y, right: self.right - x, bottom: self.bottom - y }
    }

    /// Dieselbe Größe um `center` herum, aber möglichst ganz in `within`. Passt es nicht, bleibt oben links zu sehen.
    pub fn moved(self, center: (i32, i32), within: Area) -> Area {
        let place = |middle: i32, size: i32, low: i32, high: i32| (middle - size / 2).min(high - size).max(low);
        let left = place(center.0, self.width(), within.left, within.right);
        let top = place(center.1, self.height(), within.top, within.bottom);
        Area { left, top, right: left + self.width(), bottom: top + self.height() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ältere Versionen zählten gleiche Namen jedes Mal neu durch. Dieselben Kennungen gelten weiter, sonst fragte der
    /// Desktop bei jedem noch einmal.
    #[test]
    fn a_scene_keeps_the_id_of_its_hotkey() {
        let named = |name: &str| Scene { name: name.into(), ..Default::default() };
        let ids = |scenes: &mut [Scene]| {
            set_hotkey_ids(scenes);
            scenes.iter().map(|scene| scene.hotkey_id.clone()).collect::<Vec<_>>()
        };
        let mut scenes = ["TV", "TV", "TV-2", "Desk", "TV"].map(named).to_vec();
        assert_eq!(ids(&mut scenes), ["TV", "TV-3", "TV-2", "Desk", "TV-4"]);
        // umsortiert, umbenannt, gelöscht
        scenes.swap(0, 1);
        scenes[1].name = "Sofa".into();
        assert_eq!(ids(&mut scenes), ["TV-3", "TV", "TV-2", "Desk", "TV-4"]);
        scenes.remove(1);
        assert_eq!(ids(&mut scenes), ["TV-3", "TV-2", "Desk", "TV-4"]);
        // eine neue mit dem Namen einer anderen nimmt ihr nichts weg, auch nicht weiter oben
        scenes.insert(0, named("TV-3"));
        assert_eq!(ids(&mut scenes)[..2], ["TV-3-2", "TV-3"]);
    }

    #[test]
    fn a_tv_that_is_off_may_bring_its_sound() {
        let monitor = |name: &str, on| Monitor {
            device: Device { id: name.into(), name: name.into() },
            on,
            ..Default::default()
        };
        let now = Now { monitors: vec![monitor("PC", true), monitor("TV", false)], ..Default::default() };
        let scene = |pc, tv| Scene { layout: vec![monitor("PC", pc), monitor("TV", tv)], ..Default::default() };
        assert!(scene(false, true).turns_on(&now) && !scene(true, false).turns_on(&now));
        let tv = Some(now.monitors[1].device.clone());
        assert!(Scene { monitor: tv, ..Default::default() }.turns_on(&now) && !Scene::default().turns_on(&now));
    }

    fn device(id: &str, name: &str) -> Device {
        Device { id: id.into(), name: name.into() }
    }

    #[test]
    fn a_device_at_another_port_is_found_by_its_name() {
        let all = [device("1", "LG"), device("2", "TV"), device("3", "Twin"), device("4", "Twin")];
        assert_eq!(device("2", "Other name").find(&all), Some(&all[1]));
        assert_eq!(device("9", "LG").find(&all), Some(&all[0]));
        // zwei gleiche: lieber keines als das falsche
        assert_eq!(device("9", "Twin").find(&all), None);
        assert_eq!(device("9", "Gone").find(&all), None);
    }

    #[test]
    fn a_scene_is_active_when_all_it_changes_fits() {
        let monitor = |id: &str, name: &str| Monitor {
            device: device(id, name),
            on: true,
            main: id == "1",
            ..Default::default()
        };
        let now = Now {
            monitors: vec![monitor("1", "LG"), monitor("2", "TV")],
            sounds: vec![device("a", "Speakers"), device("b", "TV")],
            sound: Some("a".into()),
            ..Default::default()
        };
        let mut scene = Scene { monitor: Some(device("1", "LG")), ..Default::default() };
        assert!(scene.is_active(&now));
        scene.sound = Some(device("b", "TV"));
        assert!(!scene.is_active(&now));
        scene.sound = Some(device("a", "Speakers"));
        assert!(scene.is_active(&now));
        assert!(!Scene::default().is_active(&now));
        // ein Gerät, das fehlt, passt auch dann nicht, wenn gar nichts eingestellt ist
        let gone = Scene { sound: Some(device("x", "Gone")), ..Default::default() };
        assert!(!gone.is_active(&Now::default()));
    }

    #[test]
    fn plain_letters_are_no_hotkeys() {
        let letter = Hotkey { key: 0x50, ..Default::default() };
        assert!(!letter.is_usable());
        assert!(!Hotkey { shift: true, ..letter }.is_usable());
        assert!(Hotkey { alt: true, ..letter }.is_usable());
        assert!(Hotkey { key: 0x77, ..Default::default() }.is_usable());
    }

    #[test]
    fn hotkeys_other_programs_live_on() {
        let with = |ctrl, alt, shift, key| Hotkey { ctrl, alt, shift, key, ..Default::default() }.is_everyday();
        // Strg + C, Strg + Umschalt + T, Alt + F4, Alt + Tab
        assert!(with(true, false, false, 0x43) && with(true, false, true, 0x54));
        assert!(with(false, true, false, 0x73) && with(false, true, false, 0x09));
        // Strg + Alt + S, Strg + F9, F8
        assert!(!with(true, true, false, 0x53) && !with(true, false, false, 0x78) && !with(false, false, false, 0x77));
        assert!(!Hotkey { win: true, ctrl: true, key: 0x43, ..Default::default() }.is_everyday());
    }

    #[test]
    fn a_hotkey_reads_as_on_the_keyboard() {
        let hotkey = Hotkey { ctrl: true, alt: true, key: 0x50, ..Default::default() };
        assert_eq!(hotkey.text(|_| "P".into()), "Strg + Alt + P");
    }

    #[test]
    fn the_name_of_a_program() {
        let named = |program: &str| Scene { program: program.into(), ..Default::default() }.program_name().to_owned();
        assert_eq!(named(r"C:\Spiele\Mein Spiel.v2.exe"), "Mein Spiel.v2");
        assert_eq!(named("steam://rungameid/1"), "steam://rungameid/1");
        assert_eq!(named(""), "");
        assert_eq!(named(big_picture()[0].0), "Steam Big Picture öffnen");
    }

    #[test]
    fn older_settings_can_be_loaded() {
        let conf: Conf = serde_json(r#"{"scenes": [{"name": "TV"}], "update_off": true}"#);
        assert_eq!(conf.scenes, [Scene { name: "TV".into(), ..Default::default() }]);
        assert!(conf.update.off && conf.scenes[0].move_windows);
    }

    /// über die Datei wie im Programm, damit serde_json keine eigene Abhängigkeit wird
    fn serde_json(text: &str) -> Conf {
        let file = std::env::temp_dir().join(format!("sofaswitch-{}.json", std::process::id()));
        std::fs::write(&file, text).unwrap();
        let conf = rust_bausteine::settings::load(&file).ok().flatten().unwrap();
        std::fs::remove_file(file).unwrap();
        conf
    }

    const PC: Area = Area { left: 0, top: 0, right: 2560, bottom: 1400 };
    const TV: Area = Area { left: 5120, top: -300, right: 8960, bottom: 1780 };

    #[test]
    fn a_window_finds_its_way_back() {
        let window = Area { left: 100, top: 50, right: 1301, bottom: 933 };
        let there = window.carried(PC, TV);
        assert!(TV.contains(there.center()) && there.width() > window.width());
        assert_eq!(there.carried(TV, PC), window);
        assert_eq!(PC.carried(PC, TV), TV);
    }

    #[test]
    fn a_window_of_fixed_size_stays_inside() {
        let window = Area { left: 0, top: 0, right: 400, bottom: 300 };
        let moved = window.moved((8950, 1770), TV);
        assert_eq!(moved, Area { left: 8560, top: 1480, right: 8960, bottom: 1780 });
        let huge = Area { left: 0, top: 0, right: 9000, bottom: 300 }.moved(TV.center(), TV);
        assert_eq!(huge.left, TV.left);
    }
}
