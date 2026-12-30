//! Die Texte auf Deutsch und Englisch. Beide stehen immer nebeneinander: `t("Ton", "Sound")`, mit Werten darin
//! `tf!("{name} fehlt", "{name} is missing")`.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Die Tests laufen nebeneinander und rechnen alle mit Deutsch.
static GERMAN: AtomicBool = AtomicBool::new(true);

/// `"de"`, `"en"` oder leer für die Sprache des Systems.
pub fn set_language(wanted: &str) {
    GERMAN.store(means_german(wanted, sys_locale::get_locale().as_deref()), Relaxed);
}

fn means_german(wanted: &str, system: Option<&str>) -> bool {
    match wanted {
        "de" => true,
        "en" => false,
        _ => system.is_some_and(|name| name.starts_with("de")),
    }
}

pub fn is_german() -> bool {
    GERMAN.load(Relaxed)
}

pub fn t(german: &'static str, english: &'static str) -> &'static str {
    if is_german() { german } else { english }
}

/// Wie `format!`, mit dem Text in beiden Sprachen.
macro_rules! tf {
    ($german:literal, $english:literal $(, $value:expr)* $(,)?) => {
        if $crate::text::is_german() { format!($german $(, $value)*) } else { format!($english $(, $value)*) }
    };
}
pub(crate) use tf;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_comes_before_the_system() {
        assert!(means_german("de", Some("en-US")) && !means_german("en", Some("de-DE")));
        assert!(means_german("", Some("de-AT")) && means_german("", Some("de_DE")));
        assert!(!means_german("", Some("fr-FR")) && !means_german("", None));
    }
}
