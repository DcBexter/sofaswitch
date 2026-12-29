//! Das Symbol im Infobereich mit seinem Menü und die Tastenkürzel. Beides braucht ein Fenster, das Nachrichten bekommt:
//! Es ist nie zu sehen und lebt in einem eigenen Thread, auch wenn das eigentliche Fenster zu ist.
use crate::scene::{Conf, Scene};
use crate::{NAME, autostart, keys, sound, switch};
use rust_bausteine::settings;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThreadId, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NIN_SELECT, NOTIFY_ICON_DATA_FLAGS, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, EnumThreadWindows,
    FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId, HICON, IMAGE_ICON, IsIconic,
    IsWindowVisible, KillTimer, LR_SHARED, LoadImageW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SW_RESTORE, SetForegroundWindow,
    SetTimer, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WM_APP,
    WM_CLOSE, WM_CONTEXTMENU, WM_ENDSESSION, WM_HOTKEY, WM_TIMER, WNDCLASSW, WS_POPUP,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("SzenenwechselInfobereich");
const ICON: u32 = 1;

const FROM_ICON: u32 = WM_APP + 1;
const RELOAD: u32 = WM_APP + 2;
const SHOW: u32 = WM_APP + 3;
const DONE: u32 = WM_APP + 4;
const PAUSE: u32 = WM_APP + 5;
const TELL: u32 = WM_APP + 6;
/// das Symbol mit der Tastatur geöffnet, fehlt in den Bibliotheken
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

/// Einträge im Menü; ab `SCENES` die Szenen
const OPEN: u32 = 1;
const AUTOSTART: u32 = 2;
const QUIT: u32 = 3;
const SCENES: u32 = 100;

/// Was der letzte Wechsel ergeben hat.
#[derive(Clone)]
pub struct Report {
    pub scene: String,
    pub problems: Vec<String>,
}

/// Was Fenster und Infobereich gemeinsam benutzen.
pub struct Shared {
    file: PathBuf,
    conf: Mutex<Conf>,
    /// Szenen, deren Tastenkürzel schon vergeben war
    taken: Mutex<Vec<usize>>,
    report: Mutex<Option<Report>>,
    /// Das Fenster ist offen. Dann holt es ein Klick nach vorn, statt ein zweites zu öffnen.
    pub is_open: AtomicBool,
    /// Gerade kann ein Update laufen, dann beendet das Menü nichts.
    pub updating: AtomicBool,
    window_thread: u32,
    tray: AtomicIsize,
    taskbar_created: AtomicU32,
    open: Sender<()>,
    work: OnceLock<Sender<Scene>>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

/// Eine Panik in einem Thread soll die anderen nicht mitreißen.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Shared {
    /// Aus dem Thread, dem das Fenster gehört. Über `open` bittet der Infobereich um das Fenster.
    pub fn new(file: PathBuf, conf: Conf, open: Sender<()>) -> &'static Self {
        SHARED.get_or_init(|| Shared {
            file,
            conf: Mutex::new(conf),
            taken: Mutex::default(),
            report: Mutex::default(),
            is_open: AtomicBool::new(false),
            updating: AtomicBool::new(false),
            // SAFETY: ohne Argumente
            window_thread: unsafe { GetCurrentThreadId() },
            tray: AtomicIsize::new(0),
            taskbar_created: AtomicU32::new(0),
            open,
            work: OnceLock::new(),
        })
    }

    pub fn conf(&self) -> MutexGuard<'_, Conf> {
        lock(&self.conf)
    }

    pub fn file(&self) -> &std::path::Path {
        &self.file
    }

    pub fn save(&self) -> std::io::Result<()> {
        settings::save(&self.file, &*self.conf())
    }

    pub fn is_taken(&self, scene: usize) -> bool {
        lock(&self.taken).contains(&scene)
    }

    pub fn take_report(&self) -> Option<Report> {
        lock(&self.report).take()
    }

    /// Wechselt im Hintergrund. Was dazukommt, solange noch ein Wechsel läuft, kommt danach an die Reihe.
    pub fn switch(&self, scene: Scene) {
        if let Some(work) = self.work.get() {
            let _ = work.send(scene);
        }
    }

    /// Nach jeder Änderung an den Szenen: meldet die Tastenkürzel neu an.
    pub fn reload(&self) {
        self.post(RELOAD, 0);
    }

    /// Solange ein neues Tastenkürzel eingegeben wird, sollen die bisherigen nichts auslösen.
    pub fn pause_hotkeys(&self, paused: bool) {
        self.post(PAUSE, paused.into());
    }

    /// Sagt einmal, dass das Programm ohne Fenster weiterläuft.
    pub fn tell_it_stays(&self) {
        if !std::mem::replace(&mut self.conf().told_tray, true) {
            let _ = self.save();
            self.post(TELL, 0);
        }
    }

    pub fn is_running(&self) -> bool {
        self.tray.load(Relaxed) != 0
    }

    fn handle(&self) -> HWND {
        HWND(self.tray.load(Relaxed) as *mut _)
    }

    fn post(&self, message: u32, with: usize) {
        if self.is_running() {
            // SAFETY: ohne Zeiger; das Fenster lebt so lange wie das Programm
            let _ = unsafe { PostMessageW(Some(self.handle()), message, WPARAM(with), LPARAM(0)) };
        }
    }

    /// Startet den Infobereich und wartet, bis es ihn gibt.
    pub fn start(&'static self) {
        let (work, orders) = channel::<Scene>();
        let _ = self.work.set(work);
        std::thread::spawn(move || {
            sound::set_up_thread();
            for scene in orders {
                let problems = switch::to(&scene);
                *lock(&self.report) = Some(Report { scene: scene.name, problems });
                self.post(DONE, 0);
            }
        });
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
            self.taskbar_created.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
            self.tray.store(window.0 as isize, Relaxed);
            self.add_icon();
            self.register_hotkeys();
            let _ = ready.send(());
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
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
        *lock(&self.taken) = hotkeys.into_iter().enumerate().filter_map(register).collect();
    }

    fn release_hotkeys(&self) {
        // ponytail: 200 sind mehr Szenen, als jemand anlegt; eine nicht vergebene Nummer stört nicht
        for index in 0..200 {
            // SAFETY: wie beim Anmelden
            let _ = unsafe { UnregisterHotKey(Some(self.handle()), index) };
        }
    }

    fn switch_to(&self, index: usize) {
        let scene = self.conf().scenes.get(index).cloned();
        if let Some(scene) = scene {
            self.switch(scene);
        }
    }

    /// Holt das Fenster nach vorn oder öffnet es.
    fn show_window(&self) {
        if !self.is_open.load(Relaxed) {
            let _ = self.open.send(());
            return;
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
        let _ = unsafe { EnumThreadWindows(self.window_thread, Some(raise), LPARAM(0)) };
    }

    fn show_menu(&self) {
        let now = switch::now();
        let scenes = self.conf().scenes.clone();
        let autostart = autostart::is_on();
        // SAFETY: das Menü lebt nur hier, und AppendMenuW kopiert die Texte
        let chosen = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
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
                let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Noch keine Szene"));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(OPEN, "Szenen bearbeiten …", false);
            add(AUTOSTART, "Mit Windows starten", autostart);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(QUIT, "Beenden", false);
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // sonst bleibt das Menü offen, wenn jemand daneben klickt
            let _ = SetForegroundWindow(self.handle());
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, self.handle(), None);
            let _ = DestroyMenu(menu);
            chosen.0 as u32
        };
        match chosen {
            OPEN => self.show_window(),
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
    }

    fn quit(&self) -> ! {
        self.remove_icon();
        // Gespeichert wird bei jeder Änderung, zu tun bleibt nichts
        std::process::exit(0)
    }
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
    let Some(shared) = SHARED.get().filter(|shared| shared.is_running()) else {
        // SAFETY: gibt nur weiter, was Windows geschickt hat
        return unsafe { DefWindowProcW(window, message, w, l) };
    };
    match message {
        FROM_ICON => {
            if matches!(l.0 as u32 & 0xFFFF, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT) {
                shared.show_menu();
            }
        }
        WM_HOTKEY => shared.switch_to(w.0),
        RELOAD => shared.register_hotkeys(),
        PAUSE if w.0 != 0 => shared.release_hotkeys(),
        PAUSE => shared.register_hotkeys(),
        SHOW => shared.show_window(),
        TELL => shared.say(
            &format!("{NAME} läuft weiter"),
            "Ein Klick auf das Symbol im Infobereich wechselt die Szene oder beendet das Programm.",
            false,
        ),
        DONE => {
            let report = lock(&shared.report).clone();
            if let Some(report) = report.filter(|report| !report.problems.is_empty()) {
                shared.say(&format!("Szene „{}“", report.scene), &report.problems.join("\n"), true);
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
        _ if message == shared.taskbar_created.load(Relaxed) => shared.add_icon(),
        // SAFETY: gibt nur weiter, was Windows geschickt hat
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

/// Das Programm läuft schon: Es soll sein Fenster zeigen.
pub fn show_other() {
    // SAFETY: ohne eigene Zeiger; ohne Fenster kommt ein Fehler
    unsafe {
        if let Ok(other) = FindWindowW(CLASS, None) {
            // nur wer vorn ist, darf das weitergeben, und das ist gerade dieses Programm
            let mut process = 0;
            GetWindowThreadProcessId(other, Some(&mut process));
            let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(process);
            let _ = PostMessageW(Some(other), SHOW, WPARAM(0), LPARAM(0));
        }
    }
}

/// Beendet das laufende Programm und wartet darauf, damit das Setup seine Datei löschen kann.
pub fn quit_other() {
    // SAFETY: wie oben; das Handle wird wieder geschlossen
    unsafe {
        let Ok(other) = FindWindowW(CLASS, None) else { return };
        let mut process = 0;
        GetWindowThreadProcessId(other, Some(&mut process));
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, false, process);
        let _ = PostMessageW(Some(other), WM_CLOSE, WPARAM(0), LPARAM(0));
        if let Ok(handle) = handle {
            WaitForSingleObject(handle, 10_000);
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_cut_and_end_with_zero() {
        assert_eq!(wide::<4>("abcdef"), [97, 98, 99, 0]);
        assert_eq!(wide::<4>("a"), [97, 0, 0, 0]);
    }
}
