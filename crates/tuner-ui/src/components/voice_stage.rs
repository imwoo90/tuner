//! # Real-Time Gemini Live Voice Desk Stage (`components/voice_stage.rs`)
//!
//! ## Overview
//! Renders `section#voice-bar.voice-stage` with `#voice-status-badge`, `#btn-voice-audio-cfg`,
//! `<VoiceConfigPanel />`, `#voice-stage-body` (`.has-turns` toggling `#voice-transcript`),
//! `#voice-orb-wrap` (`#voice-wave` manual 0ms tap barge-in), live caption bubbles
//! (`.voice-cap-user`, `.voice-cap-bot .voice-cap-bubble`, `.voice-cap-tool`), `<VoiceTopicDeck />`,
//! `<VoiceDockControls />`, and `<VoicePeekSheet />`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-stage, #voice-bar, #gemini-live-ui, #voice-transcript

use crate::components::voice::bridge::{bridge_flush_playback, bridge_is_playing};
use crate::components::voice::cfg_panel::{VoiceConfigPanel, format_voice_cfg_summary};
use crate::components::voice::dock::VoiceDockControls;
use crate::components::voice::topic_deck::{VoicePeekSheet, VoiceTopicDeck};
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::voice_state::VoiceTurnItem;
use dioxus::prelude::*;

#[component]
fn VoiceStageHeader(lang: Lang, badge_cls: &'static str, st_key: &'static str) -> Element {
    let mut state = use_context::<AppState>();
    let cfg_open = *state.voice.cfg_open.read();
    let vol_pct = *state.voice.vol_pct.read();
    let eff_vlang = state.voice.effective_lang(lang);
    let mic_mode = state.voice.mic_mode.read().clone();
    let cfg_summary = format_voice_cfg_summary(vol_pct, eff_vlang, &mic_mode);
    let cfg_btn_cls = if cfg_open {
        "btn btn-sm voice-cfg-btn active"
    } else {
        "btn btn-sm voice-cfg-btn"
    };

    rsx! {
        header { class: "voice-stage-header",
            div { class: "voice-stage-title-wrap",
                span { class: "voice-stage-logo", "🎙️" }
                strong { class: "voice-stage-title", "{t(lang, \"voiceStageTitle\")}" }
                span { id: "voice-status-badge", class: "{badge_cls}", "{t(lang, st_key)}" }
            }
            button {
                id: "btn-voice-audio-cfg",
                class: "{cfg_btn_cls}",
                r#type: "button",
                title: "{t(lang, \"voiceCfgBtnTitle\")}",
                onclick: move |_| {
                    if *state.voice_open.peek() {
                        let cur = *state.voice.cfg_open.peek();
                        state.voice.cfg_open.set(!cur);
                    }
                },
                span { id: "voice-cfg-summary", "{cfg_summary}" }
            }
        }
    }
}

#[component]
fn VoiceTranscriptPane(turns: Vec<VoiceTurnItem>, lang: Lang) -> Element {
    rsx! {
        div { id: "voice-transcript", class: "voice-transcript", "aria-live": "polite",
            for (idx, item) in turns.into_iter().enumerate() {
                if item.role == "tool" {
                    {
                        let trimmed = item.text.trim_start();
                        let tool_txt = if trimmed.starts_with("⚠️") || trimmed.starts_with('⚡') {
                            trimmed.to_string()
                        } else {
                            format!("⚡ {}", item.text)
                        };
                        rsx! {
                            div { key: "vturn-{idx}", class: "voice-cap-tool", "{tool_txt}" }
                        }
                    }
                } else {
                    {
                        let is_user = item.role == "user";
                        let row_cls = if is_user {
                            "voice-cap-row voice-cap-user"
                        } else {
                            "voice-cap-row voice-cap-bot"
                        };
                        let speaker = if is_user {
                            format!("🗣️ {}", t(lang, "voiceYouLabel"))
                        } else {
                            format!("🤖 {}", t(lang, "voiceBotLabel"))
                        };
                        rsx! {
                            div { key: "vturn-{idx}", class: "{row_cls}",
                                span { class: "voice-cap-speaker", "{speaker}" }
                                div { class: "voice-cap-bubble", "{item.text.trim()}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders `section#voice-bar` inside `#chat-pane`.
#[component]
pub fn VoiceStage() -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let cls = if *state.voice_open.read() { "voice-stage" } else { "voice-stage hidden" };

    let st_key = *state.voice.status_key.read();
    let st_mode = *state.voice.status_mode.read();
    let muted = *state.voice.muted.read();
    let mic_mode = state.voice.mic_mode.read().clone();

    let is_muted_look = st_mode == "muted" || (mic_mode != "ptt" && muted);
    let badge_cls = if st_mode == "thinking" {
        "pill voice-status-pill pill-warn"
    } else if is_muted_look {
        "pill voice-status-pill"
    } else {
        "pill voice-status-pill pill-ok"
    };
    let orb_mode = if is_muted_look { "muted" } else { st_mode };

    let turns = state.voice.turns.read().clone();
    let body_cls = if turns.is_empty() {
        "voice-stage-body"
    } else {
        "voice-stage-body has-turns"
    };
    let subtitle_txt = state.voice.subtitle_override.read().clone().unwrap_or_else(|| {
        let hint_key = if mic_mode == "ptt" { "voicePttReadyHint" } else { "voiceReadyHint" };
        t(lang, hint_key).to_string()
    });

    rsx! {
        section { id: "voice-bar", class: "{cls}", role: "region", "aria-label": "Voice Desk Stage",
            VoiceStageHeader { lang, badge_cls, st_key }
            VoiceConfigPanel { lang }
            div { id: "voice-stage-body", class: "{body_cls}",
                div { id: "voice-orb-wrap", class: "voice-orb-wrap",
                    div {
                        id: "voice-wave",
                        class: "voice-orb",
                        "data-mode": "{orb_mode}",
                        onclick: move |_| {
                            if *state.voice_open.peek() && bridge_is_playing() {
                                bridge_flush_playback();
                                state.voice.close_open_turns();
                                let (k, m) = state.voice.idle_state_pair();
                                state.voice.set_status(k, m);
                            }
                        },
                        div { class: "voice-orb-bars", span {} span {} span {} span {} }
                    }
                    div { id: "voice-subtitle", class: "voice-stage-hint muted", "{subtitle_txt}" }
                }
                VoiceTranscriptPane { turns, lang }
            }
            VoiceTopicDeck { lang }
            VoiceDockControls { lang }
            VoicePeekSheet { lang }
        }
    }
}
