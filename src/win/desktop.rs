//! Bringt die offenen Fenster und den Mauszeiger auf den neuen Hauptmonitor.
//!
//! Vor dem Wechsel merkt sich [`Windows::remember`], welches Fenster wo steht. Danach stellt [`Windows::place`] jedes an
//! seinen Platz: die vom alten Hauptmonitor auf den neuen, alle anderen zurück auf ihren Monitor. Auf das, was Windows
//! dabei selbst verschiebt, ist kein Verlass.
use super::display::{Screen, area, gdi_of, main_screen, screens};
use super::within;
use crate::scene::Area;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement,
    GetWindowRect, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
    SetCursorPos, SetForegroundWindow, SetWindowPlacement, SetWindowPos, WINDOWPLACEMENT, WM_NULL, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_THICKFRAME,
};
use windows::core::BOOL;

/// gehören zur Oberfläche von Windows
const SHELL: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

/// So lange darf ein fremdes Fenster zum Umziehen brauchen. Danach geht es ohne es weiter.
const ANSWERS: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq)]
enum State {
    Normal,
    Maximized,
    Minimized,
}

#[derive(Clone)]
struct Window {
    /// als Zahl, damit sie in einen anderen Thread darf
    handle: isize,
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

/// Zählt die Wechsel.
static ROUND: AtomicU32 = AtomicU32::new(0);

fn next_round() {
    ROUND.fetch_add(1, Relaxed);
}

static ORIGINS: Mutex<Vec<Origin>> = Mutex::new(Vec::new());

impl Origin {
    /// Steht das Fenster noch dort, wohin es umzog? Dann gehört es zurück auf seinen alten Monitor.
    fn is_from(&self, window: &Window) -> bool {
        let moved = window.state == State::Normal && self.arrived != window.rect;
        self.handle == window.handle && self.to == window.screen.id && !moved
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

fn hwnd(handle: isize) -> HWND {
    HWND(handle as *mut _)
}

fn rect(handle: isize) -> Option<Area> {
    let mut rect = RECT::default();
    // SAFETY: `rect` lebt länger als der Aufruf; ein Fenster, das weg ist, gibt einen Fehler
    unsafe { GetWindowRect(hwnd(handle), &mut rect) }.ok().map(|()| area(rect))
}

fn is_open(handle: isize) -> bool {
    // SAFETY: nur eine Abfrage
    unsafe { IsWindow(Some(hwnd(handle))) }.as_bool()
}

/// Der Thread, dem ein Fenster gehört.
fn thread_of(handle: isize) -> u32 {
    // SAFETY: ohne Zeiger; ein Fenster, das weg ist, gibt 0
    unsafe { GetWindowThreadProcessId(hwnd(handle), None) }
}

fn screen_of(handle: isize, screens: &[Screen]) -> Option<&Screen> {
    // SAFETY: ohne Zeiger
    let gdi = gdi_of(unsafe { MonitorFromWindow(hwnd(handle), MONITOR_DEFAULTTONULL) })?;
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
        let handle = handle.0 as isize;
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
        next_round();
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
        self.all.iter().map(|window| (window.handle, window.rect)).collect()
    }

    /// Wohin ein Fenster nach dem Wechsel gehört. None heißt, auf den neuen Hauptmonitor.
    fn target<'a>(
        &self,
        window: &Window,
        origin: Option<&Origin>,
        screens: &'a [Screen],
        along: bool,
    ) -> Option<&'a Screen> {
        let find = |id: &str| screens.iter().find(|screen| screen.id == id);
        let was_on_main = self.main.as_ref().is_some_and(|main| main.id == window.screen.id);
        let own = find(&window.screen.id).filter(|_| !(along && was_on_main));
        // Sein alter Monitor ist gerade erst wieder angegangen, dann muss es nicht der Hauptmonitor sein.
        let is_new = |home: &&Screen| !self.screens.iter().any(|screen| screen.id == home.id);
        own.or_else(|| find(&origin?.screen.id).filter(is_new))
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
        // Threads, deren Fenster nicht antworten: Auf deren andere Fenster wartet niemand noch einmal.
        let mut stuck = Vec::new();
        // von unten nach oben: Maximieren holt ein Fenster nach vorn, so bleibt die Reihenfolge
        for window in self.all.iter().rev().filter(|window| is_open(window.handle)) {
            let origin = origins.iter().find(|origin| origin.is_from(window));
            let to = self.target(window, origin, &screens, along).unwrap_or(new_main);
            // wieder daheim gehört es nirgendwo anders mehr hin
            let is_home = origin.is_some_and(|origin| origin.screen.id == to.id);
            let is_there = screen_of(window.handle, &screens).is_some_and(|now| now.gdi == to.gdi);
            let thread = thread_of(window.handle);
            if !stuck.contains(&thread) {
                match window.place_in_time(to, origin.and_then(|origin| origin.back(to)), is_there) {
                    Some(is_raised) => raised |= is_raised,
                    None => stuck.push(thread),
                }
            }
            if to.id != window.screen.id {
                moved.push((window, to.id.clone(), is_home));
            }
        }
        origins.retain(|origin| is_open(origin.handle));
        // erst jetzt, wenn alle Fenster ihre Größe angepasst haben
        for (window, to, is_home) in moved {
            let handle = window.handle;
            origins.retain(|origin| origin.handle != handle);
            if !is_home && let Some(arrived) = rect(handle) {
                origins.push(Origin { handle, screen: window.screen.clone(), rect: window.rect, to, arrived });
            }
        }
        if raised && !self.front.is_invalid() {
            let front = self.front.0 as isize;
            // SAFETY: ohne Zeiger; ist das Fenster weg, passiert nichts
            within(ANSWERS, move || unsafe { SetForegroundWindow(hwnd(front)) });
        }
    }
}

impl Window {
    /// None, wenn das Fenster nicht antwortet. Es zieht dann um, sobald es wieder antwortet, außer inzwischen gab es
    /// schon den nächsten Wechsel, etwa den Weg zurück.
    fn place_in_time(&self, to: &Screen, back: Option<Area>, is_there: bool) -> Option<bool> {
        let (window, to, round) = (self.clone(), to.clone(), ROUND.load(Relaxed));
        within(ANSWERS, move || {
            // SAFETY: ohne Zeiger; kehrt zurück, sobald das fremde Programm die leere Nachricht abgeholt hat
            unsafe { SendMessageW(hwnd(window.handle), WM_NULL, None, None) };
            ROUND.load(Relaxed) == round && window.place(&to, back, is_there)
        })
    }

    /// Sagt, ob das Fenster dabei nach vorn gekommen ist. Fenster von Programmen mit Administratorrechten lässt Windows
    /// nicht verschieben, die bleiben, wo sie sind.
    fn place(&self, to: &Screen, back: Option<Area>, is_there: bool) -> bool {
        match self.state {
            State::Normal => {
                self.place_normal(to, back);
                false
            }
            // Windows hat es schon selbst richtig gemacht
            State::Maximized if is_there => false,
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
                SetWindowPos(hwnd(self.handle), None, wanted.left, wanted.top, wanted.width(), wanted.height(), flags)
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
        let _ = unsafe { SetWindowPlacement(hwnd(self.handle), &placement) };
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
    use std::time::Instant;

    /// Fenster eines Programms, das so lange nicht antwortet. Zu sehen sind sie nie: Sie gehören zu einem eigenen Desktop,
    /// den niemand anzeigt.
    fn hung<const N: usize>(time: Duration) -> [Window; N] {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, GetMessageW, WS_POPUP};
        use windows::core::{HSTRING, PCWSTR, w};
        // nur für diese Tests, dafür lohnt sich kein weiteres Merkmal in Cargo.toml
        #[link(name = "user32")]
        unsafe extern "system" {
            fn CreateDesktopW(name: PCWSTR, _: usize, _: usize, flags: u32, access: u32, _: usize) -> isize;
            fn SetThreadDesktop(desktop: isize) -> BOOL;
        }
        let (made, is_made) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // je Test ein eigener, sonst kämen sie sich beim Anlegen in die Quere
            let name = HSTRING::from(format!("SofaSwitchTest{N}"));
            // SAFETY: alle Texte enden mit 0; Desktop und Fenster verschwinden mit dem Test
            unsafe {
                let name = PCWSTR(name.as_ptr());
                assert!(SetThreadDesktop(CreateDesktopW(name, 0, 0, 0, 0x1000_0000, 0)).as_bool());
                made.send([(); N].map(|()| {
                    let (style, class) = (Default::default(), w!("STATIC"));
                    let window = CreateWindowExW(style, class, name, WS_POPUP, 0, 0, 50, 50, None, None, None, None);
                    window.unwrap().0 as isize
                }))
                .unwrap();
                std::thread::sleep(time);
                while GetMessageW(&mut Default::default(), None, 0, 0).as_bool() {}
            }
        });
        is_made.recv().unwrap().map(|handle| Window {
            handle,
            state: State::Normal,
            resizable: true,
            screen: thousand("1", 0),
            rect: rect(handle).unwrap(),
            placement: Default::default(),
        })
    }

    fn thousand(id: &str, top: i32) -> Screen {
        let whole = Area { left: 0, top, right: 1000, bottom: top + 1000 };
        Screen { gdi: id.into(), id: id.into(), whole, work: whole }
    }

    /// Ein fremdes Programm, das nicht antwortet, hält den Wechsel nicht auf, egal wie viele Fenster es hat.
    #[test]
    fn a_program_that_does_not_answer_is_left_behind() {
        let (all, started) = (hung::<4>(Duration::from_secs(8)).to_vec(), Instant::now());
        Windows { all, front: HWND::default(), main: None, screens: Vec::new() }.place(true);
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }

    /// Antwortet es erst nach dem Weg zurück, bleiben seine Fenster daheim.
    #[test]
    fn a_late_answer_does_not_move_a_window_away_again() {
        let [late, current] = hung::<2>(Duration::from_secs(3));
        let there = thousand("2", 100);
        assert_eq!(late.place_in_time(&there, None, false), None);
        next_round();
        assert_eq!(current.place_in_time(&there, None, false), None);
        let started = Instant::now();
        while rect(current.handle) == Some(current.rect) {
            assert!(started.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(rect(late.handle), Some(late.rect));
    }

    #[test]
    fn a_window_only_goes_back_when_nobody_has_moved_it() {
        let screen = |id: &str, left: i32, width: i32| {
            let whole = Area { left, top: 0, right: left + width, bottom: 1440 };
            Screen { gdi: id.into(), id: id.into(), whole, work: whole }
        };
        let window = |handle: isize, on: &str, rect: Area, state: State| Window {
            handle,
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
