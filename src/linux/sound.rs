//! Welche Ausgabegeräte es gibt und welches davon der Standard ist, über `pactl`. Das spricht mit PipeWire und mit
//! PulseAudio.
//!
//! Eine Karte mit mehreren Anschlüssen, etwa eine Grafikkarte mit zwei Fernsehern, zeigt immer nur den Ausgang, auf den
//! sie gerade gestellt ist. Die anderen stehen hier trotzdem in der Liste, und zum Umstellen wechselt die Karte ihr
//! Profil.
use super::output_of;
use crate::scene::Device;
use crate::text::tf;
use serde_json::Value;
use std::time::{Duration, Instant};

pub fn set_up_thread() {}

/// Ein Ausgang, der erst mit einem anderen Profil seiner Karte da ist.
#[derive(Debug, PartialEq)]
struct Hidden {
    device: Device,
    card: String,
    profile: String,
}

fn read(what: &str) -> Result<Vec<Value>, String> {
    let text = output_of("pactl", &["-f", "json", "list", what])?;
    let all: Result<Vec<Value>, _> = serde_json::from_str(&text);
    all.map_err(|error| {
        tf!("Die Antwort von „pactl“ ist nicht zu lesen. ({error})", "The answer of “pactl” cannot be read. ({error})")
    })
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

/// Der Name des Monitors, wenn der Ton über sein Kabel geht.
fn monitor_of(port: &Value) -> Option<&str> {
    port["properties"]["device.product.name"].as_str().filter(|name| !name.is_empty())
}

fn shown(sinks: &[Value], cards: &[Value]) -> Vec<Device> {
    let port_of = |sink: &Value| {
        let port = text(sink, "active_port").to_owned();
        cards
            .iter()
            .find(|card| card["properties"]["device.name"] == sink["properties"]["device.name"] && !port.is_empty())
            .and_then(|card| card["ports"].get(&port))
            .and_then(monitor_of)
            .map(str::to_owned)
    };
    let device = |sink: &Value| {
        let name = match port_of(sink) {
            Some(monitor) => format!("{monitor} ({})", text(sink, "description")),
            None => text(sink, "description").to_owned(),
        };
        Device { id: text(sink, "name").into(), name }
    };
    sinks.iter().map(device).filter(|device| !device.id.is_empty()).collect()
}

/// Die Ausgänge, die erst ein anderes Profil zeigt. Nur solche, an denen gerade etwas angeschlossen ist.
fn hidden(cards: &[Value], shown: &[Device]) -> Vec<Hidden> {
    let mut all: Vec<Hidden> = Vec::new();
    for card in cards {
        let Some(suffix) = text(card, "name").strip_prefix("alsa_card.") else { continue };
        let Some(ports) = card["ports"].as_object() else { continue };
        for (_, port) in ports.iter().filter(|(_, port)| port["availability"] == "available") {
            let names = port["profiles"].as_array().into_iter().flatten().filter_map(Value::as_str);
            let rank = |name: &&str| card["profiles"][*name]["priority"].as_u64().unwrap_or(0);
            // das beste Profil, das diesen Ausgang hat; mit Mikrofon hat es eine höhere Zahl
            let Some(profile) = names.filter(|name| name.starts_with("output:")).max_by_key(rank) else { continue };
            let output = profile.trim_start_matches("output:").split('+').next().unwrap_or_default();
            let id = format!("alsa_output.{suffix}.{output}");
            if shown.iter().any(|device| device.id == id) || all.iter().any(|other| other.device.id == id) {
                continue;
            }
            let (port_name, card_name) = (text(port, "description"), text(&card["properties"], "device.description"));
            let name = format!("{} ({card_name})", monitor_of(port).unwrap_or(port_name));
            all.push(Hidden { device: Device { id, name }, card: text(card, "name").into(), profile: profile.into() });
        }
    }
    all
}

fn look() -> Result<(Vec<Device>, Vec<Hidden>), String> {
    let (sinks, cards) = (read("sinks")?, read("cards").unwrap_or_default());
    let shown = shown(&sinks, &cards);
    let hidden = hidden(&cards, &shown);
    Ok((shown, hidden))
}

pub fn devices() -> Result<Vec<Device>, String> {
    let (mut shown, hidden) = look()?;
    // ohne Ausgabegerät legt der Tondienst einen Platzhalter an
    shown.retain(|device| device.id != "auto_null");
    shown.extend(hidden.into_iter().map(|output| output.device));
    Ok(shown)
}

/// Kennung der Standardausgabe.
pub fn current() -> Option<String> {
    let name = output_of("pactl", &["get-default-sink"]).ok()?.trim().to_owned();
    (!name.is_empty() && !name.starts_with('@')).then_some(name)
}

/// Macht das Gerät zur Standardausgabe. Was gerade spielt, zieht mit um.
pub fn make_current(device: &Device) -> Result<(), String> {
    let failed = |error| {
        tf!(
            "„{}“ ließ sich nicht als Ausgabe einstellen. ({error})",
            "“{}” could not be set as the output. ({error})",
            device.name
        )
    };
    let (_, hidden) = look().map_err(failed)?;
    if let Some(output) = hidden.iter().find(|output| output.device.id == device.id) {
        output_of("pactl", &["set-card-profile", &output.card, &output.profile]).map_err(failed)?;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5)
            && !look().is_ok_and(|(shown, _)| shown.iter().any(|d| d.id == device.id))
        {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    output_of("pactl", &["set-default-sink", &device.id]).map(|_| ()).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine Grafikkarte mit zwei Ausgängen, gestellt auf den ersten. Am dritten hängt nichts.
    fn example() -> (Vec<Value>, Vec<Value>) {
        let sinks = r#"[{"name": "alsa_output.pci-1.hdmi-stereo", "description": "Navi HDMI", "active_port": "hdmi-0",
                         "properties": {"device.name": "alsa_card.pci-1"}},
                        {"name": "bluez_output.1", "description": "Kopfhörer", "active_port": null, "properties": {}}]"#;
        let cards = r#"[{"name": "alsa_card.pci-1",
            "properties": {"device.name": "alsa_card.pci-1", "device.description": "Navi"},
            "profiles": {"off": {"priority": 0}, "output:hdmi-stereo": {"priority": 5900},
                         "output:hdmi-stereo-extra1": {"priority": 5700},
                         "output:hdmi-stereo-extra1+input:mic": {"priority": 5765}},
            "ports": {
                "hdmi-0": {"description": "HDMI 1", "availability": "available", "profiles": ["output:hdmi-stereo"],
                           "properties": {"device.product.name": "LG ULTRAGEAR"}},
                "hdmi-1": {"description": "HDMI 2", "availability": "available", "properties": {},
                           "profiles": ["output:hdmi-stereo-extra1", "output:hdmi-stereo-extra1+input:mic"]},
                "hdmi-2": {"description": "HDMI 3", "availability": "not available", "properties": {},
                           "profiles": ["output:hdmi-stereo-extra2"]}}}]"#;
        (serde_json::from_str(sinks).unwrap(), serde_json::from_str(cards).unwrap())
    }

    #[test]
    fn outputs_are_named_after_their_monitor() {
        let (sinks, cards) = example();
        let names: Vec<_> = shown(&sinks, &cards).into_iter().map(|device| device.name).collect();
        assert_eq!(names, ["LG ULTRAGEAR (Navi HDMI)", "Kopfhörer"]);
    }

    #[test]
    fn a_card_also_offers_its_other_outputs() {
        let (sinks, cards) = example();
        let wanted = Hidden {
            device: Device { id: "alsa_output.pci-1.hdmi-stereo-extra1".into(), name: "HDMI 2 (Navi)".into() },
            card: "alsa_card.pci-1".into(),
            profile: "output:hdmi-stereo-extra1+input:mic".into(),
        };
        assert_eq!(hidden(&cards, &shown(&sinks, &cards)), [wanted]);
    }
}
