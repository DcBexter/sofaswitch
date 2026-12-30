//! Wie Tasten auf einer deutschen Tastatur heißen. Die Nummern sind die Tastencodes von Windows, auch unter Linux.

pub const ESCAPE: u16 = 0x1B;

pub fn name(key: u16) -> Option<String> {
    Some(match key {
        0x08 => "Rücktaste".into(),
        0x09 => "Tab".into(),
        0x0D => "Eingabe".into(),
        0x13 => "Pause".into(),
        ESCAPE => "Esc".into(),
        0x20 => "Leertaste".into(),
        0x21 => "Bild auf".into(),
        0x22 => "Bild ab".into(),
        0x23 => "Ende".into(),
        0x24 => "Pos1".into(),
        0x25 => "Pfeil links".into(),
        0x26 => "Pfeil hoch".into(),
        0x27 => "Pfeil rechts".into(),
        0x28 => "Pfeil runter".into(),
        0x2C => "Druck".into(),
        0x2D => "Einfg".into(),
        0x2E => "Entf".into(),
        0x30..=0x39 | 0x41..=0x5A => char::from(key as u8).to_string(),
        0x60..=0x69 => format!("Num {}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        _ => return None,
    })
}
