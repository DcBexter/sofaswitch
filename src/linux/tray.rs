//! Das Symbol im Infobereich mit seinem Menü, die Meldungen und die Tastenkürzel.
//!
//! Das Symbol zeigt der Desktop, dieses Programm beschreibt es nur (`StatusNotifierItem`). GNOME zeigt es nur mit einer
//! Erweiterung, die etwa Ubuntu mitbringt.
use super::{autostart, bus, complain, end, is_wayland, keys, portal, single, start_with};
use crate::scene::Scene;
use crate::shared::{Shared, lock, look_for_updates};
use crate::text::{t, tf};
use crate::{NAME, switch};
use eframe::egui;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use zbus::blocking::Proxy;
use zbus::zvariant::Value;

/// Was der Infobereich unter Linux braucht.
pub struct Tray {
    orders: OnceLock<Sender<Order>>,
    paused: AtomicBool,
    /// das offene Fenster
    window: Mutex<Option<egui::Context>>,
}

enum Order {
    Reload,
    Done,
    Tell,
    Renew,
}

impl Tray {
    pub fn new() -> Self {
        Tray { orders: OnceLock::new(), paused: AtomicBool::new(false), window: Mutex::default() }
    }
}

/// Zeigt der Desktop gerade Symbole an?
pub fn is_visible() -> bool {
    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    let ask = || -> zbus::Result<bool> {
        let bus = bus().map_err(zbus::Error::Failure)?;
        if !super::has_owner(WATCHER) {
            return Ok(false);
        }
        Proxy::new(bus, WATCHER, "/StatusNotifierWatcher", WATCHER)?.get_property("IsStatusNotifierHostRegistered")
    };
    ask().unwrap_or(false)
}

impl Shared {
    fn order(&self, order: Order) {
        if let Some(orders) = self.tray.orders.get() {
            let _ = orders.send(order);
        }
    }

    /// Nach jeder Änderung an den Szenen: meldet die Tastenkürzel neu an.
    pub fn reload(&self) {
        self.order(Order::Reload);
    }

    /// Solange ein neues Tastenkürzel eingegeben wird, sollen die bisherigen nichts auslösen.
    pub fn pause_hotkeys(&self, paused: bool) {
        self.tray.paused.store(paused, Relaxed);
        // unter X11 bekäme sie das Fenster sonst nicht zu sehen
        if !is_wayland() {
            self.reload();
        }
    }

    /// Nach einem Wechsel.
    pub fn done(&self) {
        self.order(Order::Done);
    }

    /// Nach einem Wechsel der Sprache.
    pub fn renew_menu(&self) {
        self.order(Order::Renew);
    }

    pub fn tell(&self) {
        self.order(Order::Tell);
    }

    /// Kommt jemand ohne Fenster noch an das Programm heran? Auch ohne Infobereich öffnet es ein zweiter Start wieder,
    /// aber nur über den D-Bus.
    pub fn is_reachable(&self) -> bool {
        self.tray.orders.get().is_some() && bus().is_ok()
    }

    /// Das Symbol verschwindet von selbst mit dem Programm.
    pub fn remove_icon(&self) {}

    pub fn window_is(&self, window: &egui::Context) {
        *lock(&self.tray.window) = Some(window.clone());
    }

    /// Holt das Fenster nach vorn oder öffnet es, aus jedem Thread.
    pub fn show(&self) {
        if !self.is_open.load(Relaxed) {
            return self.open_window();
        }
        if let Some(window) = &*lock(&self.tray.window) {
            crate::ui::come_back(window);
            window.request_repaint();
        }
    }

    pub fn start_tray(&'static self) {
        let (orders, wanted) = channel();
        let _ = self.tray.orders.set(orders);
        single::serve(self);
        std::thread::spawn(move || self.run(wanted));
    }

    /// Beendet das Programm, sobald nichts mehr offen ist. Falsch, wenn gerade ein Update läuft: Dann kommt stattdessen
    /// das Fenster.
    pub fn quit(&'static self) -> bool {
        if self.updating.load(Relaxed) {
            self.show();
            return false;
        }
        // Von hier aus darf niemand warten: `wind_up` braucht dieselbe Verbindung zu den anderen Programmen
        std::thread::spawn(|| {
            self.wind_up();
            // gespeichert wird bei jeder Änderung, sonst bleibt nichts zu tun
            end(0)
        });
        true
    }

    fn run(&'static self, orders: Receiver<Order>) {
        // gleich nach der Anmeldung ist die Leiste manchmal noch nicht so weit
        let icon = Icon::new(self).assume_sni_available(true).spawn().ok();
        // Beim Anmelden der Tastenkürzel wartet der Desktop vielleicht auf eine Antwort. Meldungen sollen trotzdem kommen.
        let renew = one_at_a_time(move || {
            let mut hotkeys = Hotkeys::new(self);
            move || hotkeys.register(self)
        });
        renew();
        for order in orders {
            match order {
                Order::Reload => renew(),
                Order::Renew => {}
                Order::Done => {
                    if let Some(report) = self.report().filter(|report| !report.problems.is_empty()) {
                        say(&tf!("Szene „{}“", "Scene “{}”", report.scene), &report.problems.join("\n"));
                    }
                }
                Order::Tell if is_visible() => say(
                    &tf!("{NAME} läuft weiter", "{NAME} keeps running"),
                    t(
                        "Ein Klick auf das Symbol im Infobereich wechselt die Szene oder beendet das Programm.",
                        "A click on the icon in the system tray switches the scene or quits the program.",
                    ),
                ),
                Order::Tell => say(
                    &tf!("{NAME} läuft weiter", "{NAME} keeps running"),
                    t(
                        "Wenn Sie das Programm noch einmal starten, öffnet sich das Fenster wieder.",
                        "When you start the program once more, the window opens again.",
                    ),
                ),
            }
            // die Beschriftungen kommen beim Auffrischen neu
            refresh(icon.as_ref());
        }
    }
}

/// Führt, was `prepare` vorbereitet, in einem eigenen Thread aus, so oft jemand darum bittet. Wer das mehrmals tut, solange
/// es noch läuft, bekommt es danach nur einmal: Es sieht dann ohnehin alles auf einmal.
fn one_at_a_time<F: FnMut()>(prepare: impl FnOnce() -> F + Send + 'static) -> impl Fn() {
    let (ask, asked) = sync_channel(1);
    std::thread::spawn(move || {
        let mut run = prepare();
        asked.iter().for_each(|()| run());
    });
    move || {
        let _ = ask.try_send(());
    }
}

fn refresh(icon: Option<&Handle<Icon>>) {
    if let Some(icon) = icon {
        icon.update(Icon::look);
    }
}

/// Eine Meldung des Desktops.
pub fn say(title: &str, text: &str) {
    const SERVICE: &str = "org.freedesktop.Notifications";
    let send = || -> zbus::Result<u32> {
        let bus = bus().map_err(zbus::Error::Failure)?;
        let service = Proxy::new(bus, SERVICE, "/org/freedesktop/Notifications", SERVICE)?;
        let hints: HashMap<&str, Value> = HashMap::from([("desktop-entry", "sofaswitch".into())]);
        let actions: &[&str] = &[];
        service.call("Notify", &(NAME, 0u32, "sofaswitch", title, text, actions, hints, -1i32))
    };
    let _ = send();
}

pub enum Hotkeys {
    X11(Arc<keys::Grabs>),
    Portal(Option<portal::Session>),
    None,
}

impl Hotkeys {
    fn new(shared: &'static Shared) -> Self {
        if is_wayland() {
            if !portal::is_there() {
                return Hotkeys::None;
            }
            std::thread::spawn(move || {
                let _ = portal::listen(|pressed| {
                    if !shared.tray.paused.load(Relaxed) {
                        let scene = portal::scene_of(&shared.conf().scenes, pressed).cloned();
                        scene.into_iter().for_each(|scene| shared.switch(scene));
                    }
                });
            });
            return Hotkeys::Portal(None);
        }
        let Some(grabs) = keys::Grabs::new().map(Arc::new) else { return Hotkeys::None };
        let own = grabs.clone();
        std::thread::spawn(move || own.listen(|hotkey| shared.switch_by(hotkey)));
        Hotkeys::X11(grabs)
    }

    pub fn register(&mut self, shared: &Shared) {
        let scenes = shared.conf().scenes.clone();
        // Nein im Dialog des Desktops heißt: keines
        let all = || (0..scenes.len()).filter(|index| scenes[*index].hotkey.is_some()).collect();
        match self {
            Hotkeys::X11(grabs) if shared.tray.paused.load(Relaxed) => grabs.release(),
            Hotkeys::X11(grabs) => {
                shared.set_taken(grabs.register(&scenes.iter().map(|scene| scene.hotkey).collect::<Vec<_>>()));
            }
            Hotkeys::Portal(session) => {
                if let Some(old) = session.take() {
                    old.close();
                }
                let (new, missing) = portal::register(&scenes).unwrap_or_else(|error| {
                    complain(&format!("{}: {error}", t("Tastenkürzel", "Hotkeys")));
                    (None, all())
                });
                *session = new;
                shared.set_taken(missing);
            }
            Hotkeys::None => shared.set_taken(all()),
        }
    }
}

struct Icon {
    shared: &'static Shared,
    /// mit Beschriftung und ob sie gerade gilt
    scenes: Vec<(Scene, String, bool)>,
    autostart: bool,
    tip: String,
    pictures: Vec<ksni::Icon>,
}

impl Icon {
    fn new(shared: &'static Shared) -> Self {
        let mut icon = Icon { shared, scenes: Vec::new(), autostart: false, tip: String::new(), pictures: pictures() };
        icon.look();
        icon
    }

    /// Sieht nach, was gerade gilt.
    fn look(&mut self) {
        let (now, scenes) = (switch::now(), self.shared.conf().scenes.clone());
        self.tip = match scenes.iter().find(|scene| scene.is_active(&now)) {
            Some(scene) => format!("{NAME}: {}", scene.name),
            None => NAME.into(),
        };
        let text = |scene: &Scene| {
            let hotkey = scene.hotkey.map(|hotkey| format!("  ({})", hotkey.text(keys::name)));
            scene.name.clone() + &hotkey.unwrap_or_default()
        };
        self.scenes = scenes
            .into_iter()
            .map(|scene| {
                let (text, is_active) = (text(&scene), scene.is_active(&now));
                (scene, text, is_active)
            })
            .collect();
        self.autostart = autostart::is_on();
    }
}

/// Wie sie der Desktop haben will: Deckkraft zuerst.
fn pictures() -> Vec<ksni::Icon> {
    let Ok(image) = image::load_from_memory(include_bytes!("../../packaging/icon.png")) else { return Vec::new() };
    let sized = |size: u32| {
        let mut picture = image.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8();
        picture.pixels_mut().for_each(|pixel| pixel.0.rotate_right(1));
        ksni::Icon { width: size as i32, height: size as i32, data: picture.into_raw() }
    };
    [22, 32, 48, 64].map(sized).into()
}

impl ksni::Tray for Icon {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "sofaswitch".into()
    }

    fn title(&self) -> String {
        NAME.into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pictures.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.tip.clone(), ..Default::default() }
    }

    fn menu_about_to_show(&mut self) {
        self.look();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        // ein einzelner Unterstrich würde zur Kurzwahltaste
        let label = |text: &str| text.replace('_', "__");
        let mut all: Vec<MenuItem<Self>> = Vec::new();
        for (scene, text, active) in &self.scenes {
            // die aus dem Menü: Inzwischen kann sich die Liste geändert haben
            let scene = scene.clone();
            let activate = Box::new(move |icon: &mut Self| icon.shared.switch(scene.clone()));
            all.push(CheckmarkItem { label: label(text), checked: *active, activate, ..Default::default() }.into());
        }
        if self.scenes.is_empty() {
            all.push(
                StandardItem {
                    label: t("Noch keine Szene", "No scene yet").into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }
        all.push(MenuItem::Separator);
        if self.shared.can_undo() {
            let undo = Box::new(|icon: &mut Self| icon.shared.undo());
            let label = t("Letzten Wechsel rückgängig machen", "Undo last switch").into();
            let enabled = self.shared.is_undo_free();
            all.push(StandardItem { label, enabled, activate: undo, ..Default::default() }.into());
        }
        let edit = Box::new(|icon: &mut Self| icon.shared.show());
        all.push(
            StandardItem {
                label: t("Szenen bearbeiten …", "Edit scenes …").into(),
                activate: edit,
                ..Default::default()
            }
            .into(),
        );
        let look = Box::new(|icon: &mut Self| icon.shared.show_updates());
        all.push(StandardItem { label: look_for_updates().into(), activate: look, ..Default::default() }.into());
        let toggle = Box::new(|icon: &mut Self| match autostart::set(!icon.autostart) {
            Ok(()) => icon.autostart = !icon.autostart,
            Err(problem) => say(NAME, &problem),
        });
        let checked = self.autostart;
        all.push(CheckmarkItem { label: start_with().into(), checked, activate: toggle, ..Default::default() }.into());
        all.push(MenuItem::Separator);
        let quit = Box::new(|icon: &mut Self| {
            icon.shared.quit();
        });
        all.push(StandardItem { label: t("Beenden", "Quit").into(), activate: quit, ..Default::default() }.into());
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switch::fake::LONGEST;

    #[test]
    fn undo_is_locked_during_a_switch() {
        let conf = crate::scene::Conf::default();
        let shared: &'static Shared = Box::leak(Box::new(Shared::build(Default::default(), conf, channel().0)));
        let icon = Icon { shared, scenes: Vec::new(), autostart: false, tip: String::new(), pictures: Vec::new() };
        let is_free = || {
            let item = ksni::Tray::menu(&icon).into_iter().find_map(|item| match item {
                MenuItem::Standard(item) if item.label.contains("rückgängig") => Some(item.enabled),
                _ => None,
            });
            item.expect("der Eintrag fehlt")
        };
        shared.pose_wait(Scene::default());
        assert!(is_free());
        shared.pose_switch(Some("TV"));
        shared.pose_wait(Scene::default());
        assert!(!is_free());
    }

    /// Der Desktop fragt noch, und inzwischen speichert jemand dreimal: Danach soll er nicht noch dreimal fragen.
    #[test]
    fn several_changes_during_a_question_ask_only_once_more() {
        let ((began, begins), (answer, answers)) = (channel(), channel::<()>());
        let renew = one_at_a_time(move || {
            move || {
                began.send(()).unwrap();
                let _ = answers.recv_timeout(LONGEST);
            }
        });
        renew();
        begins.recv_timeout(LONGEST).unwrap();
        (0..3).for_each(|_| renew());
        drop(answer);
        begins.recv_timeout(LONGEST).unwrap();
        assert!(begins.recv_timeout(std::time::Duration::from_millis(200)).is_err());
    }
}
