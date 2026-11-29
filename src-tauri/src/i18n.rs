//! Backend language for user-facing messages. The frontend resolves "auto" (system
//! language) and reports the effective language via `set_language`.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    De = 0,
    En = 1,
    Ru = 2,
}

static LANGUAGE: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn set(lang: &str) {
    let lang = lang.to_lowercase();
    let value = if lang.starts_with("de") {
        Lang::De
    } else if lang.starts_with("ru") {
        Lang::Ru
    } else {
        Lang::En
    };
    LANGUAGE.store(value as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match LANGUAGE.load(Ordering::Relaxed) {
        0 => Lang::De,
        2 => Lang::Ru,
        _ => Lang::En,
    }
}

#[allow(dead_code)]
pub fn code() -> &'static str {
    match current() {
        Lang::De => "de",
        Lang::En => "en",
        Lang::Ru => "ru",
    }
}

/// `tr!("Deutsch {x}", "English {x}", "Русский {x}")` – formats the message in
/// the active language. Calls without a Russian literal fall back to English.
#[macro_export]
macro_rules! tr {
    ($de:literal, $en:literal, $ru:literal $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::De => format!($de),
            $crate::i18n::Lang::Ru => format!($ru),
            $crate::i18n::Lang::En => format!($en),
        }
    };
    ($de:literal, $en:literal $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::De => format!($de),
            _ => format!($en),
        }
    };
    ($de:literal, $en:literal, $ru:literal, $($args:tt)+) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::De => format!($de, $($args)+),
            $crate::i18n::Lang::Ru => format!($ru, $($args)+),
            $crate::i18n::Lang::En => format!($en, $($args)+),
        }
    };
    ($de:literal, $en:literal, $($args:tt)+) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::De => format!($de, $($args)+),
            _ => format!($en, $($args)+),
        }
    };
}
