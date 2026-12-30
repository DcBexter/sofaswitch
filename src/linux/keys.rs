//! Tasten: wie sie heißen, welche gerade gedrückt sind, und unter X11 die Tastenkürzel selbst.
use super::is_wayland;
use super::x11::{X11, x11};
pub use crate::key_names::ESCAPE;
use crate::scene::Hotkey;
use crate::text::tf;
use eframe::egui;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt, GrabMode, KeyButMask, ModMask};

pub fn name(key: u16) -> String {
    crate::key_names::name(key).unwrap_or_else(|| tf!("Taste {key}", "Key {key}"))
}

/// Tastencode von Windows, Nummer und Name unter Linux
const OTHERS: &[(u16, u32, &str)] = &[
    (0x08, 0xFF08, "BackSpace"),
    (0x09, 0xFF09, "Tab"),
    (0x0D, 0xFF0D, "Return"),
    (0x13, 0xFF13, "Pause"),
    (ESCAPE, 0xFF1B, "Escape"),
    (0x20, 0x20, "space"),
    (0x21, 0xFF55, "Page_Up"),
    (0x22, 0xFF56, "Page_Down"),
    (0x23, 0xFF57, "End"),
    (0x24, 0xFF50, "Home"),
    (0x25, 0xFF51, "Left"),
    (0x26, 0xFF52, "Up"),
    (0x27, 0xFF53, "Right"),
    (0x28, 0xFF54, "Down"),
    (0x2C, 0xFF61, "Print"),
    (0x2D, 0xFF63, "Insert"),
    (0x2E, 0xFFFF, "Delete"),
];

/// Nummer (Keysym) und Name, unter denen Linux die Taste kennt.
fn symbol(key: u16) -> Option<(u32, String)> {
    let sign = |code: u32| char::from_u32(code).map(String::from);
    match key {
        0x30..=0x39 => Some((key.into(), sign(key.into())?)),
        // ohne Umschalt, also klein
        0x41..=0x5A => Some((u32::from(key) + 0x20, sign(u32::from(key) + 0x20)?)),
        0x60..=0x69 => Some((0xFFB0 + u32::from(key - 0x60), format!("KP_{}", key - 0x60))),
        0x70..=0x87 => Some((0xFFBE + u32::from(key - 0x70), format!("F{}", key - 0x6F))),
        _ => OTHERS.iter().find(|other| other.0 == key).map(|other| (other.1, other.2.to_owned())),
    }
}

fn key_of(symbol: u32) -> Option<u16> {
    match symbol {
        0x30..=0x39 => Some(symbol as u16),
        0x61..=0x7A => Some(symbol as u16 - 0x20),
        0xFFB0..=0xFFB9 => Some((symbol - 0xFFB0) as u16 + 0x60),
        0xFFBE..=0xFFD5 => Some((symbol - 0xFFBE) as u16 + 0x70),
        _ => OTHERS.iter().find(|other| other.1 == symbol).map(|other| other.0),
    }
}

/// So schreibt das Portal ein Tastenkürzel, etwa `CTRL+ALT+p`.
pub fn trigger(hotkey: Hotkey) -> Option<String> {
    let held = [(hotkey.ctrl, "CTRL"), (hotkey.alt, "ALT"), (hotkey.shift, "SHIFT"), (hotkey.win, "LOGO")];
    let mut parts: Vec<String> = held.iter().filter(|part| part.0).map(|part| part.1.to_owned()).collect();
    parts.push(symbol(hotkey.key)?.1);
    Some(parts.join("+"))
}

/// Was gerade gedrückt ist. Ohne eine Taste neben Strg, Alt, Umschalt und Win ist `key` 0.
pub fn held(ctx: &egui::Context) -> Hotkey {
    if is_wayland() {
        // andere Tasten als die eigenen verrät Wayland nicht
        return ctx.input(held_in_window);
    }
    x11().ok().and_then(|x| held_in_x11(x).ok()).unwrap_or_default()
}

fn held_in_window(input: &egui::InputState) -> Hotkey {
    // Strg + C, X und V kommen nur als fertiger Befehl an
    let command = input.events.iter().find_map(|event| match event {
        egui::Event::Copy => Some(0x43),
        egui::Event::Cut => Some(0x58),
        egui::Event::Paste(_) => Some(0x56),
        _ => None,
    });
    let egui::Modifiers { alt, ctrl, shift, .. } = input.modifiers;
    let key = input.keys_down.iter().find_map(|key| key_in_window(key.name())).or(command).unwrap_or(0);
    Hotkey { ctrl, alt, shift, win: false, key }
}

fn key_in_window(name: &str) -> Option<u16> {
    if let [sign @ (b'A'..=b'Z' | b'0'..=b'9')] = name.as_bytes() {
        return Some((*sign).into());
    }
    if let Some(number) = name.strip_prefix('F').and_then(|number| number.parse::<u16>().ok()) {
        return (1..=24).contains(&number).then(|| 0x6F + number);
    }
    let known = [
        ("Backspace", 0x08),
        ("Tab", 0x09),
        ("Enter", 0x0D),
        ("Escape", ESCAPE),
        ("Space", 0x20),
        ("PageUp", 0x21),
        ("PageDown", 0x22),
        ("End", 0x23),
        ("Home", 0x24),
        ("Left", 0x25),
        ("Up", 0x26),
        ("Right", 0x27),
        ("Down", 0x28),
        ("Insert", 0x2D),
        ("Delete", 0x2E),
    ];
    known.iter().find(|key| key.0 == name).map(|key| key.1)
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Welche Zeichen jede Taste trägt, ab der ersten Taste, die es gibt.
struct Layout {
    first: u8,
    width: usize,
    symbols: Vec<u32>,
}

impl Layout {
    fn read(x: &X11) -> Result<Self> {
        let (first, last) = (x.connection.setup().min_keycode, x.connection.setup().max_keycode);
        let read = x.connection.get_keyboard_mapping(first, last - first + 1)?.reply()?;
        Ok(Layout { first, width: read.keysyms_per_keycode.max(1).into(), symbols: read.keysyms })
    }

    /// Ohne und mit Umschalt, mehr zählt für Tastenkürzel nicht.
    fn of(&self, code: u8) -> &[u32] {
        let row = self.symbols.chunks(self.width).nth(usize::from(code.saturating_sub(self.first)));
        row.map_or(&[], |row| &row[..row.len().min(2)])
    }

    fn codes(&self, symbol: u32) -> Vec<u8> {
        (self.first..=u8::MAX).filter(|code| self.of(*code).contains(&symbol)).collect()
    }
}

fn held_in_x11(x: &X11) -> Result<Hotkey> {
    static LAYOUT: OnceLock<Option<Layout>> = OnceLock::new();
    let layout = LAYOUT.get_or_init(|| Layout::read(x).ok()).as_ref().ok_or("keine Tastatur")?;
    let down = x.connection.query_keymap()?.reply()?.keys;
    let mask = x.connection.query_pointer(x.root)?.reply()?.mask;
    let codes = (8..=u8::MAX).filter(|code| down[usize::from(code / 8)] & (1 << (code % 8)) != 0);
    let key = codes.into_iter().find_map(|code| layout.of(code).iter().find_map(|symbol| key_of(*symbol)));
    Ok(Hotkey {
        ctrl: mask.contains(KeyButMask::CONTROL),
        alt: mask.contains(KeyButMask::MOD1),
        shift: mask.contains(KeyButMask::SHIFT),
        win: mask.contains(KeyButMask::MOD4),
        key: key.unwrap_or(0),
    })
}

/// Die Tastenkürzel unter X11. Jedes ist eine Taste, die nur dieses Programm bekommt.
pub struct Grabs {
    x: X11,
    /// Taste, was dazu gedrückt ist, das Kürzel selbst
    all: Mutex<Vec<(u8, u16, Hotkey)>>,
}

/// Hochstellen und Num ändern an einem Kürzel nichts.
const LOCKS: [u16; 4] = [0, 0x02, 0x10, 0x12];
const HELD: u16 = 0x01 | 0x04 | 0x08 | 0x40;

impl Grabs {
    pub fn new() -> Option<Self> {
        Some(Grabs { x: X11::connect().ok()?, all: Mutex::default() })
    }

    pub fn release(&self) {
        for (code, held, _) in crate::shared::lock(&self.all).drain(..) {
            for lock in LOCKS {
                let _ = self.x.connection.ungrab_key(code, self.x.root, ModMask::from(held | lock));
            }
        }
        let _ = self.x.connection.flush();
    }

    /// Gibt zurück, welche schon vergeben sind.
    pub fn register(&self, hotkeys: &[Option<Hotkey>]) -> Vec<usize> {
        self.release();
        let Ok(layout) = Layout::read(&self.x) else {
            // ohne Tastatur ist keines angemeldet
            return (0..hotkeys.len()).filter(|index| hotkeys[*index].is_some()).collect();
        };
        let failed = |(index, hotkey): (usize, &Option<Hotkey>)| {
            let hotkey = (*hotkey)?;
            let codes = symbol(hotkey.key).map(|symbol| layout.codes(symbol.0)).unwrap_or_default();
            let parts = [(hotkey.shift, 0x01), (hotkey.ctrl, 0x04), (hotkey.alt, 0x08), (hotkey.win, 0x40)];
            let held = parts.iter().filter(|part| part.0).fold(0, |all, part| all | part.1);
            let done = !codes.is_empty() && codes.iter().all(|code| self.grab(*code, held, hotkey));
            (!done).then_some(index)
        };
        hotkeys.iter().enumerate().filter_map(failed).collect()
    }

    fn grab(&self, code: u8, held: u16, hotkey: Hotkey) -> bool {
        let mut all = crate::shared::lock(&self.all);
        if all.iter().any(|grab| (grab.0, grab.1) == (code, held)) {
            return false;
        }
        all.push((code, held, hotkey));
        LOCKS.iter().all(|lock| {
            let (held, mode) = (ModMask::from(held | lock), GrabMode::ASYNC);
            let asked = self.x.connection.grab_key(true, self.x.root, held, code, mode, mode);
            asked.is_ok_and(|asked| asked.check().is_ok())
        })
    }

    /// Kehrt erst zurück, wenn der Bildschirm nicht mehr antwortet.
    pub fn listen(&self, pressed: impl Fn(Hotkey)) {
        let mut last = (0, Instant::now() - Duration::from_secs(9));
        while let Ok(event) = self.x.connection.wait_for_event() {
            let Event::KeyPress(event) = event else { continue };
            // wer die Taste hält, wechselt trotzdem nur einmal
            let again = last.0 == event.detail && last.1.elapsed() < Duration::from_millis(700);
            last = (event.detail, Instant::now());
            let held = u16::from(event.state) & HELD;
            let found =
                crate::shared::lock(&self.all).iter().find(|grab| (grab.0, grab.1) == (event.detail, held)).copied();
            if let Some((_, _, hotkey)) = found.filter(|_| !again) {
                pressed(hotkey);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_there_and_back() {
        for key in
            (0x30..=0x39).chain(0x41..=0x5A).chain(0x60..=0x69).chain(0x70..=0x87).chain(OTHERS.iter().map(|k| k.0))
        {
            assert_eq!(symbol(key).and_then(|symbol| key_of(symbol.0)), Some(key));
        }
        assert_eq!(symbol(0xAD), None);
    }

    #[test]
    fn a_trigger_for_the_portal() {
        let hotkey = Hotkey { ctrl: true, alt: true, key: 0x50, ..Default::default() };
        assert_eq!(trigger(hotkey).as_deref(), Some("CTRL+ALT+p"));
        assert_eq!(trigger(Hotkey { win: true, key: 0x70, ..Default::default() }).as_deref(), Some("LOGO+F1"));
    }

    #[test]
    fn keys_of_the_window() {
        let key = |key: egui::Key| key_in_window(key.name());
        assert_eq!(
            (key(egui::Key::P), key(egui::Key::Num7), key(egui::Key::F12)),
            (Some(0x50), Some(0x37), Some(0x7B))
        );
        assert_eq!((key(egui::Key::ArrowLeft), key(egui::Key::PageUp)), (Some(0x25), Some(0x21)));
        assert_eq!((key(egui::Key::F25), key(egui::Key::Comma)), (None, None));
    }
}
