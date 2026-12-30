//! Monitore, Fenster und Mauszeiger unter X11, für alle Desktops gleich.
use super::display::Monitor;
use super::edid;
use crate::scene::{Area, Device};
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
    X.get_or_init(|| X11::connect().map_err(|error| format!("Die Bildschirme antworten nicht. ({error})")))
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

/// Wo ein Fenster stand, bevor es mit umzog. Manche wachsen nur in ganzen Zeilen oder stoßen an ihre Mindestgröße, mit
/// der gerechnet würden sie bei jedem Hin und Her kleiner oder größer.
struct Origin {
    id: Id,
    screen: Area,
    area: Area,
    /// wohin es sollte
    sent: Area,
}

static ORIGINS: Mutex<Vec<Origin>> = Mutex::new(Vec::new());

impl Origin {
    /// Der alte Platz, falls das Fenster dorthin zurückkehrt und seitdem niemand es bewegt hat.
    fn back(&self, id: Id, now: Area, to: Area) -> Option<Area> {
        // etwas mehr als eine Zeile oder ein Rahmen
        const NEAR: i32 = 48;
        let sides = |area: Area| [area.left, area.top, area.right, area.bottom];
        let is_near = sides(self.sent).iter().zip(sides(now)).all(|(sent, now)| (sent - now).abs() <= NEAR);
        (self.id == id && self.screen == to && is_near).then_some(self.area)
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
        let mut all = Vec::new();
        for output in resources.outputs {
            let info = x.randr_get_output_info(output, resources.config_timestamp)?.reply()?;
            if info.crtc == 0 || info.connection != randr::Connection::CONNECTED {
                continue;
            }
            let place = x.randr_get_crtc_info(info.crtc, resources.config_timestamp)?.reply()?;
            let edid = x.randr_get_output_property(output, self.atoms.EDID, 0u32, 0, 64, false, false)?.reply()?.data;
            let connector = String::from_utf8_lossy(&info.name).into_owned();
            let id = edid::id(&edid).unwrap_or_default();
            let (left, top) = (i32::from(place.x), i32::from(place.y));
            all.push((
                output,
                Monitor {
                    device: Device { id: format!("{connector}:{id}"), name: edid::name_or(Some(&edid), &connector) },
                    connector,
                    area: Area {
                        left,
                        top,
                        right: left + i32::from(place.width),
                        bottom: top + i32::from(place.height),
                    },
                    main: false,
                },
            ));
        }
        // ohne Hauptmonitor zählt für die Desktops der erste
        let main = all.iter().position(|(output, _)| *output == primary).unwrap_or(0);
        Ok(all.into_iter().enumerate().map(|(at, (_, monitor))| Monitor { main: at == main, ..monitor }).collect())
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

    /// Ohne `to` bleibt das Fenster auf seinem Monitor.
    fn move_window(&self, window: &Window, from: Area, to: Option<Area>) -> Result<()> {
        const BY_USER: u32 = 2;
        let atoms = &self.atoms;
        let maximized = (atoms._NET_WM_STATE_MAXIMIZED_HORZ, atoms._NET_WM_STATE_MAXIMIZED_VERT);
        let state = |change, (one, two)| self.ask(window.id, atoms._NET_WM_STATE, [change, one, two, BY_USER, 0]);
        let to = to.unwrap_or(from);
        // so groß wie der Monitor lässt sich ein Fenster nicht verschieben
        if window.fullscreen {
            state(REMOVE, (atoms._NET_WM_STATE_FULLSCREEN, 0))?;
        }
        if window.maximized {
            state(REMOVE, maximized)?;
        }
        let mut origins = crate::shared::lock(&ORIGINS);
        let back = origins.iter().find_map(|origin| origin.back(window.id, window.area, to));
        let wanted = if let Some(back) = back {
            back
        } else if window.maximized || window.fullscreen {
            to.middle()
        } else if window.resizable {
            window.area.carried(from, to)
        } else {
            window.area.moved(window.area.carried(from, to).center(), to)
        };
        if from != to {
            origins.retain(|origin| origin.id != window.id);
            origins.push(Origin { id: window.id, screen: from, area: window.area, sent: wanted });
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

    fn place(&self, windows: &[Window], from: Area, to: Area, others: &[Area]) -> Result<()> {
        crate::shared::lock(&ORIGINS).retain(|origin| windows.iter().any(|window| window.id == origin.id));
        for window in windows {
            if from.contains(window.area.center()) {
                self.move_window(window, from, Some(to))?;
            } else if self.look_at(window.id).is_some_and(|now| now.area != window.area)
                && let Some(own) = others.iter().find(|area| area.contains(window.area.center()))
            {
                // Cinnamon verschiebt nach einem Wechsel manchmal selbst welche
                self.move_window(window, *own, None)?;
            }
        }
        Ok(self.connection.flush()?)
    }
    fn move_pointer(&self, (x, y): (i32, i32)) -> Result<()> {
        Ok(self.connection.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x as i16, y as i16)?.check()?)
    }
}

pub fn monitors() -> std::result::Result<Vec<Monitor>, String> {
    x11()?.monitors().map_err(|error| format!("Die Monitore ließen sich nicht abfragen. ({error})"))
}

pub fn make_main(connector: &str) -> std::result::Result<(), String> {
    let done = x11()?.make_main(connector);
    done.map_err(|error| format!("Der Hauptmonitor ließ sich nicht wechseln. ({error})"))
}

/// Alle Fenster mit ihrem Platz, vor dem Wechsel zu fragen.
pub fn windows() -> Vec<Window> {
    x11().map(X11::windows).unwrap_or_default()
}

/// Die Fenster, die auf `from` standen, kommen im selben Verhältnis nach `to`. Alle anderen bleiben auf ihrem Monitor.
pub fn place(windows: &[Window], from: Area, to: Area, others: &[Area]) -> std::result::Result<(), String> {
    let done = x11()?.place(windows, from, to, others);
    done.map_err(|error| format!("Die Fenster ließen sich nicht verschieben. ({error})"))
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

    #[test]
    fn a_window_only_goes_back_when_nobody_has_moved_it() {
        let area = |left, right| Area { left, top: 0, right, bottom: 500 };
        let (home, tv) = (area(0, 1280), area(1280, 3200));
        let origin = Origin { id: 7, screen: home, area: area(100, 500), sent: area(1430, 2030) };
        // es wuchs nur in ganzen Zeichen
        assert_eq!(origin.back(7, area(1430, 2024), home), Some(area(100, 500)));
        assert_eq!(origin.back(8, area(1430, 2024), home), None);
        assert_eq!(origin.back(7, area(1600, 2200), home), None);
        assert_eq!(origin.back(7, area(1430, 2024), tv), None);
    }
}
