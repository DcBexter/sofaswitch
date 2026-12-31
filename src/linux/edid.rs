//! Wie ein Monitor heißt, steht in seinem EDID, 128 Bytes, die er selbst meldet.
use crate::layout::built_in;

/// Der Name wie auf der Verpackung, etwa „LG ULTRAGEAR“. Eingebaute Bildschirme haben oft keinen.
pub fn name(edid: &[u8]) -> Option<String> {
    let (blocks, _) = edid.get(54..126)?.as_chunks::<18>();
    // ein Textblock beginnt mit drei Nullen, 0xFC heißt Name
    let text = blocks.iter().find(|block| block.starts_with(&[0, 0, 0, 0xFC, 0]))?;
    let text = String::from_utf8_lossy(&text[5..]);
    let name = text.split('\n').next().unwrap_or_default().trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Hersteller, Modell und Seriennummer, damit derselbe Monitor dieselbe Kennung behält.
pub fn id(edid: &[u8]) -> Option<String> {
    let part = edid.get(8..16)?;
    Some(part.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Das EDID eines Anschlusses, wie ihn der Kernel nennt.
pub fn read(connector: &str) -> Option<Vec<u8>> {
    let ending = format!("-{connector}");
    let cards = std::fs::read_dir("/sys/class/drm").ok()?.flatten();
    // „card1-HDMI-A-1“, aber nicht „card1-eDP-HDMI-A-1“
    let mut found = cards.filter(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        name.strip_suffix(&ending).is_some_and(|card| card.starts_with("card") && !card.contains('-'))
    });
    found.find_map(|entry| std::fs::read(entry.path().join("edid")).ok().filter(|edid| !edid.is_empty()))
}

/// Was ohne Namen im EDID übrig bleibt.
pub fn name_or(edid: Option<&[u8]>, connector: &str) -> String {
    let is_built_in = ["eDP", "LVDS", "DSI"].iter().any(|kind| connector.starts_with(kind));
    edid.and_then(name).unwrap_or_else(|| if is_built_in { built_in() } else { connector.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Vec<u8> {
        let mut edid = vec![0; 128];
        edid[8..16].copy_from_slice(&[0x1E, 0x6D, 1, 2, 3, 4, 5, 6]);
        edid[72..90].copy_from_slice(b"\0\0\0\xFC\0LG TV\n       ");
        edid
    }

    #[test]
    fn the_name_of_a_monitor() {
        assert_eq!(name(&example()).as_deref(), Some("LG TV"));
        assert_eq!(id(&example()).as_deref(), Some("1e6d010203040506"));
        assert_eq!(name(&[0; 128]), None);
        assert_eq!(name(&[]), None);
    }

    #[test]
    fn without_a_name() {
        assert_eq!(name_or(None, "eDP-1"), "Eingebauter Bildschirm");
        assert_eq!(name_or(None, "HDMI-A-1"), "HDMI-A-1");
        assert_eq!(name_or(Some(&example()), "eDP-1"), "LG TV");
    }
}
