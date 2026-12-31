//! Welche Controller gerade an sind, egal ob von Xbox, PlayStation oder einem anderen Hersteller, und was auf ihnen
//! gedrückt ist. Lesen darf das, wer am Computer angemeldet ist.
use crate::controller::{BLUETOOTH, USB};
use crate::scene::Device;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

/// Die Taste, die jedes Gamepad hat (`BTN_SOUTH`). Damit fallen Bewegungssensoren und Touchflächen weg.
const BUTTON: usize = 0x130;

pub fn all() -> Vec<Device> {
    found().into_iter().map(|(_, device)| device).collect()
}

/// Mit dem Namen in `/dev/input`.
fn found() -> Vec<(String, Device)> {
    let inputs = std::fs::read_dir("/sys/class/input").into_iter().flatten().flatten();
    let mut all: Vec<_> = inputs
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok().filter(|name| name.starts_with("event"))?;
            Some((name, describe(&entry.path().join("device"))?))
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn describe(folder: &Path) -> Option<Device> {
    let text = |file: &str| Some(std::fs::read_to_string(folder.join(file)).ok()?.trim().to_uppercase());
    if !has_button(&text("capabilities/key")?) {
        return None;
    }
    let name = std::fs::read_to_string(folder.join("name")).unwrap_or_default().trim().to_owned();
    let [bus, vendor, product] = ["id/bustype", "id/vendor", "id/product"].map(|file| text(file).unwrap_or_default());
    let serial = text("uniq").unwrap_or_default().replace(':', "");
    let id = match (bus.as_str(), serial.as_str()) {
        ("0005", "") => format!("{BLUETOOTH}{vendor}{product}"),
        ("0005", address) => format!("{BLUETOOTH}{address}"),
        (_, "") => format!("{USB}{vendor}:{product}"),
        (_, serial) => format!("{USB}{vendor}:{product}:{serial}"),
    };
    Some(Device { id, name: if name.is_empty() { "Controller".into() } else { name } })
}

/// Der Kernel schreibt die Tasten als Bits in Gruppen zu 64, die höchste zuerst.
fn has_button(keys: &str) -> bool {
    let group = keys.split_whitespace().rev().nth(BUTTON / 64);
    group.and_then(|group| u64::from_str_radix(group, 16).ok()).is_some_and(|bits| bits >> (BUTTON % 64) & 1 == 1)
}

/// Was der Kernel meldet, sobald sich etwas ändert: Zeit (16 Byte), Art, Nummer und Wert.
const EVENT: usize = 24;

/// Was ein Ereignis an den gedrückten Tasten ändert.
fn after(held: u16, event: &[u8]) -> u16 {
    let number = |at: usize| u16::from_ne_bytes([event[at], event[at + 1]]);
    let value = i32::from_ne_bytes([event[20], event[21], event[22], event[23]]);
    let set = |held: u16, bit: u16, on: bool| if on { held | 1 << bit } else { held & !(1 << bit) };
    match (number(16), number(18)) {
        (1, code) => {
            let bit = match code {
                0x130 => 12, // A
                0x131 => 13, // B
                0x133 => 14, // X
                0x134 => 15, // Y
                0x136 => 8,  // LB
                0x137 => 9,  // RB
                0x138 => 10, // LT
                0x139 => 11, // RT
                0x13A => 5,  // Ansicht
                0x13B => 4,  // Menü
                0x13D => 6,  // L3
                0x13E => 7,  // R3
                0x220..=0x223 => code - 0x220,
                _ => return held,
            };
            set(held, bit, value != 0)
        }
        // SYN_DROPPED: Der Kernel hat etwas verworfen. Lieber gilt nichts als gedrückt als etwas, das längst los ist.
        (0, 3) => 0,
        // das Steuerkreuz als Achsen: links und rechts, oben und unten
        (3, 0x10) => set(set(held, 2, value < 0), 3, value > 0),
        (3, 0x11) => set(set(held, 0, value < 0), 1, value > 0),
        _ => held,
    }
}

/// Liest, was gerade gedrückt ist, auf allen Controllern zusammen.
pub struct Buttons {
    open: HashMap<String, (File, u16)>,
    looked: Option<Instant>,
}

impl Buttons {
    pub fn new() -> Self {
        Buttons { open: HashMap::new(), looked: None }
    }

    pub fn read(&mut self) -> u16 {
        if self.looked.is_none_or(|looked| looked.elapsed() > Duration::from_secs(2)) {
            self.looked = Some(Instant::now());
            for (name, _) in found() {
                if !self.open.contains_key(&name)
                    && let Some(file) = open(&name)
                {
                    self.open.insert(name, (file, 0));
                }
            }
        }
        let mut held = 0;
        self.open.retain(|_, (file, own)| {
            let mut events = [0u8; EVENT * 64];
            loop {
                match file.read(&mut events) {
                    Ok(0) => return false,
                    Ok(length) => {
                        let events = events[..length].as_chunks::<EVENT>().0;
                        *own = events.iter().fold(*own, |held, event| after(held, event));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    // ausgeschaltet
                    Err(_) => return false,
                }
            }
            held |= *own;
            true
        });
        held
    }
}

fn open(name: &str) -> Option<File> {
    // nicht warten, bis jemand etwas drückt
    const O_NONBLOCK: i32 = 0o4000;
    OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(Path::new("/dev/input").join(name)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::button;

    #[test]
    fn a_gamepad_and_a_keyboard() {
        // Xbox-Controller
        assert!(has_button("7cdb000000000000 0 0 0 0\n"));
        assert!(!has_button("10000 7 ff9f207ac14057ff febeffdfffefffff fffffffffffffffe"));
        assert!(!has_button("0"));
    }

    #[test]
    fn what_is_held_after_some_events() {
        let event = |kind: u16, code: u16, value: i32| {
            let mut all = vec![0u8; 16];
            all.extend(kind.to_ne_bytes().into_iter().chain(code.to_ne_bytes()).chain(value.to_ne_bytes()));
            all
        };
        let held = after(after(0, &event(1, 0x130, 1)), &event(3, 0x11, 1));
        assert_eq!(held, button::A | button::DOWN);
        assert_eq!(after(held, &event(3, 0x11, -1)), button::A | button::UP);
        assert_eq!(after(held, &event(3, 0x11, 0)), button::A);
        assert_eq!(after(held, &event(1, 0x130, 0)), button::DOWN);
        assert_eq!(after(held, &event(0, 0, 0)), held);
        // Der Kernel hat Ereignisse verworfen, vielleicht auch das Loslassen
        assert_eq!(after(held, &event(0, 3, 0)), 0);
    }
}
