//! # Bilingual Internationalization Registry (`i18n/mod.rs`)
//!
//! ## Overview
//! Provides reactive `Lang` (`Ko` / `En`) lookup, variable interpolation (`{key}`), slash command
//! localization, and browser/server language detection matching legacy `i18n.js` and `slash.js`.
//!
//! ## Submodules
//! - [`en`] (`en.rs`): Core English UI strings for chat, sidebar, login, and Virtual Office.
//! - [`en_panels`] (`en_panels.rs`): English UI strings for Inspector and Onboarding panels.
//! - [`en_voice`] (`en_voice.rs`): English UI strings for the Voice Desk Stage.
//! - [`ko`] (`ko.rs`): Core Korean UI strings for chat, sidebar, login, and Virtual Office.
//! - [`ko_panels`] (`ko_panels.rs`): Korean UI strings for Inspector and Onboarding panels.
//! - [`ko_voice`] (`ko_voice.rs`): Korean UI strings for the Voice Desk Stage.
//!
//! ## Search Tags
//! #i18n, #bilingual, #ko-en, #localization

pub mod en;
pub mod en_panels;
pub mod en_voice;
pub mod ko;
pub mod ko_panels;
pub mod ko_voice;

use crate::utils::dom::{browser_language, local_storage_get, local_storage_set, set_document_lang};
use tuner_proto::dto::SlashCommandDto;

/// Storage key used in `window.localStorage` for persisting user language preference.
pub const LANG_STORAGE_KEY: &str = "tuner_lang";

/// Supported Dashboard UI languages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    /// Korean (`ko`).
    #[default]
    Ko,
    /// English (`en`).
    En,
}

impl Lang {
    /// Returns the short HTML `lang` attribute code (`"ko"` or `"en"`).
    pub fn code(self) -> &'static str {
        match self {
            Self::Ko => "ko",
            Self::En => "en",
        }
    }

    /// Returns the uppercase header badge label (`"KO"` or `"EN"`).
    pub fn badge(self) -> &'static str {
        match self {
            Self::Ko => "KO",
            Self::En => "EN",
        }
    }

    /// Returns the opposite language variant.
    pub fn toggled(self) -> Self {
        match self {
            Self::Ko => Self::En,
            Self::En => Self::Ko,
        }
    }
}

/// Parses an arbitrary language tag (`"ko"`, `"ko-KR"`, `"en-US"`) into [`Lang`].
pub fn normalize_lang(raw: &str) -> Option<Lang> {
    let low = raw.trim().to_ascii_lowercase();
    if low.starts_with("ko") {
        Some(Lang::Ko)
    } else if low.starts_with("en") {
        Some(Lang::En)
    } else {
        None
    }
}

/// Resolves initial UI language from `localStorage`, `navigator.language`, or server default.
pub fn detect_initial_lang(server_default: Option<&str>) -> Lang {
    if let Some(saved) = local_storage_get(LANG_STORAGE_KEY).and_then(|s| normalize_lang(&s)) {
        set_document_lang(saved.code());
        return saved;
    }
    let resolved = browser_language()
        .and_then(|b| normalize_lang(&b))
        .or_else(|| server_default.and_then(normalize_lang))
        .unwrap_or(Lang::Ko);
    set_document_lang(resolved.code());
    resolved
}

/// Persists `lang` to `localStorage` and updates `<html lang="...">`.
pub fn persist_lang(lang: Lang) {
    set_document_lang(lang.code());
    local_storage_set(LANG_STORAGE_KEY, lang.code());
}

pub(crate) fn scan_table(entries: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    entries.iter().find(|&&(k, _)| k == key).map(|&(_, v)| v)
}

fn lookup_ko(key: &str) -> Option<&'static str> {
    ko::lookup(key)
        .or_else(|| ko_panels::lookup(key))
        .or_else(|| ko_voice::lookup(key))
}

fn lookup_en(key: &str) -> Option<&'static str> {
    en::lookup(key)
        .or_else(|| en_panels::lookup(key))
        .or_else(|| en_voice::lookup(key))
}

/// Looks up a static localized string by key with fallback across `ko` and `en`.
pub fn t(lang: Lang, key: &str) -> &'static str {
    match lang {
        Lang::Ko => lookup_ko(key).or_else(|| lookup_en(key)).unwrap_or(""),
        Lang::En => lookup_en(key).or_else(|| lookup_ko(key)).unwrap_or(""),
    }
}

/// Looks up a localized string and substitutes `{var}` placeholders.
pub fn t_vars(lang: Lang, key: &str, vars: &[(&str, &str)]) -> String {
    let base = t(lang, key);
    let mut out = if base.is_empty() {
        key.to_string()
    } else {
        base.to_string()
    };
    for &(k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// Returns the localized description for a [`SlashCommandDto`].
pub fn describe_slash_command(lang: Lang, cmd: &SlashCommandDto) -> String {
    if lang == Lang::Ko
        && let Some(ko_desc) = ko::slash_desc(&cmd.command)
    {
        return ko_desc.to_string();
    }
    if !cmd.description.is_empty() {
        return cmd.description.clone();
    }
    ko::slash_desc(&cmd.command).unwrap_or("").to_string()
}
