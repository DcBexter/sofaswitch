//! Welche Controller gerade an sind, egal ob von Xbox, PlayStation oder einem anderen Hersteller, und was auf ihnen
//! gedrückt ist. Tasten kennt Windows nur von denen, die sich wie einer von Xbox verhalten (XInput).
use crate::controller::{BLUETOOTH, USB};
use crate::scene::Device;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
    CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_FriendlyName};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
use windows::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RID_DEVICE_INFO, RIDI_DEVICEINFO,
    RIDI_DEVICENAME, RIM_TYPEHID,
};
use windows::core::HSTRING;

/// Ein Controller mit der Kennung seines Geräts in Windows. Manche melden sich mit mehreren Teilen.
type Found = Option<(String, Device)>;

pub fn all() -> Vec<Device> {
    // Name und Anschluss ändern sich nicht, solange der Pfad derselbe ist
    static KNOWN: Mutex<Option<HashMap<String, Found>>> = Mutex::new(None);
    let mut known = crate::shared::lock(&KNOWN);
    let paths = paths();
    let known = known.get_or_insert_default();
    known.retain(|path, _| paths.contains(path));
    let mut seen = Vec::new();
    let mut all = Vec::new();
    for path in paths {
        let found = known.entry(path).or_insert_with_key(|path| describe(&instance(path)?));
        if let Some((node, device)) = found
            && !seen.contains(node)
        {
            seen.push(node.clone());
            all.push(device.clone());
        }
    }
    all
}

/// Was Windows an Gamepads und Joysticks meldet.
fn paths() -> Vec<String> {
    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut length = 0;
    // SAFETY: ohne Liste schreibt Windows nur die Länge
    unsafe { GetRawInputDeviceList(None, &mut length, size) };
    // kommt dazwischen einer dazu, schlägt der Aufruf fehl, und in zwei Sekunden fragt das Programm wieder
    let mut all = vec![RAWINPUTDEVICELIST::default(); length as usize + 8];
    length = all.len() as u32;
    // SAFETY: `length` nennt den Platz in der Liste
    let found = unsafe { GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut length, size) };
    if found == u32::MAX {
        return Vec::new();
    }
    all.truncate(found as usize);
    all.iter().filter(|device| device.dwType == RIM_TYPEHID && is_controller(device)).filter_map(path).collect()
}

fn is_controller(device: &RAWINPUTDEVICELIST) -> bool {
    let mut size = size_of::<RID_DEVICE_INFO>() as u32;
    let mut info = RID_DEVICE_INFO { cbSize: size, ..Default::default() };
    // SAFETY: `size` ist die Größe von `info`
    let read = unsafe {
        GetRawInputDeviceInfoW(Some(device.hDevice), RIDI_DEVICEINFO, Some((&raw mut info).cast()), &mut size)
    };
    // SAFETY: dwType sagt, dass hier hid gilt
    let hid = unsafe { info.Anonymous.hid };
    // 1 heißt Schreibtischgerät, darin sind 4 Joysticks und 5 Gamepads
    read != u32::MAX && info.dwType == RIM_TYPEHID && hid.usUsagePage == 1 && matches!(hid.usUsage, 4 | 5)
}

fn path(device: &RAWINPUTDEVICELIST) -> Option<String> {
    let mut text = [0u16; 512];
    let mut size = text.len() as u32;
    // SAFETY: `size` zählt hier Zeichen und passt zu `text`
    let read = unsafe {
        GetRawInputDeviceInfoW(Some(device.hDevice), RIDI_DEVICENAME, Some(text.as_mut_ptr().cast()), &mut size)
    };
    (read != u32::MAX).then(|| until_zero(&text))
}

fn until_zero(text: &[u16]) -> String {
    String::from_utf16_lossy(text.split(|sign| *sign == 0).next().unwrap_or_default())
}

/// `\\?\HID#A#B#{…}` ist das Gerät `HID\A\B`.
fn instance(path: &str) -> Option<String> {
    Some(path.strip_prefix(r"\\?\")?.rsplit_once('#')?.0.replace('#', "\\").to_uppercase())
}

/// Ein Gerät in Windows: seine Kennung, sein Name dort und wie es sich am Anschluss selbst nennt.
struct Node {
    id: String,
    name: Option<String>,
    reported: Option<String>,
}

fn describe(instance: &str) -> Found {
    from_nodes(instance, &nodes(instance))
}

/// Vom Teil, der die Eingaben liefert, hinauf bis zu dem, woran alles hängt.
fn nodes(instance: &str) -> Vec<Node> {
    let (mut node, mut all) = (0, Vec::new());
    // SAFETY: `node` lebt länger als der Aufruf
    let mut found = unsafe { CM_Locate_DevNodeW(&mut node, &HSTRING::from(instance), CM_LOCATE_DEVNODE_NORMAL) };
    while found == CR_SUCCESS
        && all.len() < 8
        && let Some(id) = id_of(node)
    {
        let name = text(node, &DEVPKEY_Device_FriendlyName);
        all.push(Node { id, name, reported: text(node, &DEVPKEY_Device_BusReportedDeviceDesc) });
        // SAFETY: `node` lebt länger als der Aufruf
        found = unsafe { CM_Get_Parent(&mut node, node, 0) };
    }
    all
}

/// Das Gerät selbst ist das erste am USB oder alles mit derselben Bluetooth-Adresse.
fn from_nodes(instance: &str, nodes: &[Node]) -> Found {
    let (vendor, product) = vendor_and_product(instance).unwrap_or_default();
    let mut bluetooth: Option<(String, Option<String>)> = None;
    for node in nodes {
        if node.id.starts_with("BTH") {
            if let Some(address) = address(&node.id) {
                let name = node.name.clone().filter(|_| node.id.contains(r"\DEV_"));
                bluetooth = Some((address, name));
            }
        } else if bluetooth.is_some() {
            // ab hier kommt der Bluetooth-Adapter, und der steckt oft selbst am USB
            break;
        } else if let Some(device) = usb(&node.id, || node.reported.clone()) {
            return Some((node.id.clone(), device));
        }
    }
    let (node, id, name) = match bluetooth {
        Some((address, name)) => (format!("{BLUETOOTH}{address}"), format!("{BLUETOOTH}{address}"), name),
        None => (instance.to_owned(), format!("{USB}{vendor}:{product}"), None),
    };
    Some((node, Device { id, name: known_name(&vendor, &product, name) }))
}

fn usb(id: &str, name: impl FnOnce() -> Option<String>) -> Option<Device> {
    // unter dieser Nummer reicht Windows Controller von Xbox nur weiter, darüber steht der echte
    const PASSED_ON: &str = "PID_02FF";
    // nur ein Teil eines Geräts
    if !id.starts_with(r"USB\VID_") || [PASSED_ON, "&IG_", "&MI_"].iter().any(|part| id.contains(part)) {
        return None;
    }
    let (vendor, product) = vendor_and_product(id)?;
    let serial = id.rsplit('\\').next().filter(|serial| !serial.contains('&'));
    let serial = serial.map(|serial| format!(":{serial}")).unwrap_or_default();
    Some(Device { id: format!("{USB}{vendor}:{product}{serial}"), name: known_name(&vendor, &product, name()) })
}

/// „VID_045E&PID_0B13“ oder über Bluetooth „VID&02045E_PID&0B13“
fn vendor_and_product(id: &str) -> Option<(String, String)> {
    let after = |word: &str| {
        let rest = id.split_once(word)?.1;
        let digits: String = rest.chars().skip(1).take_while(char::is_ascii_hexdigit).collect();
        digits.len().checked_sub(4).map(|start| digits[start..].to_owned())
    };
    Some((after("VID")?, after("PID")?))
}

/// Die Bluetooth-Adresse in der Kennung eines Geräts. In den Klammern steht nur, welcher Dienst es ist.
fn address(id: &str) -> Option<String> {
    let without: String = id.split('{').map(|part| part.split_once('}').map_or(part, |(_, rest)| rest)).collect();
    let mut parts = without.split(|sign: char| !sign.is_ascii_alphanumeric());
    let is_address = |part: &&str| part.len() == 12 && part.chars().all(|sign| sign.is_ascii_hexdigit());
    parts.find(|part| is_address(part) && part.chars().any(|sign| sign != '0')).map(str::to_owned)
}

/// Einige nennen sich nur „Wireless Controller“ oder gar nicht.
fn known_name(vendor: &str, product: &str, name: Option<String>) -> String {
    match (vendor, product) {
        ("054C", "05C4" | "09CC") => "DualShock 4".into(),
        ("054C", "0CE6") => "DualSense".into(),
        ("054C", "0DF2") => "DualSense Edge".into(),
        ("057E", "2009") => "Switch Pro Controller".into(),
        _ => name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| if vendor == "045E" { "Xbox Controller" } else { "Controller" }.into()),
    }
}

fn id_of(node: u32) -> Option<String> {
    let mut text = [0u16; 512];
    // SAFETY: `text` lebt länger als der Aufruf, der dessen Länge kennt
    let read = unsafe { CM_Get_Device_IDW(node, &mut text, 0) };
    (read == CR_SUCCESS).then(|| until_zero(&text).to_uppercase())
}

fn text(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut text = [0u16; 256];
    let mut size = size_of_val(&text) as u32;
    let mut kind = Default::default();
    // SAFETY: `size` ist die Größe von `text` in Bytes
    let read = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(text.as_mut_ptr().cast()), &mut size, 0) };
    (read == CR_SUCCESS).then(|| until_zero(&text).trim().to_owned())
}

/// Liest, was gerade gedrückt ist, auf allen Controllern zusammen.
pub struct Buttons {
    present: [bool; 4],
    looked: Option<Instant>,
}

impl Buttons {
    pub fn new() -> Self {
        Buttons { present: [false; 4], looked: None }
    }

    pub fn read(&mut self) -> u16 {
        // leere Plätze zu fragen dauert, das genügt alle zwei Sekunden
        let all = self.looked.is_none_or(|looked| looked.elapsed() > Duration::from_secs(2));
        if all {
            self.looked = Some(Instant::now());
        }
        let mut held = 0;
        for (index, present) in self.present.iter_mut().enumerate().filter(|(_, present)| all || **present) {
            let mut state = XINPUT_STATE::default();
            // SAFETY: `state` lebt länger als der Aufruf
            *present = unsafe { XInputGetState(index as u32, &mut state) } == 0;
            if *present {
                let pad = state.Gamepad;
                let trigger = |value: u8, bit: u16| if value > 127 { 1 << bit } else { 0 };
                held |= pad.wButtons.0 & 0xF3FF | trigger(pad.bLeftTrigger, 10) | trigger(pad.bRightTrigger, 11);
            }
        }
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_ids_of_windows_say() {
        let xbox = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}&Dev&VID_045e&PID_0b13&REV_0509&0a1b2c3d4e5f&IG_00#a&1&0&0000#{4d1e55b2}";
        let id = instance(xbox).unwrap();
        assert!(id.starts_with(r"HID\{00001812") && id.ends_with(r"\A&1&0&0000"));
        assert_eq!(vendor_and_product(&id), Some(("045E".into(), "0B13".into())));
        assert_eq!(address(&id).as_deref(), Some("0A1B2C3D4E5F"));
        assert_eq!(address(r"BTHLE\DEV_0A1B2C3D4E5F\B&1A2B3C4&0&0A1B2C3D4E5F").as_deref(), Some("0A1B2C3D4E5F"));
        let sony =
            r"BTHENUM\{00001124-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0CE6\8&1A2B&0&A0AB51C2D3E4_C00000000";
        assert_eq!(address(sony).as_deref(), Some("A0AB51C2D3E4"));
        assert_eq!(vendor_and_product(sony), Some(("054C".into(), "0CE6".into())));
        assert_eq!(address(r"BTH\MS_BTHBRB\8&1&0&1"), None);

        let of = |id: &str| usb(id, || Some("Pad".into())).map(|device| (device.id, device.name));
        assert_eq!(of(r"USB\VID_045E&PID_0B12\3039"), Some(("usb:045E:0B12:3039".into(), "Pad".into())));
        assert_eq!(of(r"USB\VID_054C&PID_0CE6\6&1&0&3"), Some(("usb:054C:0CE6".into(), "DualSense".into())));
        assert_eq!(of(r"USB\VID_045E&PID_02FF&IG_00\1"), None);
        assert_eq!(of(r"USB\VID_1234&PID_5678&MI_03\7&1"), None);
    }

    /// Zwei Controller an einem Bluetooth-Adapter, der selbst am USB steckt.
    #[test]
    fn the_bluetooth_adapter_is_no_controller() {
        let pad = |address: &str| {
            let node = |id: String, name: Option<&str>, reported: &str| Node {
                id: id.to_uppercase(),
                name: name.map(Into::into),
                reported: Some(reported.into()),
            };
            let service = "{00001812-0000-1000-8000-00805F9B34FB}";
            let instance = format!(r"HID\{service}&DEV&VID_045E&PID_0B13&REV_0515&{address}&IG_00\D&9A8B7C6&0&0000");
            let nodes = [
                node(instance.clone(), None, ""),
                node(
                    format!(r"BTHLEDevice\{service}_Dev_VID&02045e_PID&0b13_REV&0515_{address}\c&2468ace&0&0016"),
                    None,
                    "Bluetooth LE Service",
                ),
                node(
                    format!(r"BTHLE\Dev_{address}\b&1a2b3c4&0&{address}"),
                    Some("Xbox Wireless Controller"),
                    "Bluetooth LE Device",
                ),
                node(r"BTH\MS_BTHLE\a&5d6e7f8&0&3".into(), None, ""),
                node(r"USB\VID_2357&PID_0604\0123456789AB".into(), None, "TP-Link UB500 Adapter"),
            ];
            from_nodes(&instance, &nodes).unwrap()
        };
        let (one, other) = (pad("0A1B2C3D4E5F"), pad("0A1B2C3D4E60"));
        assert_eq!(one.1, Device { id: "bt:0A1B2C3D4E5F".into(), name: "Xbox Wireless Controller".into() });
        assert_ne!(one.0, other.0);
        assert_ne!(one.1.id, other.1.id);

        let cable = Node { id: r"USB\VID_045E&PID_0B12\3039".into(), name: None, reported: Some("Controller".into()) };
        assert_eq!(from_nodes(r"HID\VID_045E&PID_02FF&IG_00\1", &[cable]).unwrap().1.id, "usb:045E:0B12:3039");
    }

    /// Zeigt mit --nocapture, was gerade an ist. Ohne Controller ist die Liste leer.
    #[test]
    fn every_controller_has_a_name_and_a_connection() {
        let all = all();
        println!("{all:?} {:#x}", Buttons::new().read());
        assert!(all.iter().all(|pad| !pad.name.is_empty() && [USB, BLUETOOTH].iter().any(|by| pad.id.starts_with(by))));
    }
}
