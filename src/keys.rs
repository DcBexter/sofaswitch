//! Tasten: wie sie heißen und welche gerade gedrückt sind.
use crate::scene::Hotkey;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, HOT_KEY_MODIFIERS, MAPVK_VK_TO_VSC_EX, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, MapVirtualKeyW,
};

const CTRL: u16 = 0x11;
const ALT: u16 = 0x12;
const SHIFT: u16 = 0x10;
const LEFT_WIN: u16 = 0x5B;
const RIGHT_WIN: u16 = 0x5C;
pub const ESCAPE: u16 = 0x1B;

/// Der Name auf einer deutschen Tastatur, sonst der, den Windows kennt.
pub fn name(key: u16) -> String {
    let fixed = match key {
        0x08 => "Rücktaste",
        0x09 => "Tab",
        0x0D => "Eingabe",
        0x13 => "Pause",
        ESCAPE => "Esc",
        0x20 => "Leertaste",
        0x21 => "Bild auf",
        0x22 => "Bild ab",
        0x23 => "Ende",
        0x24 => "Pos1",
        0x25 => "Pfeil links",
        0x26 => "Pfeil hoch",
        0x27 => "Pfeil rechts",
        0x28 => "Pfeil runter",
        0x2C => "Druck",
        0x2D => "Einfg",
        0x2E => "Entf",
        0x30..=0x39 | 0x41..=0x5A => return char::from(key as u8).to_string(),
        0x60..=0x69 => return format!("Num {}", key - 0x60),
        0x70..=0x87 => return format!("F{}", key - 0x6F),
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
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
        _ => format!("Taste {key}"),
    }
}

/// Was gerade gedrückt ist. Ohne eine Taste neben Strg, Alt, Umschalt und Win ist `key` 0.
pub fn held() -> Hotkey {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_name() {
        assert_eq!((name(0x50), name(0x7B), name(0x61)), ("P".into(), "F12".into(), "Num 1".into()));
        assert!((0x08..0xFF).all(|key| !name(key).is_empty()));
    }
}
