//! Backend language for user-facing messages. The frontend resolves "auto" (system
//! language) and reports the effective language via `set_language`.
//!
//! English is the primary language; Russian is the second. Other languages are
//! a future option, not a current commitment.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En = 0,
    Ru = 1,
}

static LANGUAGE: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn set(lang: &str) {
    LANGUAGE.store(lang_for(lang) as u8, Ordering::Relaxed);
}

/// Maps a stored setting to a language. Anything that is not Russian resolves
/// to English, including the removed German value a stored state may still
/// carry.
fn lang_for(lang: &str) -> Lang {
    if lang.to_lowercase().starts_with("ru") { Lang::Ru } else { Lang::En }
}

pub fn current() -> Lang {
    match LANGUAGE.load(Ordering::Relaxed) {
        1 => Lang::Ru,
        _ => Lang::En,
    }
}

#[allow(dead_code)]
pub fn code() -> &'static str {
    match current() {
        Lang::En => "en",
        Lang::Ru => "ru",
    }
}

/// `tr!("English {x}", "Русский {x}")` – formats the message in the active
/// language.
#[macro_export]
macro_rules! tr {
    ($en:literal, $ru:literal $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Ru => format!($ru),
            $crate::i18n::Lang::En => format!($en),
        }
    };
    ($en:literal, $ru:literal, $($args:tt)+) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Ru => format!($ru, $($args)+),
            $crate::i18n::Lang::En => format!($en, $($args)+),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_or_unknown_language_falls_back_to_english() {
        assert_eq!(lang_for("de"), Lang::En);
        assert_eq!(lang_for("de-DE"), Lang::En);
        assert_eq!(lang_for("en"), Lang::En);
        assert_eq!(lang_for(""), Lang::En);
        assert_eq!(lang_for("auto"), Lang::En);
        assert_eq!(lang_for("ru"), Lang::Ru);
        assert_eq!(lang_for("ru-RU"), Lang::Ru);
    }
}
