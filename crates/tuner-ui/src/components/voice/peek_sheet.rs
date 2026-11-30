//! # Slide-Over Sub-Topic Peek Sheet (`components/voice/peek_sheet.rs`)
//!
//! ## Overview
//! Renders `#voice-peek-sheet` (`#voice-peek-title`, `#voice-peek-state`, `#btn-voice-peek-jump`,
//! `#btn-voice-peek-close`, `#voice-peek-body`) inside `#voice-bar` for inspecting sub-topics
//! without leaving an active Voice Desk call.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-peek-sheet, #sub-topic-peek, #voice-modal

use crate::components::sidebar_row::format_session_label;
use crate::components::voice::ws_client::{focus_voice_topic_in_dashboard, stop_voice_call};
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::utils::markdown::render_markdown_with_lang;
use dioxus::prelude::*;
use tuner_proto::dto::ChatMessageDto;

#[component]
fn VoicePeekBodyContent(
    loading: bool,
    msgs: Vec<ChatMessageDto>,
    live_md: String,
    lang: Lang,
) -> Element {
    if loading {
        return rsx! { div { class: "muted", "…" } };
    }
    if msgs.is_empty() && live_md.is_empty() {
        return rsx! { div { class: "muted", "{t(lang, \"voicePeekEmpty\")}" } };
    }
    rsx! {
        for (idx, m) in msgs.into_iter().enumerate() {
            div {
                key: "vpeek-{idx}",
                class: if m.sender == "user" { "msg-bubble msg-user" } else { "msg-bubble msg-bot" },
                div {
                    class: "msg-body",
                    dangerous_inner_html: "{render_markdown_with_lang(&m.text, lang)}",
                }
            }
        }
        if !live_md.is_empty() {
            div { class: "live-stream",
                div {
                    class: "msg-body",
                    dangerous_inner_html: "{render_markdown_with_lang(&live_md, lang)}",
                }
            }
        }
    }
}

/// Renders `#voice-peek-sheet` slide-over transcript modal inside `#voice-bar`.
#[component]
pub fn VoicePeekSheet(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let peek_sk = state.voice.peek_session_key.read().clone();
    let cls = if peek_sk.is_empty() {
        "voice-peek-sheet hidden"
    } else {
        "voice-peek-sheet"
    };
    let sess = state
        .sessions
        .read()
        .iter()
        .find(|s| s.session_key == peek_sk)
        .cloned();
    let title_txt = sess
        .as_ref()
        .map(|s| format_session_label(s, lang))
        .unwrap_or_else(|| peek_sk.clone());
    let state_txt = match &sess {
        Some(s) if s.asking => t(lang, "voiceAskingBadge"),
        Some(s) if s.busy => t(lang, "voiceRunningBadge"),
        _ => "Idle",
    };
    let loading = *state.voice.peek_loading.read();
    let msgs = state.voice.peek_messages.read().clone();
    let live_md = state.voice.peek_live_stream.read().clone();
    let jump_sk = peek_sk;

    rsx! {
        div {
            id: "voice-peek-sheet",
            class: "{cls}",
            role: "dialog",
            "aria-modal": "false",
            div { class: "voice-peek-header",
                div { class: "voice-peek-title-row",
                    strong { id: "voice-peek-title", "{title_txt}" }
                    span { id: "voice-peek-state", class: "pill", "{state_txt}" }
                }
                div { class: "card-row",
                    button {
                        id: "btn-voice-peek-jump",
                        class: "btn btn-sm",
                        r#type: "button",
                        onclick: move |_| {
                            let target_sk = jump_sk.clone();
                            stop_voice_call(state);
                            if !target_sk.is_empty() {
                                focus_voice_topic_in_dashboard(state, target_sk);
                            }
                        },
                        "{t(lang, \"voicePeekJumpBtn\")}"
                    }
                    button {
                        id: "btn-voice-peek-close",
                        class: "ghost-icon-btn",
                        r#type: "button",
                        "aria-label": "Close",
                        onclick: move |_| state.voice.peek_session_key.set(String::new()),
                        "✕"
                    }
                }
            }
            div { id: "voice-peek-body", class: "voice-peek-body",
                VoicePeekBodyContent { loading, msgs, live_md, lang }
            }
        }
    }
}
