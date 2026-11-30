//! # Live Sub-Topic Situation Deck (`components/voice/topic_deck.rs`)
//!
//! ## Overview
//! Renders `#voice-topic-deck` displaying up to 3 active, asking, or recently touched sub-topics
//! with inline `AskQuestion` buttons, `/stop`, and `Peek` triggers inside `#voice-bar`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-topic-deck, #sub-topic-cards, #voice-ask-options

use crate::api::{ActiveAskDto, SessionHistoryResponse};
use crate::api::http::{api_get_json, api_mutate_json};
use crate::components::sidebar_row::format_session_label;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::voice_state::refresh_voice_peek;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use tuner_proto::dto::SessionSummaryDto;

pub use crate::components::voice::peek_sheet::VoicePeekSheet;

fn clean_snippet(raw: &str) -> String {
    let mut collapsed = String::new();
    for line in raw.lines() {
        let trimmed = line.trim_start_matches(['#', '>', '!', '*', '`', '-', ' ']);
        if !trimmed.is_empty() {
            if !collapsed.is_empty() {
                collapsed.push(' ');
            }
            collapsed.push_str(&trimmed.replace("**", ""));
        }
        if collapsed.chars().count() >= 120 {
            break;
        }
    }
    collapsed.chars().take(110).collect::<String>().trim().to_string()
}

fn build_synthetic_session(sk: &str) -> SessionSummaryDto {
    let is_tg = sk.starts_with("tg:");
    SessionSummaryDto {
        session_key: sk.to_string(),
        transport: if is_tg { "tg".into() } else { "web".into() },
        chat_id: 0,
        topic_id: sk.rsplit(':').next().and_then(|n| n.parse::<i64>().ok()),
        topic_name: None,
        provider: "antigravity".into(),
        model: String::new(),
        effort: None,
        session_id: String::new(),
        message_count: 0,
        pending_attachments: Vec::new(),
        last_active: String::new(),
        busy: true,
        asking: false,
        pinned: false,
        owner_bot_id: "default".into(),
        participants: Vec::new(),
        bot_only: false,
        needs_owner_attention: false,
        archived: false,
    }
}

#[component]
fn VoiceDeckAskPrompt(sk: String, ask: ActiveAskDto) -> Element {
    let state = use_context::<AppState>();
    if ask.questions.is_empty() {
        return rsx! {};
    }
    let q_idx = ask.current_index.min(ask.questions.len() - 1);
    let q_obj = ask.questions[q_idx].clone();
    let q_total = ask.questions.len();

    rsx! {
        div { class: "voice-deck-ask-q", "({q_idx + 1}/{q_total}) {q_obj.question}" }
        div { class: "voice-deck-ask-opts",
            for (idx, opt) in q_obj.options.into_iter().enumerate() {
                {
                    let sk_ans = sk.clone();
                    let opt_lbl = opt.clone();
                    rsx! {
                        button {
                            key: "vopt-{idx}",
                            r#type: "button",
                            class: "btn btn-sm voice-ask-opt",
                            "data-sk": "{sk}",
                            "data-idx": "{idx}",
                            "data-label": "{opt}",
                            onclick: move |_| {
                                let csrf = state.csrf_token.peek().clone();
                                let ask_sk = sk_ans.clone();
                                let ans_txt = opt_lbl.clone();
                                wasm_bindgen_futures::spawn_local(async move {
                                    let body = serde_json::json!({
                                        "session_key": ask_sk,
                                        "action": "answer",
                                        "selected_indices": [idx],
                                        "answer": ans_txt,
                                    });
                                    let _ = api_mutate_json("/dashboard/api/sessions/ask", "POST", &csrf, &body).await;
                                });
                            },
                            "{idx + 1}. {opt}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn VoiceDeckCardItem(sess: SessionSummaryDto, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let sk = sess.session_key.clone();
    let ask_opt = state.voice.open_asks.read().get(&sk).cloned();
    let is_asking = sess.asking || ask_opt.is_some();
    let is_busy = sess.busy && !is_asking;
    let card_cls = if is_asking { "voice-deck-card is-asking" } else { "voice-deck-card" };
    let (badge_cls, badge_txt) = if is_asking {
        ("pill pill-warn", format!("❓ {}", t(lang, "voiceAskingBadge")))
    } else if is_busy {
        ("pill pill-ok", format!("⚡ {}", t(lang, "voiceRunningBadge")))
    } else {
        ("pill", format!("✅ {}", t(lang, "voiceDoneBadge")))
    };
    let chan_icon = if sess.transport == "tg" { "✈️" } else { "🌐" };
    let title_txt = format_session_label(&sess, lang);
    let raw_snip = state
        .voice
        .live_deltas
        .read()
        .get(&sk)
        .cloned()
        .or_else(|| state.voice.recent_results.read().get(&sk).map(|r| r.text.clone()))
        .unwrap_or_default();
    let snip = clean_snippet(&raw_snip);
    let sk_stop = sk.clone();
    let sk_peek = sk.clone();

    rsx! {
        div { class: "{card_cls}",
            div { class: "voice-deck-top",
                div { class: "voice-deck-title",
                    span { "{chan_icon}" }
                    span { class: "voice-deck-title-txt", "{title_txt}" }
                    span { class: "{badge_cls}", "{badge_txt}" }
                }
                div { class: "card-row",
                    if is_busy {
                        button {
                            r#type: "button",
                            class: "btn btn-sm voice-card-stop",
                            "data-sk": "{sk}",
                            onclick: move |_| {
                                let csrf = state.csrf_token.peek().clone();
                                let target_sk = sk_stop.clone();
                                wasm_bindgen_futures::spawn_local(async move {
                                    let body = serde_json::json!({ "session_key": target_sk });
                                    let _ = api_mutate_json("/dashboard/api/sessions/stop", "POST", &csrf, &body).await;
                                });
                            },
                            "{t(lang, \"voiceStopBtn\")}"
                        }
                    }
                    button {
                        r#type: "button",
                        class: "btn btn-sm voice-card-peek",
                        "data-sk": "{sk}",
                        onclick: move |_| refresh_voice_peek(state, sk_peek.clone()),
                        "{t(lang, \"voicePeekBtn\")}"
                    }
                }
            }
            if is_asking {
                if let Some(ask) = ask_opt {
                    VoiceDeckAskPrompt { sk: sk.clone(), ask }
                }
            } else if !snip.is_empty() {
                div { class: "voice-deck-snippet", "{snip}" }
            }
        }
    }
}

/// Renders `#voice-topic-deck` inside `#voice-bar`.
#[component]
pub fn VoiceTopicDeck(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let is_open = *state.voice_open.read();
    let all = state.sessions.read().clone();
    let touched = state.voice.touched_keys.read().clone();
    let open_asks = state.voice.open_asks.read().clone();
    let recent = state.voice.recent_results.read().clone();

    use_effect(move || {
        if !*state.voice_open.read() {
            return;
        }
        for s in state.sessions.read().clone() {
            if s.asking && !state.voice.open_asks.peek().contains_key(&s.session_key) {
                let sk = s.session_key;
                wasm_bindgen_futures::spawn_local(async move {
                    let url = format!(
                        "/dashboard/api/sessions/history?session_key={}",
                        encode_uri_component(&sk)
                    );
                    if let Ok(d) = api_get_json::<SessionHistoryResponse>(&url).await
                        && let Some(ask) = d.active_ask.filter(|a| !a.questions.is_empty())
                    {
                        state.voice.open_asks.write().insert(sk, ask);
                    }
                });
            }
        }
    });

    if !is_open {
        return rsx! { div { id: "voice-topic-deck", class: "voice-topic-deck hidden" } };
    }

    let mut candidates: Vec<SessionSummaryDto> = all
        .into_iter()
        .filter(|s| {
            s.asking
                || s.busy
                || open_asks.contains_key(&s.session_key)
                || touched.contains(&s.session_key)
                || recent.contains_key(&s.session_key)
        })
        .collect();
    for sk in &touched {
        if !candidates.iter().any(|c| &c.session_key == sk) {
            candidates.push(build_synthetic_session(sk));
        }
    }
    candidates.sort_by_key(|x| {
        let score: u8 = if x.asking || open_asks.contains_key(&x.session_key) {
            3
        } else if x.busy {
            2
        } else {
            1
        };
        std::cmp::Reverse(score)
    });
    candidates.truncate(3);

    if candidates.is_empty() {
        return rsx! { div { id: "voice-topic-deck", class: "voice-topic-deck hidden" } };
    }

    rsx! {
        div { id: "voice-topic-deck", class: "voice-topic-deck",
            div { class: "voice-deck-label", "{t(lang, \"voiceDeckHeader\")}" }
            for item in candidates {
                VoiceDeckCardItem { key: "vdeck-{item.session_key}", sess: item, lang }
            }
        }
    }
}
