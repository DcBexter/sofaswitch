//! Welche Monitore es gibt und welcher davon der Hauptmonitor ist.
//!
//! Der Hauptmonitor ist für Windows der, dessen linke obere Ecke bei (0, 0) liegt. Zum Wechseln werden alle Monitore
//! gemeinsam verschoben. Ihre Anordnung zueinander, Auflösung und Bildrate bleiben, und der Weg zurück ist derselbe.
use crate::scene::{Area, Device};
use std::time::{Duration, Instant};
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig, SDC_APPLY,
    SDC_SAVE_TO_DATABASE, SDC_USE_SUPPLIED_DISPLAY_CONFIG, SDC_VALIDATE, SetDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, LPARAM, LUID, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MONITORINFOEXW,
    MonitorFromPoint,
};
use windows::core::BOOL;

/// Ein Monitor, der an ist.
#[derive(Clone, Debug)]
pub struct Monitor {
    pub device: Device,
    /// `\\.\DISPLAY1`, bleibt beim Wechsel des Hauptmonitors gleich
    pub gdi: String,
    pub position: (i32, i32),
}

impl Monitor {
    pub fn is_main(&self) -> bool {
        self.position == (0, 0)
    }
}

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(&wide[..wide.iter().position(|sign| *sign == 0).unwrap_or(wide.len())])
}

fn failed(what: &str, code: impl std::fmt::Display) -> String {
    format!("{what} (Fehler {code})")
}

struct Config {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

impl Config {
    fn read() -> Result<Self, String> {
        // dazwischen kann ein Monitor dazukommen, dann reicht der Platz nicht
        for _ in 0..5 {
            let (mut paths, mut modes) = (0, 0);
            // SAFETY: beide Zähler leben länger als der Aufruf
            let sized = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) };
            sized.ok().map_err(|error| failed("Die Monitore ließen sich nicht abfragen.", error))?;
            let mut config = Config {
                paths: vec![Default::default(); paths as usize],
                modes: vec![Default::default(); modes as usize],
            };
            // SAFETY: die Zähler nennen genau die Länge der beiden Listen
            let done = unsafe {
                QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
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
            done.ok().map_err(|error| failed("Die Monitore ließen sich nicht abfragen.", error))?;
            config.paths.truncate(paths as usize);
            config.modes.truncate(modes as usize);
            return Ok(config);
        }
        Err("Die Monitore ließen sich nicht abfragen, weil sie sich gerade ändern.".into())
    }

    fn monitors(&self) -> Vec<Monitor> {
        self.paths.iter().filter_map(|path| self.monitor(path)).collect()
    }

    fn monitor(&self, path: &DISPLAYCONFIG_PATH_INFO) -> Option<Monitor> {
        // SAFETY: ohne QDC_VIRTUAL_MODE_AWARE gilt in der Union immer modeInfoIdx
        let mode = self.modes.get(unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize)?;
        if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            return None;
        }
        // SAFETY: infoType sagt, dass hier sourceMode gilt
        let position = unsafe { mode.Anonymous.sourceMode.position };

        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        let size = size_of_val(&target) as u32;
        target.header =
            header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size, path.targetInfo.adapterId, path.targetInfo.id);
        // SAFETY: der Kopf ist das erste Feld und nennt die Größe des Ganzen
        if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0 {
            return None;
        }
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        let size = size_of_val(&source) as u32;
        source.header =
            header(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size, path.sourceInfo.adapterId, path.sourceInfo.id);
        // SAFETY: wie oben
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
            return None;
        }
        // eingebaute Bildschirme in Laptops haben keinen Namen
        let name = Some(text(&target.monitorFriendlyDeviceName)).filter(|name| !name.is_empty());
        Some(Monitor {
            device: Device {
                id: text(&target.monitorDevicePath),
                name: name.unwrap_or_else(|| "Eingebauter Bildschirm".into()),
            },
            gdi: text(&source.viewGdiDeviceName),
            position: (position.x, position.y),
        })
    }

    /// Schiebt alle Monitore so, dass der bei `origin` zum Hauptmonitor wird.
    fn shift(&mut self, origin: (i32, i32)) {
        for mode in self.modes.iter_mut().filter(|mode| mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
            // SAFETY: infoType sagt, dass hier sourceMode gilt
            let position = unsafe { &mut mode.Anonymous.sourceMode.position };
            position.x -= origin.0;
            position.y -= origin.1;
        }
    }

    fn apply(&self) -> Result<(), String> {
        // erst prüfen lassen: Lehnt Windows es ab, hat sich noch nichts geändert
        for flags in [SDC_VALIDATE, SDC_APPLY | SDC_SAVE_TO_DATABASE] {
            // SAFETY: beide Listen kommen von QueryDisplayConfig und leben länger als der Aufruf
            let code = unsafe {
                SetDisplayConfig(Some(&self.paths), Some(&self.modes), flags | SDC_USE_SUPPLIED_DISPLAY_CONFIG)
            };
            if code != 0 {
                return Err(failed("Windows hat den neuen Hauptmonitor abgelehnt.", code));
            }
        }
        Ok(())
    }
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
    Ok(Config::read()?.monitors())
}

/// Macht den Monitor zum Hauptmonitor und wartet, bis Windows damit fertig ist.
pub fn make_main(monitor: &Monitor) -> Result<(), String> {
    let mut config = Config::read()?;
    let now = config.monitors().into_iter().find(|other| other.device.id == monitor.device.id);
    let now = now.ok_or_else(|| format!("„{}“ ist nicht mehr da.", monitor.device.name))?;
    if !now.is_main() {
        config.shift(now.position);
        config.apply()?;
    }
    settle(&now.gdi)
}

/// Bis der Monitor bei (0, 0) liegt und die Taskleisten ihren neuen Platz haben: Die ziehen erst danach um.
fn settle(gdi: &str) -> Result<(), String> {
    let (started, mut before, mut steady) = (Instant::now(), Vec::new(), 0);
    loop {
        let screens = screens();
        let there = main_screen().is_some_and(|screen| screen.gdi == gdi);
        steady = if there && screens == before { steady + 1 } else { 0 };
        if steady >= 5 {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(5) {
            return if there { Ok(()) } else { Err("Windows hat den Hauptmonitor nicht gewechselt.".into()) };
        }
        before = screens;
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Die Flächen eines Monitors auf dem Desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub gdi: String,
    pub whole: Area,
    /// ohne die Taskleiste
    pub work: Area,
}

pub fn area(rect: RECT) -> Area {
    Area { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
}

pub fn screen(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize sagt, dass hinter MONITORINFO noch der Name Platz hat
    unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) }.as_bool().then(|| Screen {
        gdi: text(&info.szDevice),
        whole: area(info.monitorInfo.rcMonitor),
        work: area(info.monitorInfo.rcWork),
    })
}

pub fn main_screen() -> Option<Screen> {
    // SAFETY: ohne Zeiger; der Hauptmonitor liegt immer bei (0, 0)
    screen(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONULL) })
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
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Liest nur, auch in der CI: Dort gibt es genau einen Monitor, manchmal ohne Namen.
    #[test]
    fn there_is_one_main_monitor() {
        assert_eq!(screens().iter().filter(|screen| (screen.whole.left, screen.whole.top) == (0, 0)).count(), 1);
        for monitor in monitors().unwrap_or_default() {
            assert!(!monitor.device.name.is_empty() && screens().iter().any(|screen| screen.gdi == monitor.gdi));
        }
    }

    #[test]
    fn shifting_keeps_the_arrangement() {
        let mut config = Config { paths: vec![], modes: vec![] };
        for (x, y) in [(0, 0), (2560, 0), (5120, -300)] {
            let mut mode =
                DISPLAYCONFIG_MODE_INFO { infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, ..Default::default() };
            mode.Anonymous.sourceMode.position = windows::Win32::Foundation::POINTL { x, y };
            config.modes.push(mode);
        }
        let places = |config: &Config| -> Vec<(i32, i32)> {
            // SAFETY: oben ist überall sourceMode gesetzt
            config.modes.iter().map(|mode| unsafe { mode.Anonymous.sourceMode.position }).map(|p| (p.x, p.y)).collect()
        };
        config.shift((5120, -300));
        assert_eq!(places(&config), [(-5120, 300), (-2560, 300), (0, 0)]);
        config.shift((-5120, 300));
        assert_eq!(places(&config), [(0, 0), (2560, 0), (5120, -300)]);
    }
}
