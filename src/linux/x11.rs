//! Monitore, Fenster und Mauszeiger unter X11, für alle Desktops gleich.
use super::{edid, output_of};
use crate::layout::Monitor;
use crate::scene::{Area, Device};
use crate::text::tf;
use std::error::Error;
use std::sync::{Mutex, OnceLock};
use x11rb::connection::Connection;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, GetPropertyReply, Window as Id,
};
use x11rb::rust_connection::RustConnection;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        EDID,
        _NET_CLIENT_LIST_STACKING,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
    }
}

pub struct X11 {
    pub connection: RustConnection,
    pub root: Id,
    atoms: Atoms,
}

/// Eine Verbindung für das ganze Programm, mehrere Threads dürfen sie gleichzeitig benutzen.
pub fn x11() -> std::result::Result<&'static X11, String> {
    static X: OnceLock<std::result::Result<X11, String>> = OnceLock::new();
    X.get_or_init(|| {
        X11::connect()
            .map_err(|error| tf!("Die Bildschirme antworten nicht. ({error})", "The displays do not answer. ({error})"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// Ein Fenster und wo es steht, mit Rahmen.
pub struct Window {
    id: Id,
    area: Area,
    /// links, rechts, oben, unten
    frame: [i32; 4],
    maximized: bool,
    fullscreen: bool,
    resizable: bool,
}

/// Wo ein Fenster stand, bevor es umzog. Manche wachsen nur in ganzen Zeilen oder stoßen an ihre Mindestgröße, mit der
/// gerechnet würden sie bei jedem Hin und Her kleiner oder größer.
struct Origin {
    id: Id,
    /// Kennung und Fläche des alten Monitors
    screen: (String, Area),
    area: Area,
    /// Kennung des neuen Monitors und wohin es dort sollte
    to: String,
    sent: Area,
}

static ORIGINS: Mutex<Vec<Origin>> = Mutex::new(Vec::new());

impl Origin {
    /// Steht das Fenster noch dort, wohin es umzog? Dann gehört es zurück auf seinen alten Monitor.
    fn is_from(&self, window: &Window, on: &str) -> bool {
        // etwas mehr als eine Zeile oder ein Rahmen
        const NEAR: i32 = 48;
        let sides = |area: Area| [area.left, area.top, area.right, area.bottom];
        let is_near = sides(self.sent).iter().zip(sides(window.area)).all(|(sent, now)| (sent - now).abs() <= NEAR);
        self.id == window.id && self.to == on && (is_near || window.maximized || window.fullscreen)
    }

    /// Der alte Platz auf diesem Monitor. Mit einer anderen Auflösung passt er nicht mehr.
    fn back(&self, to: &Monitor) -> Option<Area> {
        let (id, old) = &self.screen;
        let is_same = *id == to.device.id && (old.width(), old.height()) == (to.area.width(), to.area.height());
        is_same.then(|| self.area.carried(*old, to.area))
    }
}

const REMOVE: u32 = 0;
const ADD: u32 = 1;

impl X11 {
    pub fn connect() -> Result<Self> {
        let (connection, screen) = RustConnection::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let atoms = Atoms::new(&connection)?.reply()?;
        Ok(X11 { connection, root, atoms })
    }

    fn monitors(&self) -> Result<Vec<Monitor>> {
        let x = &self.connection;
        let resources = x.randr_get_screen_resources_current(self.root)?.reply()?;
        let primary = x.randr_get_output_primary(self.root)?.reply()?.output;
        let mode_of = |id: u32| resources.modes.iter().find(|mode| mode.id == id);
        let mut all = Vec::new();
        for output in &resources.outputs {
            let info = x.randr_get_output_info(*output, resources.config_timestamp)?.reply()?;
            if info.connection != randr::Connection::CONNECTED {
                continue;
            }
            let edid = x.randr_get_output_property(*output, self.atoms.EDID, 0u32, 0, 64, false, false)?.reply()?.data;
            let connector = String::from_utf8_lossy(&info.name).into_owned();
            let id = edid::id(&edid).unwrap_or_default();
            let place = match info.crtc {
                0 => None,
                crtc => Some(x.randr_get_crtc_info(crtc, resources.config_timestamp)?.reply()?),
            };
            // aus: der erste ist der, den der Monitor selbst am liebsten hätte
            let mode = place.as_ref().map(|place| place.mode).or(info.modes.first().copied()).and_then(mode_of);
            let (width, height) = mode.map_or((1920, 1080), |mode| (mode.width, mode.height));
            let dots = |mode: &randr::ModeInfo| u64::from(mode.htotal) * u64::from(mode.vtotal);
            let area = place.as_ref().map_or((0, 0, width, height), |at| (at.x, at.y, at.width, at.height));
            let (left, top) = (i32::from(area.0), i32::from(area.1));
            all.push((
                *output,
                Monitor {
                    device: Device { id: format!("{connector}:{id}"), name: edid::name_or(Some(&edid), &connector) },
                    port: connector,
                    on: place.is_some(),
                    main: false,
                    area: Area { left, top, right: left + i32::from(area.2), bottom: top + i32::from(area.3) },
                    width: width.into(),
                    height: height.into(),
                    rate: mode.map_or(60_000, |mode| (u64::from(mode.dot_clock) * 1000 / dots(mode).max(1)) as u32),
                    // die vier Bits darunter stehen für 0, 90, 180 und 270 Grad
                    turned: place.map_or(0, |place| (u16::from(place.rotation) & 15).max(1).trailing_zeros()),
                    scale: 1.0,
                },
            ));
        }
        // ohne Hauptmonitor zählt für die Desktops der erste
        let main = all.iter().position(|(output, monitor)| *output == primary && monitor.on);
        let main = main.or_else(|| all.iter().position(|(_, monitor)| monitor.on));
        Ok(all
            .into_iter()
            .enumerate()
            .map(|(at, (_, monitor))| Monitor { main: Some(at) == main, ..monitor })
            .collect())
    }

    fn make_main(&self, connector: &str) -> Result<()> {
        let x = &self.connection;
        let resources = x.randr_get_screen_resources_current(self.root)?.reply()?;
        for output in resources.outputs {
            if x.randr_get_output_info(output, resources.config_timestamp)?.reply()?.name == connector.as_bytes() {
                return Ok(x.randr_set_output_primary(self.root, output)?.check()?);
            }
        }
        Err("nicht mehr da".into())
    }

    fn property(&self, window: Id, name: Atom) -> Result<GetPropertyReply> {
        Ok(self.connection.get_property(false, window, name, AtomEnum::ANY, 0, 4096)?.reply()?)
    }

    fn numbers(&self, window: Id, name: Atom) -> Vec<u32> {
        self.property(window, name).ok().and_then(|reply| Some(reply.value32()?.collect())).unwrap_or_default()
    }

    /// None für Leisten, den Schreibtisch und Fenster, die gerade zugehen.
    fn look_at(&self, id: Id) -> Option<Window> {
        let atoms = &self.atoms;
        let kinds = self.numbers(id, atoms._NET_WM_WINDOW_TYPE);
        if kinds.iter().any(|kind| [atoms._NET_WM_WINDOW_TYPE_DESKTOP, atoms._NET_WM_WINDOW_TYPE_DOCK].contains(kind)) {
            return None;
        }
        let size = self.connection.get_geometry(id).ok()?.reply().ok()?;
        let at = self.connection.translate_coordinates(id, self.root, 0, 0).ok()?.reply().ok()?;
        let frame = self.numbers(id, atoms._NET_FRAME_EXTENTS);
        let frame: [i32; 4] = std::array::from_fn(|side| frame.get(side).map_or(0, |width| *width as i32));
        let (left, top) = (i32::from(at.dst_x), i32::from(at.dst_y));
        let states = self.numbers(id, atoms._NET_WM_STATE);
        Some(Window {
            id,
            area: Area {
                left: left - frame[0],
                top: top - frame[2],
                right: left + i32::from(size.width) + frame[1],
                bottom: top + i32::from(size.height) + frame[3],
            },
            frame,
            maximized: [atoms._NET_WM_STATE_MAXIMIZED_HORZ, atoms._NET_WM_STATE_MAXIMIZED_VERT]
                .iter()
                .all(|state| states.contains(state)),
            fullscreen: states.contains(&atoms._NET_WM_STATE_FULLSCREEN),
            resizable: self.is_resizable(id),
        })
    }

    fn is_resizable(&self, id: Id) -> bool {
        let hints = self.numbers(id, AtomEnum::WM_NORMAL_HINTS.into());
        // Bit 4 und 5: kleinste und größte Größe sind angegeben
        let fixed = hints.len() > 8 && hints[0] & 0x30 == 0x30 && hints[5..7] == hints[7..9];
        !fixed
    }

    fn windows(&self) -> Vec<Window> {
        let ids = self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING);
        ids.into_iter().filter_map(|id| self.look_at(id)).collect()
    }

    /// Bittet die Fensterverwaltung, als käme die Bitte vom Nutzer selbst.
    fn ask(&self, window: Id, kind: Atom, data: [u32; 5]) -> Result<()> {
        let event = ClientMessageEvent::new(32, window, kind, data);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection.send_event(false, self.root, to, event)?;
        Ok(())
    }

    fn move_window(&self, window: &Window, from: &Monitor, to: &Monitor) -> Result<()> {
        const BY_USER: u32 = 2;
        let atoms = &self.atoms;
        let maximized = (atoms._NET_WM_STATE_MAXIMIZED_HORZ, atoms._NET_WM_STATE_MAXIMIZED_VERT);
        let state = |change, (one, two)| self.ask(window.id, atoms._NET_WM_STATE, [change, one, two, BY_USER, 0]);
        // so groß wie der Monitor lässt sich ein Fenster nicht verschieben
        if window.fullscreen {
            state(REMOVE, (atoms._NET_WM_STATE_FULLSCREEN, 0))?;
        }
        if window.maximized {
            state(REMOVE, maximized)?;
        }
        let mut origins = crate::shared::lock(&ORIGINS);
        let origin = origins.iter().find(|origin| origin.is_from(window, &from.device.id));
        let wanted = if window.maximized || window.fullscreen {
            to.area.middle()
        } else if let Some(back) = origin.and_then(|origin| origin.back(to)) {
            back
        } else if window.resizable {
            window.area.carried(from.area, to.area)
        } else {
            window.area.moved(window.area.carried(from.area, to.area).center(), to.area)
        };
        if from.device.id != to.device.id {
            // wieder daheim gehört es nirgendwo anders mehr hin
            let is_home = origin.is_some_and(|origin| origin.screen.0 == to.device.id);
            origins.retain(|origin| origin.id != window.id);
            if !is_home {
                origins.push(Origin {
                    id: window.id,
                    screen: (from.device.id.clone(), from.area),
                    area: window.area,
                    to: to.device.id.clone(),
                    sent: wanted,
                });
            }
        }
        let [left, right, top, bottom] = window.frame;
        let (width, height) = (wanted.width() - left - right, wanted.height() - top - bottom);
        // Der Platz zählt für das Fenster ohne Rahmen (10). Größe nur, wenn sie sich ändern lässt.
        let fields = if window.resizable { 0b1111 << 8 } else { 0b0011 << 8 };
        let flags = 10 | fields | BY_USER << 12;
        let place = [flags, (wanted.left + left) as u32, (wanted.top + top) as u32, width as u32, height as u32];
        self.ask(window.id, atoms._NET_MOVERESIZE_WINDOW, place)?;
        if window.maximized {
            state(ADD, maximized)?;
        }
        if window.fullscreen {
            state(ADD, (atoms._NET_WM_STATE_FULLSCREEN, 0))?;
        }
        Ok(())
    }

    /// Wohin ein Fenster gehört, das auf `from` stand.
    fn target<'a>(
        window: &Window,
        from: &Monitor,
        before: &[Monitor],
        now: &'a [Monitor],
        along: bool,
    ) -> Option<&'a Monitor> {
        let on = |all: &'a [Monitor], id: &str| all.iter().find(|monitor| monitor.on && monitor.device.id == id);
        if let Some(own) = on(now, &from.device.id).filter(|_| !(along && from.main)) {
            return Some(own);
        }
        // Sein alter Monitor ist gerade erst wieder angegangen, dann muss es nicht der Hauptmonitor sein.
        let was_on = |id: &str| before.iter().any(|monitor| monitor.on && monitor.device.id == id);
        let origins = crate::shared::lock(&ORIGINS);
        let origin = origins.iter().find(|origin| origin.is_from(window, &from.device.id));
        let home = origin.and_then(|origin| on(now, &origin.screen.0)).filter(|home| !was_on(&home.device.id));
        home.or_else(|| now.iter().find(|monitor| monitor.main))
    }

    fn place(&self, windows: &[Window], before: &[Monitor], now: &[Monitor], along: bool) -> Result<()> {
        crate::shared::lock(&ORIGINS).retain(|origin| windows.iter().any(|window| window.id == origin.id));
        for window in windows {
            let Some(from) = before.iter().find(|monitor| monitor.on && monitor.area.contains(window.area.center()))
            else {
                continue;
            };
            let Some(to) = Self::target(window, from, before, now, along) else { continue };
            // Wer bleibt, steht meist schon richtig. Manche Desktops verschieben nach einem Wechsel aber selbst welche.
            let is_there = from.device.id == to.device.id
                && self.look_at(window.id).is_none_or(|now| now.area == window.area.carried(from.area, to.area));
            if !is_there {
                self.move_window(window, from, to)?;
            }
        }
        Ok(self.connection.flush()?)
    }

    fn move_pointer(&self, (x, y): (i32, i32)) -> Result<()> {
        Ok(self.connection.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x as i16, y as i16)?.check()?)
    }
}

pub fn monitors() -> std::result::Result<Vec<Monitor>, String> {
    x11()?.monitors().map_err(|error| {
        tf!("Die Monitore ließen sich nicht abfragen. ({error})", "The displays could not be read. ({error})")
    })
}

/// Was `xrandr` tun soll. Wer schon richtig läuft, bekommt nur seinen Platz genannt.
fn orders(now: &[Monitor], wanted: &[Monitor]) -> Vec<String> {
    const TURNS: [&str; 4] = ["normal", "left", "inverted", "right"];
    let mut all = Vec::new();
    for (now, wanted) in now.iter().zip(wanted) {
        let mut add = |parts: &[&str]| all.extend(parts.iter().map(|part| (*part).to_owned()));
        add(&["--output", &wanted.port]);
        if !wanted.on {
            add(&["--off"]);
            continue;
        }
        if !now.on || !now.shows_like(wanted) {
            add(&["--mode", &format!("{}x{}", wanted.width, wanted.height)]);
            add(&["--rate", &format!("{:.2}", f64::from(wanted.rate) / 1000.0)]);
            add(&["--rotate", TURNS[wanted.turned as usize % TURNS.len()]]);
        }
        add(&["--pos", &format!("{}x{}", wanted.area.left, wanted.area.top)]);
        if wanted.main {
            add(&["--primary"]);
        }
    }
    all
}

pub fn apply(now: &[Monitor], wanted: &[Monitor]) -> std::result::Result<(), String> {
    let stays = |now: &Monitor, wanted: &Monitor| {
        now.on == wanted.on && (!now.on || now.area == wanted.area && now.shows_like(wanted))
    };
    // nur ein anderer Hauptmonitor: Das geht ohne Flackern
    if let Some(main) = wanted.iter().find(|monitor| monitor.main)
        && now.iter().zip(wanted).all(|(now, wanted)| stays(now, wanted))
    {
        let done = x11()?.make_main(&main.port);
        return done.map_err(|error| {
            tf!(
                "Der Hauptmonitor ließ sich nicht wechseln. ({error})",
                "The main display could not be changed. ({error})"
            )
        });
    }
    output_of("xrandr", &orders(now, wanted).iter().map(String::as_str).collect::<Vec<_>>()).map(|_| ())
}

/// Alle Fenster mit ihrem Platz, vor dem Wechsel zu fragen.
pub fn windows() -> Vec<Window> {
    x11().map(X11::windows).unwrap_or_default()
}

/// Stellt jedes Fenster an seinen Platz: die vom alten Hauptmonitor auf den neuen, wenn sie mitkommen sollen, und die von
/// einem Monitor, der ausging, dorthin, wo sie hergekommen sind.
pub fn place(windows: &[Window], before: &[Monitor], now: &[Monitor], along: bool) -> std::result::Result<(), String> {
    let done = x11()?.place(windows, before, now, along);
    done.map_err(|error| {
        tf!("Die Fenster ließen sich nicht verschieben. ({error})", "The windows could not be moved. ({error})")
    })
}

pub fn move_pointer(to: (i32, i32)) {
    if let Ok(x) = x11() {
        let _ = x.move_pointer(to);
    }
}

#[cfg(test)]
pub fn places() -> Vec<(isize, Area)> {
    windows().iter().map(|window| (window.id as isize, window.area)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, left: i32, right: i32) -> Monitor {
        Monitor {
            device: Device { id: name.into(), name: name.into() },
            port: name.into(),
            on: true,
            area: Area { left, top: 0, right, bottom: 1080 },
            width: (right - left) as u32,
            height: 1080,
            rate: 59_940,
            scale: 1.0,
            ..Default::default()
        }
    }

    fn window(area: Area) -> Window {
        Window { id: 7, area, frame: [0; 4], maximized: false, fullscreen: false, resizable: true }
    }

    #[test]
    fn a_window_only_goes_back_when_nobody_has_moved_it() {
        let area = |left, right| Area { left, top: 0, right, bottom: 500 };
        let (home, tv) = (monitor("PC", 0, 1280), monitor("TV", 1280, 3200));
        let screen = ("PC".into(), home.area);
        let origin = Origin { id: 7, screen, area: area(100, 500), to: "TV".into(), sent: area(1430, 2030) };
        // es wuchs nur in ganzen Zeichen
        assert!(origin.is_from(&window(area(1430, 2024)), "TV"));
        assert!(!origin.is_from(&Window { id: 8, ..window(area(1430, 2024)) }, "TV"));
        assert!(!origin.is_from(&window(area(1600, 2200)), "TV"));
        assert!(!origin.is_from(&window(area(1430, 2024)), "Side"));
        assert!(origin.is_from(&Window { maximized: true, ..window(tv.area) }, "TV"));
        // Der Monitor liegt inzwischen woanders, der Platz darauf bleibt derselbe
        assert_eq!(origin.back(&monitor("PC", 1000, 2280)), Some(area(1100, 1500)));
        assert_eq!(origin.back(&tv), None);
        assert_eq!(origin.back(&monitor("PC", 0, 1920)), None);
    }

    #[test]
    fn what_xrandr_is_told() {
        let desk = [Monitor { main: true, ..monitor("DP-1", 0, 1920) }, monitor("HDMI-1", 1920, 3840)];
        let mut tv = desk.clone();
        (tv[0].on, tv[0].main) = (false, false);
        (tv[1].main, tv[1].area) = (true, desk[1].area.shifted(-1920, 0));
        assert_eq!(orders(&desk, &tv).join(" "), "--output DP-1 --off --output HDMI-1 --pos 0x0 --primary");
        assert_eq!(
            orders(&tv, &desk).join(" "),
            "--output DP-1 --mode 1920x1080 --rate 59.94 --rotate normal --pos 0x0 --primary \
             --output HDMI-1 --pos 1920x0"
        );
    }
}
