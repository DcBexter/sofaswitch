//! Das Symbol im Infobereich mit seinem Menü und die Tastenkürzel. Beides braucht ein Fenster, das Nachrichten bekommt:
//! Es ist nie zu sehen und lebt in einem eigenen Thread, auch wenn das eigentliche Fenster zu ist.
use super::{autostart, keys, sound, start_with};
use crate::shared::{Shared, look_for_updates};
use crate::text::{t, tf};
use crate::{NAME, switch};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NIN_SELECT, NOTIFY_ICON_DATA_FLAGS, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, EndMenu,
    EnumThreadWindows, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, HMENU, IMAGE_ICON, IsIconic,
    IsWindowVisible, KillTimer, LR_SHARED, LoadImageW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXDOUBLECLK, SM_CXSMICON, SM_CYDOUBLECLK, SM_CYSMICON,
    SW_RESTORE, SetForegroundWindow, SetTimer, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_VERTICAL,
    TPMPARAMS, TrackPopupMenuEx, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_ENDSESSION, WM_HOTKEY,
    WM_LBUTTONDBLCLK, WM_TIMER, WNDCLASSW, WS_POPUP,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

/// noch der frühere Name des Programms, so finden sich alte und neue Version
pub const CLASS: PCWSTR = w!("SzenenwechselInfobereich");
const ICON: u32 = 1;

const FROM_ICON: u32 = WM_APP + 1;
const RELOAD: u32 = WM_APP + 2;
pub const SHOW: u32 = WM_APP + 3;
const DONE: u32 = WM_APP + 4;
const PAUSE: u32 = WM_APP + 5;
const TELL: u32 = WM_APP + 6;
/// das Symbol mit der Tastatur geöffnet, fehlt in den Bibliotheken
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

/// Einträge im Menü; ab `SCENES` die Szenen
const OPEN: u32 = 1;
const AUTOSTART: u32 = 2;
const QUIT: u32 = 3;
const UNDO: u32 = 4;
const LOOK: u32 = 5;
const SCENES: u32 = 100;

/// Was der Infobereich unter Windows braucht.
pub struct Tray {
    window_thread: u32,
    handle: AtomicIsize,
    taskbar_created: AtomicU32,
    /// wann ein Doppelklick zuletzt das Fenster geöffnet hat
    double_clicked: Mutex<Option<Instant>>,
}

impl Tray {
    /// Aus dem Thread, dem das Fenster gehört.
    pub fn new() -> Self {
        Tray {
            // SAFETY: ohne Argumente
            window_thread: unsafe { GetCurrentThreadId() },
            handle: AtomicIsize::new(0),
            taskbar_created: AtomicU32::new(0),
            double_clicked: Mutex::new(None),
        }
    }
}

impl Shared {
    /// Nach einem Wechsel der Sprache. Das Menü entsteht hier bei jedem Klick neu, zu tun bleibt nichts.
    pub fn renew_menu(&self) {}

    /// Nach jeder Änderung an den Szenen: meldet die Tastenkürzel neu an.
    pub fn reload(&self) {
        self.post(RELOAD, 0);
    }

    /// Solange ein neues Tastenkürzel eingegeben wird, sollen die bisherigen nichts auslösen.
    pub fn pause_hotkeys(&self, paused: bool) {
        self.post(PAUSE, paused.into());
    }

    /// Nach einem Wechsel.
    pub fn done(&self) {
        self.post(DONE, 0);
    }

    pub fn tell(&self) {
        self.post(TELL, 0);
    }

    /// Holt das Fenster nach vorn oder öffnet es, aus jedem Thread.
    pub fn show(&self) {
        self.post(SHOW, 0);
    }

    /// Hier findet Windows das Fenster selbst.
    pub fn window_is(&self, _: &eframe::egui::Context) {}

    /// Kommt jemand ohne Fenster noch an das Programm heran? Das Symbol und ein zweiter Start brauchen beide den Infobereich.
    pub fn is_reachable(&self) -> bool {
        self.tray.handle.load(Relaxed) != 0
    }

    fn handle(&self) -> HWND {
        HWND(self.tray.handle.load(Relaxed) as *mut _)
    }

    fn post(&self, message: u32, with: usize) {
        if self.is_reachable() {
            // SAFETY: ohne Zeiger; das Fenster lebt so lange wie das Programm
            let _ = unsafe { PostMessageW(Some(self.handle()), message, WPARAM(with), LPARAM(0)) };
        }
    }

    /// Startet den Infobereich und wartet, bis es ihn gibt.
    pub fn start_tray(&'static self) {
        let (ready, is_ready) = channel();
        std::thread::spawn(move || self.run(&ready));
        let _ = is_ready.recv_timeout(Duration::from_secs(10));
    }

    fn run(&self, ready: &Sender<()>) {
        sound::set_up_thread();
        // SAFETY: Klasse und Fenster leben bis zum Ende des Programms, alle Texte enden mit 0
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default().into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(answer),
                hInstance: instance,
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            // kein reines Nachrichtenfenster: Das erführe nicht, wenn der Explorer neu startet oder Windows herunterfährt
            let made = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                CLASS,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            );
            let Ok(window) = made else { return };
            self.tray.taskbar_created.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
            self.tray.handle.store(window.0 as isize, Relaxed);
            self.add_icon();
            self.register_hotkeys();
            let _ = ready.send(());
        }
        answer_messages();
    }

    fn icon(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.handle(),
            uID: ICON,
            uFlags: flags,
            ..Default::default()
        }
    }

    fn add_icon(&self) {
        let mut data = self.icon(NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP);
        data.uCallbackMessage = FROM_ICON;
        data.szTip = wide(&self.tip());
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: `data` lebt länger als die Aufrufe; build.rs legt das Symbol unter der Nummer 1 in das Programm
        unsafe {
            let own = GetModuleHandleW(None).unwrap_or_default().into();
            let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            let icon = LoadImageW(Some(own), PCWSTR(1 as _), IMAGE_ICON, width, height, LR_SHARED);
            data.hIcon = HICON(icon.unwrap_or_default().0);
            if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
                let _ = KillTimer(Some(self.handle()), 1);
            } else {
                // gleich nach der Anmeldung ist die Taskleiste manchmal noch nicht so weit
                SetTimer(Some(self.handle()), 1, 2000, None);
            }
        }
    }

    /// Bevor das Programm endet, sonst bleibt das Symbol, bis jemand mit der Maus darüberfährt.
    pub fn remove_icon(&self) {
        // SAFETY: `icon` gibt es, solange der Aufruf läuft
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.icon(NOTIFY_ICON_DATA_FLAGS(0))) };
    }

    fn tip(&self) -> String {
        let now = switch::now();
        let conf = self.conf();
        let active = conf.scenes.iter().find(|scene| scene.is_active(&now));
        active.map_or(NAME.into(), |scene| format!("{NAME}: {}", scene.name))
    }

    fn say(&self, title: &str, text: &str, is_problem: bool) {
        let mut data = self.icon(NIF_INFO);
        data.szInfoTitle = wide(title);
        data.szInfo = wide(text);
        data.dwInfoFlags = if is_problem { NIIF_WARNING } else { NIIF_INFO };
        // SAFETY: `data` lebt länger als der Aufruf
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    fn register_hotkeys(&self) {
        self.release_hotkeys();
        let hotkeys: Vec<_> = self.conf().scenes.iter().map(|scene| scene.hotkey).collect();
        let register = |(index, hotkey): (usize, Option<crate::scene::Hotkey>)| {
            let hotkey = hotkey?;
            // SAFETY: ohne Zeiger, im Thread, dem das Fenster gehört
            let done = unsafe {
                RegisterHotKey(Some(self.handle()), index as i32, keys::modifiers(hotkey), hotkey.key.into())
            };
            done.is_err().then_some(index)
        };
        self.set_taken(hotkeys.into_iter().enumerate().filter_map(register).collect());
    }

    fn release_hotkeys(&self) {
        // ponytail: 200 sind mehr Szenen, als jemand anlegt; eine nicht vergebene Nummer stört nicht
        for index in 0..200 {
            // SAFETY: wie beim Anmelden
            let _ = unsafe { UnregisterHotKey(Some(self.handle()), index) };
        }
    }

    /// Holt das Fenster nach vorn oder öffnet es.
    fn show_window(&self) {
        if !self.is_open.load(Relaxed) {
            return self.open_window();
        }
        unsafe extern "system" fn raise(window: HWND, _: LPARAM) -> BOOL {
            // SAFETY: ohne Zeiger
            unsafe {
                if !IsWindowVisible(window).as_bool() {
                    return true.into();
                }
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
            }
            false.into()
        }
        // SAFETY: `raise` passt zur erwarteten Signatur
        let _ = unsafe { EnumThreadWindows(self.tray.window_thread, Some(raise), LPARAM(0)) };
    }

    /// Das Menü kommt sofort und wartet nicht ab, ob es ein Doppelklick wird. Der zweite Klick trifft dann neben das
    /// Menü und schließt es, ohne dass Windows ihn als Doppelklick meldet.
    fn clicked(&'static self) {
        if self.is_double_click(*crate::shared::lock(&self.tray.double_clicked)) {
            return; // gehört noch dazu
        }
        let (started, at) = (Instant::now(), pointer());
        if !self.show_menu() && self.is_double_click(Some(started)) && is_near(at, pointer()) {
            self.double_clicked();
        }
    }

    fn double_clicked(&self) {
        if !self.is_double_click(crate::shared::lock(&self.tray.double_clicked).replace(Instant::now())) {
            // SAFETY: ohne Zeiger, im Thread, dem das Menü gehört; ohne Menü kommt ein Fehler
            let _ = unsafe { EndMenu() };
            self.show_window();
        }
    }

    fn is_double_click(&self, first: Option<Instant>) -> bool {
        // SAFETY: ohne Argumente
        let longest = Duration::from_millis(unsafe { GetDoubleClickTime() }.into());
        first.is_some_and(|first| first.elapsed() < longest)
    }

    /// Hat jemand etwas ausgewählt?
    fn show_menu(&'static self) -> bool {
        let now = switch::now();
        let scenes = self.conf().scenes.clone();
        let autostart = autostart::is_on();
        // SAFETY: das Menü lebt nur hier, und AppendMenuW kopiert die Texte
        let chosen = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return false };
            let add = |id: u32, text: &str, checked: bool| {
                let flags = MF_STRING | if checked { MF_CHECKED } else { Default::default() };
                let _ = AppendMenuW(menu, flags, id as usize, &HSTRING::from(text));
            };
            for (id, scene) in (SCENES..).zip(&scenes) {
                // ein einzelnes & würde zum Unterstrich, hinter dem Tab steht das Kürzel rechts
                let hotkey = scene.hotkey.map(|hotkey| format!("\t{}", hotkey.text(keys::name)));
                let text = scene.name.replace('&', "&&") + &hotkey.unwrap_or_default();
                add(id, &text, scene.is_active(&now));
            }
            if scenes.is_empty() {
                let _ =
                    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(t("Noch keine Szene", "No scene yet")));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            self.add_undo(menu);
            add(OPEN, t("Szenen bearbeiten …", "Edit scenes …"), false);
            add(LOOK, look_for_updates(), false);
            add(AUTOSTART, start_with(), autostart);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(QUIT, t("Beenden", "Quit"), false);
            // Unter dem Mauszeiger bleibt Platz: Der zweite Klick eines Doppelklicks soll keinen Eintrag treffen.
            let (at, (x, y)) = (pointer(), double_click_size());
            let around = TPMPARAMS {
                cbSize: size_of::<TPMPARAMS>() as u32,
                rcExclude: RECT { left: at.x - x, top: at.y - y, right: at.x + x, bottom: at.y + y },
            };
            // sonst bleibt das Menü offen, wenn jemand daneben klickt
            let _ = SetForegroundWindow(self.handle());
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_VERTICAL;
            let chosen = TrackPopupMenuEx(menu, flags.0, at.x, at.y, self.handle(), Some(&around));
            let _ = DestroyMenu(menu);
            chosen.0 as u32
        };
        match chosen {
            OPEN => self.show_window(),
            UNDO => self.undo(),
            LOOK => self.show_updates(),
            AUTOSTART => {
                if let Err(problem) = autostart::set(!autostart) {
                    self.say(NAME, &problem, true);
                }
            }
            QUIT if self.updating.load(Relaxed) => self.show_window(),
            QUIT => self.quit(),
            SCENES.. => {
                // die aus dem Menü: Inzwischen kann sich die Liste geändert haben
                if let Some(scene) = scenes.into_iter().nth((chosen - SCENES) as usize) {
                    self.switch(scene);
                }
            }
            _ => {}
        }
        chosen != 0
    }

    fn add_undo(&self, menu: HMENU) {
        if self.can_undo() {
            let text = HSTRING::from(t("Letzten Wechsel rückgängig machen", "Undo last switch"));
            let flags = MF_STRING | if self.is_undo_free() { Default::default() } else { MF_GRAYED };
            // SAFETY: AppendMenuW kopiert den Text
            let _ = unsafe { AppendMenuW(menu, flags, UNDO as usize, &text) };
        }
    }

    /// Kehrt nicht zurück: Beim Abmelden dürfte Windows das Programm danach sofort beenden.
    fn quit(&'static self) -> ! {
        std::thread::spawn(|| {
            self.wind_up();
            self.remove_icon();
            // gespeichert wird bei jeder Änderung, sonst bleibt nichts zu tun
            std::process::exit(0)
        });
        // Schaltet `wind_up` noch einmal um, will Windows auch von diesem Fenster eine Antwort
        loop {
            answer_messages();
        }
    }
}

/// Bis zum Ende des Programms.
fn answer_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` lebt länger als die Aufrufe
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

fn pointer() -> POINT {
    let mut at = POINT::default();
    // SAFETY: `at` lebt länger als der Aufruf
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

/// So weit dürfen zwei Klicks auseinander liegen.
fn double_click_size() -> (i32, i32) {
    // SAFETY: ohne Zeiger
    unsafe { (GetSystemMetrics(SM_CXDOUBLECLK), GetSystemMetrics(SM_CYDOUBLECLK)) }
}

fn is_near(one: POINT, other: POINT) -> bool {
    let (x, y) = double_click_size();
    (one.x - other.x).abs() <= x && (one.y - other.y).abs() <= y
}

/// Gekürzt auf den Platz, den Windows vorsieht, mit 0 am Ende.
fn wide<const N: usize>(text: &str) -> [u16; N] {
    let mut all = [0; N];
    for (place, sign) in all[..N - 1].iter_mut().zip(text.encode_utf16()) {
        *place = sign;
    }
    all
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(shared) = Shared::get().filter(|shared| shared.is_reachable()) else {
        // SAFETY: gibt nur weiter, was Windows geschickt hat
        return unsafe { DefWindowProcW(window, message, w, l) };
    };
    match message {
        FROM_ICON => match l.0 as u32 & 0xFFFF {
            NIN_SELECT => shared.clicked(),
            WM_LBUTTONDBLCLK => shared.double_clicked(),
            WM_CONTEXTMENU | NIN_KEYSELECT => {
                shared.show_menu();
            }
            _ => {}
        },
        WM_HOTKEY => shared.switch_by(keys::from_message(l.0)),
        RELOAD => shared.register_hotkeys(),
        PAUSE if w.0 != 0 => shared.release_hotkeys(),
        PAUSE => shared.register_hotkeys(),
        SHOW => shared.show_window(),
        TELL => shared.say(
            &tf!("{NAME} läuft weiter", "{NAME} keeps running"),
            t(
                "Ein Klick auf das Symbol im Infobereich zeigt die Szenen, ein Doppelklick öffnet das Fenster.",
                "A click on the icon in the system tray shows the scenes, a double-click opens the window.",
            ),
            false,
        ),
        DONE => {
            if let Some(report) = shared.report().filter(|report| !report.problems.is_empty()) {
                shared.say(&tf!("Szene „{}“", "Scene “{}”", report.scene), &report.problems.join("\n"), true);
            }
            let mut data = shared.icon(NIF_TIP | NIF_SHOWTIP);
            data.szTip = wide(&shared.tip());
            // SAFETY: `data` lebt länger als der Aufruf
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        }
        WM_TIMER => shared.add_icon(),
        // vom Setup, von `--quit` und beim Abmelden
        WM_CLOSE => shared.quit(),
        WM_ENDSESSION if w.0 != 0 => shared.quit(),
        // der Explorer ist neu gestartet und hat das Symbol vergessen
        _ if message == shared.tray.taskbar_created.load(Relaxed) => shared.add_icon(),
        // SAFETY: gibt nur weiter, was Windows geschickt hat
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetMenuState, MF_BYCOMMAND};

    /// Das Menü entsteht nur, zu sehen ist es nie.
    #[test]
    fn undo_is_locked_during_a_switch() {
        let shared = Shared::build(Default::default(), Default::default(), channel().0);
        let state = || {
            // SAFETY: das Menü lebt nur hier
            unsafe {
                let menu = CreatePopupMenu().unwrap();
                shared.add_undo(menu);
                let state = GetMenuState(menu, UNDO, MF_BYCOMMAND);
                let _ = DestroyMenu(menu);
                state
            }
        };
        assert_eq!(state(), u32::MAX, "noch nichts rückgängig zu machen");
        shared.pose_wait(Default::default());
        assert_eq!(state() & MF_GRAYED.0, 0);
        shared.pose_switch(Some("TV"));
        shared.pose_wait(Default::default());
        assert_ne!(state() & MF_GRAYED.0, 0);
    }

    #[test]
    fn long_texts_are_cut_and_end_with_zero() {
        assert_eq!(wide::<4>("abcdef"), [97, 98, 99, 0]);
        assert_eq!(wide::<4>("a"), [97, 0, 0, 0]);
    }
}
