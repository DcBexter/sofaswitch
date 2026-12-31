//! Welche Monitore es gibt, welche davon an sind und wie sie liegen.
//!
//! Der Hauptmonitor ist für Windows der, dessen linke obere Ecke bei (0, 0) liegt. Zum Umschalten bekommt Windows immer
//! die ganze Anordnung auf einmal: ein Pfad für jeden Monitor, der an sein soll. Was nicht dabei ist, geht aus.
use crate::layout::{Monitor, built_in, park, shift};
use crate::scene::{Area, Device};
use crate::text::{t, tf};
use std::time::{Duration, Instant};
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_PIXELFORMAT_32BPP,
    DISPLAYCONFIG_RATIONAL, DISPLAYCONFIG_ROTATION, DISPLAYCONFIG_SCALING_PREFERRED,
    DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_PREFERRED_MODE, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ALL_PATHS,
    QDC_ONLY_ACTIVE_PATHS, QUERY_DISPLAY_CONFIG_FLAGS, QueryDisplayConfig, SDC_ALLOW_CHANGES, SDC_APPLY,
    SDC_SAVE_TO_DATABASE, SDC_USE_SUPPLIED_DISPLAY_CONFIG, SDC_VALIDATE, SetDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, LPARAM, LUID, POINT, POINTL, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MONITORINFOEXW,
    MonitorFromPoint,
};
use windows::core::BOOL;

/// beide fehlen in den Bibliotheken
const PATH_ACTIVE: u32 = 1;
const NO_MODE: u32 = u32::MAX;

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(&wide[..wide.iter().position(|sign| *sign == 0).unwrap_or(wide.len())])
}

fn not_read() -> &'static str {
    t("Die Monitore ließen sich nicht abfragen.", "The displays could not be read.")
}

fn failed(what: &str, code: impl std::fmt::Display) -> String {
    tf!("{what} (Fehler {code})", "{what} (error {code})")
}

/// Eine Seite eines Pfads: Grafikkarte und Nummer darauf.
type Key = (i32, u32, u32);

fn source_of(path: &DISPLAYCONFIG_PATH_INFO) -> Key {
    (path.sourceInfo.adapterId.HighPart, path.sourceInfo.adapterId.LowPart, path.sourceInfo.id)
}

fn target_of(path: &DISPLAYCONFIG_PATH_INFO) -> Key {
    (path.targetInfo.adapterId.HighPart, path.targetInfo.adapterId.LowPart, path.targetInfo.id)
}

fn is_active(path: &DISPLAYCONFIG_PATH_INFO) -> bool {
    path.flags & PATH_ACTIVE != 0
}

fn per_thousand_seconds(rate: DISPLAYCONFIG_RATIONAL) -> u32 {
    (u64::from(rate.Numerator) * 1000 / u64::from(rate.Denominator.max(1))) as u32
}

struct Config {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

impl Config {
    fn read(which: QUERY_DISPLAY_CONFIG_FLAGS) -> Result<Self, String> {
        // dazwischen kann ein Monitor dazukommen, dann reicht der Platz nicht
        for _ in 0..5 {
            let (mut paths, mut modes) = (0, 0);
            // SAFETY: beide Zähler leben länger als der Aufruf
            let sized = unsafe { GetDisplayConfigBufferSizes(which, &mut paths, &mut modes) };
            sized.ok().map_err(|error| failed(not_read(), error))?;
            let mut config = Config {
                paths: vec![Default::default(); paths as usize],
                modes: vec![Default::default(); modes as usize],
            };
            // SAFETY: die Zähler nennen genau die Länge der beiden Listen
            let done = unsafe {
                QueryDisplayConfig(
                    which,
                    &mut paths,
                    config.paths.as_mut_ptr(),
                    &mut modes,
                    config.modes.as_mut_ptr(),
                    None,
                )
            };
            if done == ERROR_INSUFFICIENT_BUFFER {
                continue;
            }
            done.ok().map_err(|error| failed(not_read(), error))?;
            config.paths.truncate(paths as usize);
            config.modes.truncate(modes as usize);
            return Ok(config);
        }
        Err(t(
            "Die Monitore ließen sich nicht abfragen, weil sie sich gerade ändern.",
            "The displays could not be read because they are changing right now.",
        )
        .into())
    }

    /// Erst die, die an sind. Für jeden, der aus ist, gibt es mehrere Pfade, einer genügt.
    fn monitors(&self) -> Vec<Monitor> {
        let mut seen = Vec::new();
        let (on, off): (Vec<&DISPLAYCONFIG_PATH_INFO>, Vec<_>) = self.paths.iter().partition(|path| is_active(path));
        let off = off.into_iter().filter(|path| path.targetInfo.targetAvailable.as_bool());
        let mut all: Vec<Monitor> = Vec::new();
        for path in on.into_iter().chain(off) {
            if !seen.contains(&target_of(path)) {
                seen.push(target_of(path));
                all.extend(if is_active(path) { self.monitor_on(path) } else { monitor_off(path) });
            }
        }
        all
    }

    fn monitor_on(&self, path: &DISPLAYCONFIG_PATH_INFO) -> Option<Monitor> {
        // SAFETY: ohne QDC_VIRTUAL_MODE_AWARE gilt in der Union immer modeInfoIdx
        let mode = self.modes.get(unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize)?;
        if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            return None;
        }
        // SAFETY: infoType sagt, dass hier sourceMode gilt
        let mode = unsafe { mode.Anonymous.sourceMode };
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        let size = size_of_val(&source) as u32;
        source.header =
            header(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size, path.sourceInfo.adapterId, path.sourceInfo.id);
        // SAFETY: der Kopf ist das erste Feld und nennt die Größe des Ganzen
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
            return None;
        }
        let (left, top) = (mode.position.x, mode.position.y);
        Some(Monitor {
            device: device(path)?,
            port: text(&source.viewGdiDeviceName),
            on: true,
            main: (left, top) == (0, 0),
            area: Area { left, top, right: left + mode.width as i32, bottom: top + mode.height as i32 },
            width: mode.width,
            height: mode.height,
            rate: per_thousand_seconds(path.targetInfo.refreshRate),
            turned: (path.targetInfo.rotation.0 - 1).max(0) as u32,
            scale: 1.0,
        })
    }

    /// Dieselben Pfade, aber nur für die Monitore, die an sein sollen. Wer schon richtig läuft, behält genau sein Bild,
    /// für die anderen sucht Windows aus den Angaben das passende.
    fn with(&self, wanted: &[Monitor]) -> Result<Config, String> {
        let mut new = Config { paths: Vec::new(), modes: Vec::new() };
        // gespiegelte Monitore teilen sich eine Quelle
        let mut sources: Vec<(Key, u32)> = Vec::new();
        let mut later = Vec::new();
        for monitor in wanted.iter().filter(|monitor| monitor.on) {
            let is_it = |path: &&DISPLAYCONFIG_PATH_INFO| device(path).is_some_and(|it| it.id == monitor.device.id);
            let active = self.paths.iter().filter(|path| is_active(path)).find(is_it);
            match active.and_then(|path| Some((path, self.monitor_on(path)?))) {
                Some((path, now)) => {
                    let known = sources.iter().find(|source| source.0 == source_of(path)).map(|source| source.1);
                    new.add(*path, monitor, known, now.shows_like(monitor).then_some(self));
                    sources.push((source_of(path), new.modes.len() as u32));
                }
                None => later.push(monitor),
            }
        }
        for monitor in later {
            let is_free = |path: &&DISPLAYCONFIG_PATH_INFO| {
                path.targetInfo.targetAvailable.as_bool() && !sources.iter().any(|source| source.0 == source_of(path))
            };
            let is_it = |path: &&DISPLAYCONFIG_PATH_INFO| device(path).is_some_and(|it| it.id == monitor.device.id);
            let path = self.paths.iter().filter(is_free).find(is_it).ok_or_else(|| {
                tf!(
                    "„{}“ lässt sich nicht einschalten. Kann die Grafikkarte so viele Monitore?",
                    "“{}” cannot be turned on. Does the graphics card support that many displays?",
                    monitor.device.name
                )
            })?;
            new.add(*path, monitor, None, None);
            sources.push((source_of(path), 0));
        }
        Ok(new)
    }

    /// `known` ist der Platz des Bilds, wenn es ein gespiegelter Monitor schon mitbrachte, `keep` das, was bleiben soll.
    fn add(&mut self, mut path: DISPLAYCONFIG_PATH_INFO, monitor: &Monitor, known: Option<u32>, keep: Option<&Config>) {
        // SAFETY: wie in monitor_on
        let (source, target) =
            unsafe { (path.sourceInfo.Anonymous.modeInfoIdx, path.targetInfo.Anonymous.modeInfoIdx) };
        path.flags = PATH_ACTIVE;
        path.targetInfo.Anonymous.modeInfoIdx = NO_MODE;
        if let Some(keep) = keep {
            if let Some(mode) = keep.modes.get(target as usize) {
                path.targetInfo.Anonymous.modeInfoIdx = self.modes.len() as u32;
                self.modes.push(*mode);
            }
        } else {
            path.targetInfo.rotation = DISPLAYCONFIG_ROTATION(monitor.turned as i32 + 1);
            path.targetInfo.refreshRate = DISPLAYCONFIG_RATIONAL { Numerator: monitor.rate, Denominator: 1000 };
            path.targetInfo.scaling = DISPLAYCONFIG_SCALING_PREFERRED;
            // unbestimmt lehnt Windows ab, sobald eine Bildrate dabeisteht
            path.targetInfo.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE;
        }
        // die Quelle immer zuletzt, daher der Platz in `known`
        path.sourceInfo.Anonymous.modeInfoIdx = known.map_or(self.modes.len() as u32, |after| after - 1);
        if known.is_none() {
            let mut mode = keep.and_then(|keep| keep.modes.get(source as usize)).copied().unwrap_or_else(|| {
                let mut mode = DISPLAYCONFIG_MODE_INFO {
                    infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
                    id: path.sourceInfo.id,
                    adapterId: path.sourceInfo.adapterId,
                    ..Default::default()
                };
                mode.Anonymous.sourceMode.width = monitor.width;
                mode.Anonymous.sourceMode.height = monitor.height;
                mode.Anonymous.sourceMode.pixelFormat = DISPLAYCONFIG_PIXELFORMAT_32BPP;
                mode
            });
            mode.Anonymous.sourceMode.position = POINTL { x: monitor.area.left, y: monitor.area.top };
            self.modes.push(mode);
        }
        self.paths.push(path);
    }

    /// Lässt Windows prüfen, ob es die Anordnung kann. Notfalls darf es etwas anpassen, etwa die Bildrate.
    fn check(&self) -> Result<windows::Win32::Devices::Display::SET_DISPLAY_CONFIG_FLAGS, String> {
        let exact = SDC_USE_SUPPLIED_DISPLAY_CONFIG;
        if self.set(exact | SDC_VALIDATE) == 0 {
            return Ok(exact);
        }
        match self.set(exact | SDC_ALLOW_CHANGES | SDC_VALIDATE) {
            0 => Ok(exact | SDC_ALLOW_CHANGES),
            code => Err(failed(
                t(
                    "Windows hat die Anordnung der Monitore abgelehnt.",
                    "Windows rejected the arrangement of the displays.",
                ),
                code,
            )),
        }
    }

    /// So viele Flächen hat der Desktop damit: Monitore, die dasselbe zeigen, teilen sich eine.
    fn screens(&self) -> usize {
        let sources: std::collections::HashSet<Key> = self.paths.iter().map(source_of).collect();
        sources.len()
    }

    fn set(&self, flags: windows::Win32::Devices::Display::SET_DISPLAY_CONFIG_FLAGS) -> i32 {
        // SAFETY: beide Listen leben länger als der Aufruf, und jede Nummer in den Pfaden zeigt in die zweite
        unsafe { SetDisplayConfig(Some(&self.paths), Some(&self.modes), flags) }
    }
}

fn device(path: &DISPLAYCONFIG_PATH_INFO) -> Option<Device> {
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    let size = size_of_val(&target) as u32;
    target.header =
        header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size, path.targetInfo.adapterId, path.targetInfo.id);
    // SAFETY: der Kopf ist das erste Feld und nennt die Größe des Ganzen
    if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0 {
        return None;
    }
    // eingebaute Bildschirme in Laptops haben keinen Namen
    let name = Some(text(&target.monitorFriendlyDeviceName)).filter(|name| !name.is_empty());
    Some(Device { id: text(&target.monitorDevicePath), name: name.unwrap_or_else(built_in) })
}

/// Ein Monitor, der aus ist, mit dem Bild, das er selbst am liebsten hätte.
fn monitor_off(path: &DISPLAYCONFIG_PATH_INFO) -> Option<Monitor> {
    let mut mode = DISPLAYCONFIG_TARGET_PREFERRED_MODE::default();
    let size = size_of_val(&mode) as u32;
    mode.header = header(
        DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
        size,
        path.targetInfo.adapterId,
        path.targetInfo.id,
    );
    // SAFETY: der Kopf ist das erste Feld und nennt die Größe des Ganzen
    let known = unsafe { DisplayConfigGetDeviceInfo(&mut mode.header) } == 0 && mode.width > 0;
    let rate = per_thousand_seconds(mode.targetMode.targetVideoSignalInfo.vSyncFreq);
    let (width, height, rate) = if known { (mode.width, mode.height, rate) } else { (1920, 1080, 60_000) };
    Some(Monitor {
        device: device(path)?,
        area: Area { left: 0, top: 0, right: width as i32, bottom: height as i32 },
        width,
        height,
        rate,
        scale: 1.0,
        ..Default::default()
    })
}

fn header(
    kind: windows::Win32::Devices::Display::DISPLAYCONFIG_DEVICE_INFO_TYPE,
    size: u32,
    adapter: LUID,
    id: u32,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size, adapterId: adapter, id }
}

pub fn monitors() -> Result<Vec<Monitor>, String> {
    let mut all = Config::read(QDC_ALL_PATHS)?.monitors();
    park(&mut all);
    Ok(all)
}

/// Schaltet auf diese Anordnung um und wartet, bis Windows damit fertig ist. Ohne `lasting` merkt Windows sie sich nicht
/// und nimmt nach einem Neustart wieder die von vorher.
pub fn apply(_now: &[Monitor], wanted: &[Monitor], lasting: bool) -> Result<(), String> {
    let mut wanted = wanted.to_vec();
    let main = wanted.iter().find(|monitor| monitor.main).cloned().ok_or(t("Kein Hauptmonitor", "No main display"))?;
    shift(&mut wanted, (main.area.left, main.area.top));
    let config = Config::read(QDC_ALL_PATHS)?.with(&wanted)?;
    // erst prüfen lassen: Lehnt Windows es ab, hat sich noch nichts geändert
    let flags = config.check()?;
    let save = if lasting { SDC_SAVE_TO_DATABASE } else { Default::default() };
    match config.set(flags | SDC_APPLY | save) {
        0 => settle(&main.device.id, config.screens()),
        code => {
            Err(failed(t("Windows hat die Monitore nicht umgeschaltet.", "Windows did not switch the displays."), code))
        }
    }
}

/// Windows merkt sich, was gerade gilt. Speichern geht nur zusammen mit Umschalten; da schon alles so ist, ändert sich
/// dabei nichts.
pub fn make_lasting() -> Result<(), String> {
    match Config::read(QDC_ONLY_ACTIVE_PATHS)?.set(SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_APPLY | SDC_SAVE_TO_DATABASE) {
        0 => Ok(()),
        code => Err(failed(
            t(
                "Windows hat sich die Anordnung der Monitore nicht gemerkt.",
                "Windows did not remember the arrangement of the displays.",
            ),
            code,
        )),
    }
}

/// Bis der Hauptmonitor bei (0, 0) liegt, alle anderen da sind und die Taskleisten ihren neuen Platz haben: Die ziehen
/// erst danach um. Ein Fernseher braucht dafür manchmal ein paar Sekunden.
fn settle(main: &str, count: usize) -> Result<(), String> {
    let (started, mut before, mut steady) = (Instant::now(), Vec::new(), 0);
    loop {
        let screens = screens();
        let is_main = screens.iter().any(|screen| screen.id == main && (screen.whole.left, screen.whole.top) == (0, 0));
        let is_there = is_main && screens.len() >= count;
        steady = if is_there && screens == before { steady + 1 } else { 0 };
        if steady >= 5 {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(10) {
            return if is_main {
                Ok(())
            } else {
                Err(t("Windows hat den Hauptmonitor nicht gewechselt.", "Windows did not change the main display.")
                    .into())
            };
        }
        before = screens;
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Die Flächen eines Monitors auf dem Desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// `\\.\DISPLAY1`; kann nach dem Umschalten ein anderer Monitor sein
    pub gdi: String,
    /// die Kennung des Monitors, die bleibt
    pub id: String,
    pub whole: Area,
    /// ohne die Taskleiste
    pub work: Area,
}

pub fn area(rect: RECT) -> Area {
    Area { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
}

fn screen(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize sagt, dass hinter MONITORINFO noch der Name Platz hat
    unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) }.as_bool().then(|| Screen {
        gdi: text(&info.szDevice),
        id: text(&info.szDevice),
        whole: area(info.monitorInfo.rcMonitor),
        work: area(info.monitorInfo.rcWork),
    })
}

/// Der Monitor bei (0, 0)
pub fn main_screen() -> Option<Screen> {
    // SAFETY: ohne Zeiger
    screen(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONULL) })
}

/// Wie ein Monitor gerade heißt, passend zu [`Screen::gdi`]
pub fn gdi_of(monitor: HMONITOR) -> Option<String> {
    screen(monitor).map(|screen| screen.gdi)
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
        // SAFETY: `all` ist die Liste unten, und der Aufruf kommt nur, solange EnumDisplayMonitors läuft
        unsafe { &mut *(all.0 as *mut Vec<Screen>) }.extend(screen(monitor));
        true.into()
    }
    let mut all: Vec<Screen> = Vec::new();
    // SAFETY: `add` passt zur erwarteten Signatur und schreibt nur in `all`
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut all as isize)) };
    let monitors = Config::read(QDC_ONLY_ACTIVE_PATHS).map(|config| config.monitors()).unwrap_or_default();
    for screen in &mut all {
        if let Some(monitor) = monitors.iter().find(|monitor| monitor.port == screen.gdi) {
            screen.id.clone_from(&monitor.device.id);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Liest nur, auch in der CI: Dort gibt es genau einen Monitor, manchmal ohne Namen.
    #[test]
    fn there_is_one_main_monitor() {
        assert_eq!(screens().iter().filter(|screen| (screen.whole.left, screen.whole.top) == (0, 0)).count(), 1);
        for monitor in monitors().unwrap_or_default().iter().filter(|monitor| monitor.on) {
            assert!(!monitor.device.name.is_empty() && screens().iter().any(|screen| screen.gdi == monitor.port));
        }
    }

    /// Windows zählt gespiegelte Monitore als eine Fläche.
    #[test]
    fn mirrored_monitors_share_a_screen() {
        let path = |source, target| {
            let mut path = DISPLAYCONFIG_PATH_INFO::default();
            (path.sourceInfo.id, path.targetInfo.id) = (source, target);
            path
        };
        let config = Config { paths: vec![path(0, 1), path(0, 2), path(1, 3)], modes: Vec::new() };
        assert_eq!(config.screens(), 2);
    }

    /// Fragt Windows nach jeder Auswahl der angeschlossenen Monitore, ob es sie könnte. Schaltet nichts um.
    #[test]
    fn windows_accepts_every_choice_of_monitors() {
        let (Ok(all), Ok(config)) = (monitors(), Config::read(QDC_ALL_PATHS)) else { return };
        // ein Rechner ohne Bildschirm kann nichts davon
        if config.with(&all).and_then(|same| same.check()).is_err() {
            return;
        }
        for choice in 1..1u32 << all.len().min(4) {
            let mut wanted = all.clone();
            for (at, monitor) in wanted.iter_mut().enumerate() {
                monitor.on = choice & (1 << at) != 0;
                monitor.main = at as u32 == choice.trailing_zeros();
            }
            crate::layout::tidy(&mut wanted);
            let main = wanted.iter().find(|monitor| monitor.main).unwrap().area;
            shift(&mut wanted, (main.left, main.top));
            let new = config.with(&wanted).unwrap();
            assert_eq!(new.paths.len(), choice.count_ones() as usize);
            // manche Grafikkarten können nicht alle auf einmal, eine kleinere Auswahl immer
            let answer = new.check();
            println!("{choice:03b}: {answer:?}");
            assert!(answer.is_ok() || new.paths.len() > 2, "{choice:b}: {answer:?}");
            // so, als wäre alles aus gewesen
            let mut dark = Config { paths: config.paths.clone(), modes: Vec::new() };
            dark.paths.iter_mut().for_each(|path| path.flags = 0);
            let answer = dark.with(&wanted).unwrap().check();
            println!("     neu: {answer:?}");
            assert!(answer.is_ok() || new.paths.len() > 2, "{choice:b}: {answer:?}");
        }
    }
}
