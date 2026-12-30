//! Mit Windows starten: ein Eintrag für das eigene Konto, den auch der Task-Manager zeigt. Das Setup entfernt ihn wieder.
use crate::text::{t, tf};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// hier merkt sich der Task-Manager, was er abgeschaltet hat
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("SofaSwitch");
/// so hieß das Programm bis 0.2.0
const FORMER: PCWSTR = w!("Szenenwechsel");

/// Damit startet das Programm ohne Fenster.
pub const HIDDEN: &str = "--hidden";

fn command() -> Option<String> {
    Some(format!("\"{}\" {HIDDEN}", std::env::current_exe().ok()?.display()))
}

fn read(key: PCWSTR, name: PCWSTR, kind: windows::Win32::System::Registry::REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut data = vec![0u8; 4096];
    let mut size = data.len() as u32;
    // SAFETY: `size` nennt den Platz in `data`
    let done = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, kind, None, Some(data.as_mut_ptr().cast()), Some(&mut size))
    };
    done.is_ok().then(|| {
        data.truncate(size as usize);
        data
    })
}

pub fn is_on() -> bool {
    let entry = read(RUN, NAME, RRF_RT_REG_SZ).map(|data| {
        let wide: Vec<u16> =
            data.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        String::from_utf16_lossy(&wide).trim_end_matches('\0').to_owned()
    });
    entry.is_some() && entry == command() && !is_blocked(NAME)
}

/// Im Task-Manager abgeschaltet? Dann ist die erste Zahl ungerade.
fn is_blocked(name: PCWSTR) -> bool {
    read(APPROVED, name, RRF_RT_REG_BINARY).is_some_and(|data| data.first().is_some_and(|first| first % 2 == 1))
}

/// Der Eintrag unter dem früheren Namen. Wer ihn im Task-Manager abgeschaltet hat, bekommt keinen neuen.
pub fn rename_former() {
    if read(RUN, FORMER, RRF_RT_REG_SZ).is_some() && (is_blocked(FORMER) || set(true).is_ok()) {
        let _ = (remove(RUN, FORMER), remove(APPROVED, FORMER));
    }
}

fn remove(key: PCWSTR, name: PCWSTR) -> WIN32_ERROR {
    // SAFETY: beide Texte enden mit 0
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) } {
        ERROR_FILE_NOT_FOUND => WIN32_ERROR(0),
        other => other,
    }
}

pub fn set(on: bool) -> Result<(), String> {
    let done = if on {
        let command = command()
            .ok_or(t("Das Programm findet seine eigene Datei nicht.", "The program cannot find its own file."))?;
        let text = HSTRING::from(command);
        let bytes = (text.len() as u32 + 1) * 2;
        let REG_VALUE_TYPE(kind) = REG_SZ;
        // SAFETY: HSTRING endet mit 0, `bytes` zählt sie mit
        let written = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, kind, Some(text.as_ptr().cast()), bytes) };
        written.ok().and_then(|()| remove(APPROVED, NAME).ok())
    } else {
        remove(RUN, NAME).ok()
    };
    done.map_err(|error| {
        tf!(
            "Der Start mit Windows ließ sich nicht ändern. ({})",
            "Starting with Windows could not be changed. ({})",
            error.message()
        )
    })
}
