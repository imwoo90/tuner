//! # Chat Message & Live Stream Bubbles (`components/chat/messages.rs`)
//!
//! ## Overview
//! Renders `.msg-bubble` (`.msg-user` / `.msg-bot` / `.msg-err`) via the pure-Rust Markdown
//! sanitizer (`render_markdown_with_lang`), attachment `.file-chip` pills, and `#live-stream-bubble`
//! supporting both single-agent and multi-bot Virtual Office streaming deltas.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #chat-messages, #msg-bubble, #live-stream, #file-chip, #multi-bot-stream

use crate::i18n::t;
use crate::state::AppState;
use crate::utils::markdown::{escape_html, render_markdown_with_lang};
use crate::utils::url::format_message_time;
use dioxus::prelude::*;
use tuner_proto::dto::ChatMessageDto;

/// Renders a single persisted or optimistic chat message bubble.
#[component]
pub fn MessageBubble(message: ChatMessageDto) -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let is_user = message.sender == "user";
    let mut cls = if is_user {
        String::from("msg-bubble msg-user")
    } else {
        String::from("msg-bubble msg-bot")
    };
    if !is_user && !message.is_success {
        cls.push_str(" msg-err");
    }

    let ts = format_message_time(&message.timestamp);
    let body_html = render_markdown_with_lang(&message.text, lang);
    let files = message.files.clone();

    if is_user {
        return rsx! {
            div { class: "{cls}", title: "{ts}",
                div { class: "msg-body", dangerous_inner_html: "{body_html}" }
                if !files.is_empty() {
                    div { style: "margin-top:8px;",
                        for f in files {
                            {
                                let base = f.rsplit('/').next().unwrap_or(&f).to_string();
                                rsx! {
                                    button {
                                        key: "{f}",
                                        r#type: "button",
                                        class: "file-chip",
                                        "data-file-path": "{f}",
                                        "📄 {base}"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        };
    }

    let bot_avatar = message
        .bot_avatar
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "🤖".to_string());

    rsx! {
        div { class: "{cls}",
            div { class: "msg-meta",
                if let Some(bname) = message.bot_name.as_deref().filter(|s| !s.is_empty()) {
                    span {
                        "{bot_avatar} {bname}"
                        if let Some(bid) = message.bot_id.as_deref().filter(|s| !s.is_empty()) {
                            span { class: "mono muted", " @{bid}" }
                        }
                    }
                } else {
                    span { "Tuner" }
                }
                span { class: "msg-time", "{ts}" }
            }
            div { class: "msg-body", dangerous_inner_html: "{body_html}" }
            if !files.is_empty() {
                div { style: "margin-top:8px;",
                    for f in files {
                        {
                            let base = f.rsplit('/').next().unwrap_or(&f).to_string();
                            rsx! {
                                button {
                                    key: "{f}",
                                    r#type: "button",
                                    class: "file-chip",
                                    "data-file-path": "{f}",
                                    "📄 {base}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders `#live-stream-bubble` for active single-agent or multi-bot streaming turns.
#[component]
pub fn LiveStreamBubble() -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let managing = *state.engine_manager_open.read();
    let single_txt = state.live_stream_text.read().clone();
    let bot_streams = state.live_bot_streams.read().clone();
    let has_ask = state.ask_state.read().as_ref().is_some_and(|a| !a.questions.is_empty());
    let active_sess = state.active_session();
    let sending = *state.is_sending.read();
    let is_waiting = !managing && !has_ask && (sending || active_sess.as_ref().is_some_and(|s| s.busy && !s.asking));

    let hidden = managing || (single_txt.is_empty() && bot_streams.is_empty() && !is_waiting);
    let cls = if hidden {
        "msg-row msg-bot live-stream hidden"
    } else {
        "msg-row msg-bot live-stream"
    };
    let indicator = if single_txt.is_empty()
        && bot_streams.is_empty()
        && (sending || active_sess.as_ref().is_none_or(|s| s.session_id.is_empty()))
    {
        t(lang, "sessionPreparing")
    } else {
        t(lang, "streaming")
    };

    let body_html = if hidden {
        String::new()
    } else if !bot_streams.is_empty() {
        let streaming_lbl = escape_html(t(lang, "streaming"));
        let parts: Vec<String> = bot_streams
            .values()
            .map(|st| {
                format!(
                    "<div class=\"multi-bot-stream-item\"><div class=\"msg-meta\"><span>{} {} <span class=\"mono muted\">@{}</span> · {}</span></div><div>{}</div></div>",
                    escape_html(&st.avatar),
                    escape_html(&st.name),
                    escape_html(&st.bot_id),
                    streaming_lbl,
                    render_markdown_with_lang(&st.text, lang)
                )
            })
            .collect();
        parts.join("<hr style=\"border:none;border-top:1px solid var(--border);margin:8px 0;\">")
    } else if single_txt.is_empty() {
        String::from("<div class=\"stream-wait-dots\" aria-hidden=\"true\"><span></span><span></span><span></span></div>")
    } else {
        render_markdown_with_lang(&single_txt, lang)
    };

    rsx! {
        div { id: "live-stream-bubble", class: "{cls}",
            div { class: "msg-sender-row",
                span { "Tuner" }
                span { class: "stream-indicator", "{indicator}" }
            }
            div { id: "live-stream-body", class: "msg-body", dangerous_inner_html: "{body_html}" }
        }
    }
}
