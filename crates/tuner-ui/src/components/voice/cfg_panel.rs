//! # Voice Audio, Language, Shield & Spoken Model Config Panel (`components/voice/cfg_panel.rs`)
//!
//! ## Overview
//! Renders `#voice-cfg-panel` with 1-tap speaker volume presets (`60`/`100`/`135`/`170`),
//! spoken language selector (`ko`/`en`/`auto`), ambient background voice shield (`near`/`strict`
//! /`ptt`), and spoken delegation model selector backed by `/dashboard/api/models`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-cfg-panel, #ambient-voice-shield, #voice-volume, #spoken-model

use crate::components::voice::bridge::{
    bridge_is_playing, bridge_set_capture_state, bridge_set_gain,
};
use crate::components::voice::ws_client::switch_voice_spoken_lang;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::chat_actions::update_composer_config;
use crate::utils::dom::local_storage_set;
use dioxus::prelude::*;

const VOL_OPTS: &[(u32, &str)] = &[
    (60, "voiceVolLow"),
    (100, "voiceVolMid"),
    (135, "voiceVolHigh"),
    (170, "voiceVolMax"),
];

const LANG_OPTS: &[(&str, &str)] = &[
    ("ko", "voiceLangKo"),
    ("en", "voiceLangEn"),
    ("auto", "voiceLangAuto"),
];

const MIC_MODES: &[(&str, &str)] = &[
    ("near", "voiceModeNear"),
    ("strict", "voiceModeStrict"),
    ("ptt", "voiceModePtt"),
];

/// Formats the compact `#voice-cfg-summary` pill text (`🔊 100% · KO`).
pub fn format_voice_cfg_summary(vol_pct: u32, eff_lang: &str, mic_mode: &str) -> String {
    let icon = if mic_mode == "strict" {
        "🛡️"
    } else if mic_mode == "ptt" {
        "🎙️"
    } else if vol_pct <= 60 {
        "🔈"
    } else if vol_pct >= 170 {
        "📢"
    } else {
        "🔊"
    };
    let lang_tag = if eff_lang == "auto" {
        "AUTO".to_string()
    } else {
        eff_lang.to_ascii_uppercase()
    };
    format!("{icon} {vol_pct}% · {lang_tag}")
}

#[component]
fn VoiceVolAndLangGroups(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let cur_vol = *state.voice.vol_pct.read();
    let eff_vlang = state.voice.effective_lang(lang);

    rsx! {
        div { class: "voice-cfg-group",
            div { class: "voice-cfg-label", "{t(lang, \"voiceVolSectionLabel\")}" }
            div { id: "voice-vol-presets", class: "voice-seg-row",
                for &(vol, lbl_key) in VOL_OPTS {
                    button {
                        key: "vvol-{vol}",
                        r#type: "button",
                        class: if cur_vol == vol { "voice-seg-btn active" } else { "voice-seg-btn" },
                        "data-vol": "{vol}",
                        onclick: move |_| {
                            state.voice.vol_pct.set(vol);
                            local_storage_set("tuner_voice_vol", &vol.to_string());
                            bridge_set_gain((vol as f64) / 100.0);
                        },
                        "{t(lang, lbl_key)}"
                    }
                }
            }
        }
        div { class: "voice-cfg-group",
            div { class: "voice-cfg-label", "{t(lang, \"voiceLangSectionLabel\")}" }
            div { id: "voice-lang-modes", class: "voice-seg-row",
                for &(vcode, lbl_key) in LANG_OPTS {
                    button {
                        key: "vlang-{vcode}",
                        r#type: "button",
                        class: if eff_vlang == vcode { "voice-seg-btn active" } else { "voice-seg-btn" },
                        "data-vlang": "{vcode}",
                        onclick: move |_| switch_voice_spoken_lang(state, vcode),
                        "{t(lang, lbl_key)}"
                    }
                }
            }
        }
    }
}

#[component]
fn VoiceShieldAndModelGroups(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let cur_mic_mode = state.voice.mic_mode.read().clone();
    let desc_key = match cur_mic_mode.as_str() {
        "strict" => "voiceModeStrictDesc",
        "ptt" => "voiceModePttDesc",
        _ => "voiceModeNearDesc",
    };
    let eff_prov = state.effective_provider();
    let models = state
        .models_by_provider
        .read()
        .get(&eff_prov)
        .cloned()
        .unwrap_or_default();
    let cur_model = state
        .active_session()
        .map(|s| s.model)
        .unwrap_or_else(|| state.draft.read().model.clone());

    rsx! {
        div { class: "voice-cfg-group",
            div { class: "voice-cfg-label", "{t(lang, \"voiceNoiseSectionLabel\")}" }
            div { id: "voice-mic-modes", class: "voice-seg-row",
                for &(mmode, lbl_key) in MIC_MODES {
                    button {
                        key: "vmic-{mmode}",
                        r#type: "button",
                        class: if cur_mic_mode == mmode { "voice-seg-btn active" } else { "voice-seg-btn" },
                        "data-mic-mode": "{mmode}",
                        onclick: move |_| {
                            state.voice.mic_mode.set(mmode.to_string());
                            state.voice.ptt_talking.set(false);
                            local_storage_set("tuner_voice_mic_mode", mmode);
                            bridge_set_capture_state(*state.voice.muted.peek(), mmode, false);
                            if state.voice.turns.peek().is_empty() {
                                state.voice.subtitle_override.set(None);
                            }
                            if !bridge_is_playing() {
                                let (k, m) = state.voice.idle_state_pair();
                                state.voice.set_status(k, m);
                            }
                        },
                        "{t(lang, lbl_key)}"
                    }
                }
            }
            div { id: "voice-mic-mode-desc", class: "voice-cfg-desc muted", "{t(lang, desc_key)}" }
        }
        if !models.is_empty() {
            div { class: "voice-cfg-group",
                div { class: "voice-cfg-label", "{t(lang, \"modelTitle\")} ({eff_prov})" }
                select {
                    id: "voice-spoken-model-select",
                    class: "ctrl-select",
                    value: "{cur_model}",
                    onchange: move |ev| {
                        let next_m = ev.value();
                        wasm_bindgen_futures::spawn_local(async move {
                            update_composer_config(state, None, Some(next_m), None).await;
                        });
                    },
                    for m in &models {
                        option {
                            key: "vmdl-{m.model}",
                            value: "{m.model}",
                            selected: m.model == cur_model,
                            "{m.model}"
                        }
                    }
                }
            }
        }
    }
}

/// Renders `#voice-cfg-panel` inside `#voice-bar`.
#[component]
pub fn VoiceConfigPanel(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let visible = *state.voice_open.read() && *state.voice.cfg_open.read();
    let cls = if visible { "voice-cfg-panel" } else { "voice-cfg-panel hidden" };

    rsx! {
        div {
            id: "voice-cfg-panel",
            class: "{cls}",
            role: "region",
            "aria-label": "Voice Audio Settings",
            VoiceVolAndLangGroups { lang }
            VoiceShieldAndModelGroups { lang }
        }
    }
}
