//! Bringt die offenen Fenster und den Mauszeiger auf den neuen Hauptmonitor.
//!
//! Vor dem Wechsel merkt sich [`Windows::remember`], welches Fenster wo steht. Danach stellt [`Windows::place`] jedes an
//! seinen Platz: die vom alten Hauptmonitor auf den neuen, alle anderen zurück auf ihren Monitor. Auf das, was Windows
//! dabei selbst verschiebt, ist kein Verlass.
use super::display::{Screen, area, gdi_of, main_screen, screens};
use crate::scene::Area;
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement,
    GetWindowRect, IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SW_SHOWMAXIMIZED,
    SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetCursorPos, SetForegroundWindow,
    SetWindowPlacement, SetWindowPos, WINDOWPLACEMENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};
use windows::core::BOOL;

/// gehören zur Oberfläche von Windows
const SHELL: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

#[derive(Clone, Copy, PartialEq)]
enum State {
    Normal,
    Maximized,
    Minimized,
}

struct Window {
    handle: HWND,
    state: State,
    resizable: bool,
    screen: Screen,
    rect: Area,
    placement: WINDOWPLACEMENT,
}

/// Wo ein Fenster stand, bevor es umzog. Auf einem Fernseher mit starker Skalierung stößt manches an seine
/// Mindestgröße. Rechnete der Weg zurück mit dieser Größe, würde es mit jedem Wechsel größer.
struct Origin {
    handle: isize,
    screen: Screen,
    rect: Area,
    /// die Kennung des Monitors, auf den es kam
    to: String,
    /// wo es nach dem Umzug stand
    arrived: Area,
}

static ORIGINS: Mutex<Vec<Origin>> = Mutex::new(Vec::new());

impl Origin {
    /// Steht das Fenster noch dort, wohin es umzog? Dann gehört es zurück auf seinen alten Monitor.
    fn is_from(&self, window: &Window) -> bool {
        let moved = window.state == State::Normal && self.arrived != window.rect;
        self.handle == window.handle.0 as isize && self.to == window.screen.id && !moved
    }

    /// Der alte Platz auf diesem Monitor. Mit einer anderen Auflösung passt er nicht mehr.
    fn back(&self, to: &Screen) -> Option<Area> {
        let (old, new) = (self.screen.whole, to.whole);
        let is_same = self.screen.id == to.id && (old.width(), old.height()) == (new.width(), new.height());
        is_same.then(|| self.rect.carried(old, new))
    }
}

pub struct Windows {
    /// das oberste zuerst
    all: Vec<Window>,
    front: HWND,
    main: Option<Screen>,
    screens: Vec<Screen>,
}

fn rect(handle: HWND) -> Option<Area> {
    let mut rect = RECT::default();
    // SAFETY: `rect` lebt länger als der Aufruf; ein Fenster, das weg ist, gibt einen Fehler
    unsafe { GetWindowRect(handle, &mut rect) }.ok().map(|()| area(rect))
}

fn screen_of(handle: HWND, screens: &[Screen]) -> Option<&Screen> {
    // SAFETY: ohne Zeiger
    let gdi = gdi_of(unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONULL) })?;
    screens.iter().find(|screen| screen.gdi == gdi)
}

/// Fenster auf anderen virtuellen Desktops und schlafende Apps sind sichtbar, aber verhüllt.
// ponytail: die auf anderen virtuellen Desktops bleiben, wo Windows sie lässt
fn is_cloaked(handle: HWND) -> bool {
    let mut cloaked = 0u32;
    let size = size_of_val(&cloaked) as u32;
    // SAFETY: `size` ist die Größe von `cloaked`
    let read = unsafe { DwmGetWindowAttribute(handle, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size) };
    read.is_ok() && cloaked != 0
}

fn look_at(handle: HWND, screens: &[Screen]) -> Option<Window> {
    // SAFETY: nur Abfragen; `class` und `placement` leben länger als die Aufrufe
    unsafe {
        let (style, more) =
            (GetWindowLongPtrW(handle, GWL_STYLE) as u32, GetWindowLongPtrW(handle, GWL_EXSTYLE) as u32);
        let aside = more & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
        if !IsWindowVisible(handle).as_bool() || aside || is_cloaked(handle) || IsHungAppWindow(handle).as_bool() {
            return None;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(handle, &mut class) as usize;
        if SHELL.contains(&String::from_utf16_lossy(&class[..length]).as_str()) {
            return None;
        }
        let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(handle, &mut placement).ok()?;
        let state = if IsIconic(handle).as_bool() {
            State::Minimized
        } else if IsZoomed(handle).as_bool() {
            State::Maximized
        } else {
            State::Normal
        };
        let rect = rect(handle)?;
        if state == State::Normal && (rect.width() == 0 || rect.height() == 0) {
            return None;
        }
        Some(Window {
            handle,
            state,
            resizable: style & WS_THICKFRAME.0 != 0,
            screen: screen_of(handle, screens)?.clone(),
            rect,
            placement,
        })
    }
}

impl Windows {
    pub fn remember() -> Self {
        unsafe extern "system" fn add(handle: HWND, all: LPARAM) -> BOOL {
            // SAFETY: `all` ist die Liste unten, und der Aufruf kommt nur, solange EnumWindows läuft
            unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(handle);
            true.into()
        }
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: `add` passt zur erwarteten Signatur und schreibt nur in `all`
        let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
        let screens = screens();
        let main = main_screen().and_then(|main| screens.iter().find(|screen| screen.gdi == main.gdi).cloned());
        Windows {
            all: all.into_iter().filter_map(|handle| look_at(handle, &screens)).collect(),
            // SAFETY: ohne Argumente
            front: unsafe { GetForegroundWindow() },
            main,
            screens,
        }
    }

    #[cfg(test)]
    pub fn places(&self) -> Vec<(isize, Area)> {
        self.all.iter().map(|window| (window.handle.0 as isize, window.rect)).collect()
    }

    /// Nach dem Wechsel. Ohne `along` bleibt jedes Fenster auf seinem Monitor, solange der noch an ist.
    pub fn place(&self, along: bool) {
        let screens = screens();
        let Some(new_main) = main_screen().and_then(|main| screens.iter().find(|screen| screen.gdi == main.gdi)) else {
            return;
        };
        let mut origins = ORIGINS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut moved = Vec::new();
        let mut raised = false;
        // von unten nach oben: Maximieren holt ein Fenster nach vorn, so bleibt die Reihenfolge
        for window in self.all.iter().rev() {
            // SAFETY: nur eine Abfrage
            if !unsafe { IsWindow(Some(window.handle)) }.as_bool() {
                continue;
            }
            let was_on_main = self.main.as_ref().is_some_and(|main| main.id == window.screen.id);
            let own = screens.iter().find(|screen| screen.id == window.screen.id);
            let origin = origins.iter().find(|origin| origin.is_from(window));
            // Sein alter Monitor ist gerade erst wieder angegangen, dann muss es nicht der Hauptmonitor sein.
            let home = origin.and_then(|origin| screens.iter().find(|screen| screen.id == origin.screen.id));
            let home = home.filter(|home| !self.screens.iter().any(|screen| screen.id == home.id));
            let to = match own {
                Some(own) if !(along && was_on_main) => own,
                _ => home.unwrap_or(new_main),
            };
            // wieder daheim gehört es nirgendwo anders mehr hin
            let is_home = origin.is_some_and(|origin| origin.screen.id == to.id);
            raised |= window.place(to, origin.and_then(|origin| origin.back(to)), &screens);
            if to.id != window.screen.id {
                moved.push((window, to.id.clone(), is_home));
            }
        }
        // SAFETY: nur eine Abfrage
        origins.retain(|origin| unsafe { IsWindow(Some(HWND(origin.handle as *mut _))) }.as_bool());
        // erst jetzt, wenn alle Fenster ihre Größe angepasst haben
        for (window, to, is_home) in moved {
            let handle = window.handle.0 as isize;
            origins.retain(|origin| origin.handle != handle);
            if !is_home && let Some(arrived) = rect(window.handle) {
                origins.push(Origin { handle, screen: window.screen.clone(), rect: window.rect, to, arrived });
            }
        }
        if raised && !self.front.is_invalid() {
            // SAFETY: ohne Zeiger; ist das Fenster weg, passiert nichts
            let _ = unsafe { SetForegroundWindow(self.front) };
        }
    }
}

impl Window {
    /// Sagt, ob das Fenster dabei nach vorn gekommen ist. Fenster von Programmen mit Administratorrechten lässt Windows
    /// nicht verschieben, die bleiben, wo sie sind.
    fn place(&self, to: &Screen, back: Option<Area>, screens: &[Screen]) -> bool {
        match self.state {
            State::Normal => {
                self.place_normal(to, back);
                false
            }
            // Windows hat es schon selbst richtig gemacht
            State::Maximized if screen_of(self.handle, screens).is_some_and(|now| now.gdi == to.gdi) => false,
            State::Maximized => {
                self.set_placement(to, SW_SHOWNOACTIVATE.0);
                self.set_placement(to, SW_SHOWMAXIMIZED.0);
                true
            }
            State::Minimized => {
                self.set_placement(to, SW_SHOWMINNOACTIVE.0);
                false
            }
        }
    }

    fn place_normal(&self, to: &Screen, back: Option<Area>) {
        // zweimal: Kommt ein Fenster auf einen Monitor mit anderer Skalierung, ändert es danach selbst seine Größe
        for _ in 0..2 {
            let wanted = if let Some(back) = back {
                back
            } else if self.rect == self.screen.whole {
                to.whole // Vollbild ohne Rahmen, etwa ein Spiel
            } else {
                self.rect.carried(self.screen.work, to.work)
            };
            let (wanted, keep) = if self.resizable || self.rect == self.screen.whole {
                (wanted, Default::default())
            } else {
                (rect(self.handle).unwrap_or(self.rect).moved(wanted.center(), to.work), SWP_NOSIZE)
            };
            if rect(self.handle) == Some(wanted) {
                return;
            }
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | keep;
            // SAFETY: ohne Zeiger
            let _ = unsafe {
                SetWindowPos(self.handle, None, wanted.left, wanted.top, wanted.width(), wanted.height(), flags)
            };
        }
    }

    /// Der Platz, den das Fenster hat, wenn es weder maximiert noch minimiert ist.
    // ponytail: zählt ab der Arbeitsfläche, das ist nur bei einer Taskleiste oben oder links nicht dasselbe
    fn set_placement(&self, to: &Screen, show: i32) {
        let old = area(self.placement.rcNormalPosition);
        let new = if self.screen.work.contains(old.center()) {
            old.carried(self.screen.work, to.work)
        } else {
            to.work.middle()
        };
        let mut placement = self.placement;
        placement.showCmd = show as u32;
        placement.rcNormalPosition = RECT { left: new.left, top: new.top, right: new.right, bottom: new.bottom };
        // SAFETY: `placement` lebt länger als der Aufruf, die Länge steht von GetWindowPlacement darin
        let _ = unsafe { SetWindowPlacement(self.handle, &placement) };
    }
}

/// Setzt den Mauszeiger in die Mitte des Hauptmonitors.
pub fn pointer_to_main() {
    if let Some(main) = main_screen() {
        let (x, y) = main.whole.center();
        // SAFETY: ohne Zeiger
        let _ = unsafe { SetCursorPos(x, y) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_only_goes_back_when_nobody_has_moved_it() {
        let screen = |id: &str, left: i32, width: i32| {
            let whole = Area { left, top: 0, right: left + width, bottom: 1440 };
            Screen { gdi: id.into(), id: id.into(), whole, work: whole }
        };
        let window = |handle: isize, on: &str, rect: Area, state: State| Window {
            handle: HWND(handle as *mut _),
            state,
            resizable: true,
            screen: screen(on, 2560, 3840),
            rect,
            placement: Default::default(),
        };
        let small = Area { left: 100, top: 100, right: 500, bottom: 400 };
        let arrived = Area { left: 2700, top: 150, right: 3650, bottom: 800 };
        let origin = Origin { handle: 7, screen: screen("PC", 0, 2560), rect: small, to: "TV".into(), arrived };
        assert!(origin.is_from(&window(7, "TV", arrived, State::Normal)));
        assert!(!origin.is_from(&window(8, "TV", arrived, State::Normal)));
        assert!(!origin.is_from(&window(7, "TV", small, State::Normal)));
        assert!(!origin.is_from(&window(7, "Side", arrived, State::Normal)));
        // maximiert oder minimiert sagt der Platz nichts
        assert!(origin.is_from(&window(7, "TV", small, State::Maximized)));
        // Der Monitor liegt inzwischen woanders, der Platz darauf bleibt derselbe
        assert_eq!(origin.back(&screen("PC", 1000, 2560)), Some(small.shifted(1000, 0)));
        assert_eq!(origin.back(&screen("TV", 0, 2560)), None);
        assert_eq!(origin.back(&screen("PC", 0, 1920)), None);
    }
}
