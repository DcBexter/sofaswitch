//! Tasten: wie sie heißen und welche gerade gedrückt sind.
pub use crate::key_names::ESCAPE;
use crate::scene::Hotkey;
use crate::text::tf;
use eframe::egui;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, HOT_KEY_MODIFIERS, MAPVK_VK_TO_VSC_EX, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, MapVirtualKeyW,
};

const CTRL: u16 = 0x11;
const ALT: u16 = 0x12;
const SHIFT: u16 = 0x10;
const LEFT_WIN: u16 = 0x5B;
const RIGHT_WIN: u16 = 0x5C;

/// Der eigene Name, sonst der, den Windows kennt.
pub fn name(key: u16) -> String {
    if let Some(name) = crate::key_names::name(key) {
        return name;
    }
    let mut text = [0u16; 32];
    // SAFETY: `text` lebt länger als der Aufruf, seine Länge geht mit
    let length = unsafe {
        let scan = MapVirtualKeyW(key.into(), MAPVK_VK_TO_VSC_EX);
        let extended = scan & 0xE000 == 0xE000;
        GetKeyNameTextW(((scan & 0xFF) << 16 | u32::from(extended) << 24) as i32, &mut text)
    };
    match length {
        1.. => String::from_utf16_lossy(&text[..length as usize]),
        _ => tf!("Taste {key}", "Key {key}"),
    }
}

/// Was gerade gedrückt ist. Ohne eine Taste neben Strg, Alt, Umschalt und Win ist `key` 0.
///
/// Fragt Windows statt egui: Das kennt weder die Windows-Taste noch alle anderen.
pub fn held(_: &egui::Context) -> Hotkey {
    // SAFETY: ohne Zeiger; das oberste Bit sagt, ob die Taste unten ist
    let down = |key: u16| unsafe { GetAsyncKeyState(key.into()) } < 0;
    // davor liegen die Maustasten
    let others = (0x08..0xFFu16).filter(|key| !matches!(*key, SHIFT..=ALT | LEFT_WIN | RIGHT_WIN | 0xA0..=0xA5));
    Hotkey {
        ctrl: down(CTRL),
        alt: down(ALT),
        shift: down(SHIFT),
        win: down(LEFT_WIN) || down(RIGHT_WIN),
        key: others.into_iter().find(|key| down(*key)).unwrap_or(0),
    }
}

pub fn modifiers(hotkey: Hotkey) -> HOT_KEY_MODIFIERS {
    let held = [(hotkey.ctrl, MOD_CONTROL), (hotkey.alt, MOD_ALT), (hotkey.shift, MOD_SHIFT), (hotkey.win, MOD_WIN)];
    held.iter().filter(|part| part.0).fold(MOD_NOREPEAT, |all, part| all | part.1)
}

/// Das Kürzel, wie Windows es in `WM_HOTKEY` nennt: unten, was dazu gedrückt ist, darüber die Taste.
pub fn from_message(l: isize) -> Hotkey {
    let has = |part: HOT_KEY_MODIFIERS| l as u32 & part.0 != 0;
    Hotkey {
        ctrl: has(MOD_CONTROL),
        alt: has(MOD_ALT),
        shift: has(MOD_SHIFT),
        win: has(MOD_WIN),
        key: (l as u32 >> 16) as u16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hotkey_comes_back_from_windows() {
        let hotkey = Hotkey { ctrl: true, win: true, key: 0x57, ..Default::default() };
        let message = u32::from(hotkey.key) << 16 | (modifiers(hotkey).0 & !MOD_NOREPEAT.0);
        assert_eq!(from_message(message as isize), hotkey);
    }

    #[test]
    fn every_key_has_a_name() {
        assert_eq!((name(0x50), name(0x7B), name(0x61)), ("P".into(), "F12".into(), "Num 1".into()));
        assert!((0x08..0xFF).all(|key| !name(key).is_empty()));
    }
}
