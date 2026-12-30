//! Wie Tasten heißen. Die Nummern sind die Tastencodes von Windows, auch unter Linux.

use crate::text::t;

pub const ESCAPE: u16 = 0x1B;

pub fn name(key: u16) -> Option<String> {
    Some(match key {
        0x08 => t("Rücktaste", "Backspace").into(),
        0x09 => "Tab".into(),
        0x0D => t("Eingabe", "Enter").into(),
        0x13 => "Pause".into(),
        ESCAPE => "Esc".into(),
        0x20 => t("Leertaste", "Space").into(),
        0x21 => t("Bild auf", "Page up").into(),
        0x22 => t("Bild ab", "Page down").into(),
        0x23 => t("Ende", "End").into(),
        0x24 => t("Pos1", "Home").into(),
        0x25 => t("Pfeil links", "Left arrow").into(),
        0x26 => t("Pfeil hoch", "Up arrow").into(),
        0x27 => t("Pfeil rechts", "Right arrow").into(),
        0x28 => t("Pfeil runter", "Down arrow").into(),
        0x2C => t("Druck", "Print screen").into(),
        0x2D => t("Einfg", "Insert").into(),
        0x2E => t("Entf", "Delete").into(),
        0x30..=0x39 | 0x41..=0x5A => char::from(key as u8).to_string(),
        0x60..=0x69 => format!("Num {}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        _ => return None,
    })
}
