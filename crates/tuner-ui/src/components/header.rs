//! # Center Chat Header (`components/header.rs`)
//!
//! ## Overview
//! Renders single-source `header#topic-banner.chat-header` with `#btn-toggle-sidebar`,
//! `#active-topic-title`, `#active-channel-badge`, `#office-summary-pill` (when `office_open`),
//! `#active-topic-key`, `#active-topic-state`, `#btn-new`, `#btn-office` / `#btn-office-close`,
//! `#btn-voice`, and `#btn-toggle-inspector` (`#inspector-attn-badge`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #chat-header, #topic-banner, #office-badge, #single-source-header

use crate::components::office_cards::compute_office_counts;
use crate::components::sidebar_row::format_session_label;
use crate::components::voice::ws_client::{stop_voice_call, toggle_voice_call};
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::{notify_inspector_refresh, refresh_office_state};
use crate::state::chat_actions::reset_current_session;
use dioxus::prelude::*;

fn compute_draft_title_and_badge(state: &AppState, lang: Lang) -> (String, String, &'static str) {
    let is_tg = *state.transport_tab.read() == "tg";
    let tg_connected = *state.telegram_connected.read();
    let tg_uname = state.telegram_bot_username.read().clone();

    if *state.needs_onboarding.read() {
        return (t(lang, "onboardHeroTitle").into(), String::new(), "pill hidden");
    }
    if is_tg && !tg_connected {
        return (t(lang, "tgSetupHeaderTitle").into(), t(lang, "tgNotConnectedBadge").into(), "pill");
    }
    if is_tg {
        let btxt = if !tg_uname.is_empty() { format!("✈️ @{tg_uname}") } else { t(lang, "channelBadgeTg").into() };
        return (t(lang, "draftTitleTg").into(), btxt, "pill pill-info");
    }
    let draft_part = state.draft_owner_bot_id();
    let title = if draft_part != "default" && let Some(bot) = state.find_bot(&draft_part) {
        let av = if bot.avatar.is_empty() { "🗂️" } else { &bot.avatar };
        format!("{} · {av} {} (@{})", t(lang, "draftTitleWeb"), bot.name, bot.id)
    } else {
        t(lang, "draftTitleWeb").into()
    };
    (title, t(lang, "channelBadgeWeb").into(), "pill")
}

fn compute_header_title_and_badge(state: &AppState, lang: Lang, narrow: bool) -> (String, String, &'static str) {
    if *state.office_open.read() {
        let key = if narrow { "officeTitleMobile" } else { "officeTitleDesktop" };
        return (t(lang, key).into(), String::new(), "pill hidden");
    }
    if *state.engine_manager_open.read() {
        return (t(lang, "engineMgrTitle").into(), String::new(), "pill hidden");
    }
    if let Some(sess) = state.active_session() {
        let title = format_session_label(&sess, lang);
        let tg_uname = state.telegram_bot_username.read().clone();
        let (badge_txt, badge_cls) = if sess.transport == "tg" {
            let txt = if !tg_uname.is_empty() { format!("✈️ @{tg_uname}") } else { t(lang, "channelBadgeTg").into() };
            (txt, "pill pill-info")
        } else {
            (t(lang, "channelBadgeWeb").into(), "pill")
        };
        return (title, badge_txt, badge_cls);
    }
    compute_draft_title_and_badge(state, lang)
}

#[component]
fn HeaderStageButtons(lang: Lang, narrow: bool) -> Element {
    let mut state = use_context::<AppState>();
    let office_open = *state.office_open.read();
    let (_, act, attn) = compute_office_counts(&state.office_state.read());
    let (b_txt, b_cls) = if attn > 0 {
        (format!("!{attn}"), "office-hdr-badge attn")
    } else if act > 0 {
        (act.to_string(), "office-hdr-badge active")
    } else {
        ("0".into(), "office-hdr-badge")
    };
    let voice_cls = if *state.voice_open.read() { "ghost-btn voice-btn active" } else { "ghost-btn voice-btn" };
    let back_lbl = if narrow { t(lang, "officeBackMobile") } else { t(lang, "officeBackChatBtn") };

    rsx! {
        if office_open {
            button {
                id: "btn-office-close", class: "ghost-btn office-close-btn active", r#type: "button",
                onclick: move |_| state.office_open.set(false),
                "{back_lbl}"
            }
        } else {
            button {
                id: "btn-office", class: "ghost-btn office-btn", r#type: "button",
                title: "{t(lang, \"officeBtnTitle\")}",
                onclick: move |_| {
                    state.engine_manager_open.set(false);
                    if *state.voice_open.peek() { stop_voice_call(state); }
                    wasm_bindgen_futures::spawn_local(async move { refresh_office_state(state).await; });
                    state.office_open.set(true);
                },
                span { "🏢" }
                span { class: "office-btn-label", "{t(lang, \"officeBtn\")}" }
                span { id: "office-active-badge", class: "{b_cls}", "{b_txt}" }
            }
        }
        button {
            id: "btn-voice", class: "{voice_cls}", r#type: "button",
            title: "{t(lang, \"voiceBtnTitle\")}",
            onclick: move |_| toggle_voice_call(state),
            span { class: "voice-mic-icon", "🎙️" }
            span { class: "voice-btn-label", "{t(lang, \"voiceBtn\")}" }
        }
    }
}

#[component]
fn HeaderRightControls(show_new_btn: bool, narrow: bool) -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let has_hitl = !state.hitl_sessions.read().is_empty();
    let new_cls = if show_new_btn { "ghost-btn btn-new-session" } else { "ghost-btn btn-new-session hidden" };
    let sep_cls = if show_new_btn { "hdr-sep" } else { "hdr-sep hidden" };
    let attn_cls = if has_hitl { "inspector-attn-badge" } else { "inspector-attn-badge hidden" };

    rsx! {
        div { class: "chat-header-right",
            button {
                id: "btn-new",
                class: "{new_cls}",
                r#type: "button",
                title: "{t(lang, \"newSessionTitle\")}",
                onclick: move |_| {
                    wasm_bindgen_futures::spawn_local(async move {
                        reset_current_session(state).await;
                    });
                },
                "{t(lang, \"newSession\")}"
            }
            span { class: "{sep_cls}", "aria-hidden": "true" }
            HeaderStageButtons { lang, narrow }
            button {
                id: "btn-toggle-inspector",
                class: if *state.inspector_open.read() { "ghost-btn inspector-toggle-btn active" } else { "ghost-btn inspector-toggle-btn" },
                r#type: "button",
                title: "{t(lang, \"toolsPanelTitle\")}",
                "aria-label": "{t(lang, \"toolsPanel\")}",
                onclick: move |_| {
                    let next = !*state.inspector_open.peek();
                    state.inspector_open.set(next);
                    state.inspector_mobile_open.set(next);
                    state.sidebar_open.set(false);
                    if next {
                        notify_inspector_refresh(state);
                    }
                },
                svg {
                    class: "inspector-btn-icon", width: "16", height: "16", view_box: "0 0 24 24",
                    fill: "none", stroke: "currentColor", stroke_width: "2",
                    stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
                    rect { x: "3", y: "3", width: "18", height: "18", rx: "2" }
                    line { x1: "15", y1: "3", x2: "15", y2: "21" }
                }
                span { class: "inspector-btn-label", "{t(lang, \"toolsPanel\")}" }
                span { id: "inspector-attn-badge", class: "{attn_cls}", "!" }
            }
        }
    }
}

/// Renders `#topic-banner` at the top of `#chat-pane`.
#[component]
pub fn ChatHeader() -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let narrow = *state.is_mobile_narrow.read();
    let office_open = *state.office_open.read();
    let managing = *state.engine_manager_open.read();
    let active_sess = state.active_session();
    let (title_txt, ch_txt, ch_cls) = compute_header_title_and_badge(&state, lang, narrow);

    let (parts_cnt, topics_cnt, _) = compute_office_counts(&state.office_state.read());
    let (parts_str, topics_str) = (parts_cnt.to_string(), topics_cnt.to_string());
    let sum_key = if narrow { "officeSummaryMobile" } else { "officeSummaryStatus" };
    let office_summary = t_vars(lang, sum_key, &[("parts", &parts_str), ("topics", &topics_str)]);

    let (sk_txt, state_txt, state_cls, show_new_btn) = match (&active_sess, managing || office_open) {
        (Some(s), false) => {
            let (lbl, cls) = if s.asking {
                ("Asking", "status-badge pill-warn")
            } else if s.busy {
                ("Running", "status-badge pill-ok")
            } else {
                ("Idle", "status-badge hidden")
            };
            (s.session_key.clone(), lbl, cls, true)
        }
        _ => (String::new(), "Idle", "status-badge hidden", false),
    };
    let hdr_cls = if *state.voice_open.read() { "chat-header hidden" } else { "chat-header" };

    rsx! {
        header { id: "topic-banner", class: "{hdr_cls}",
            div { class: "chat-header-left",
                button {
                    id: "btn-toggle-sidebar",
                    class: "ghost-icon-btn mobile-only",
                    r#type: "button",
                    "aria-label": "Menu",
                    onclick: move |_| {
                        let next = !*state.sidebar_open.peek();
                        state.sidebar_open.set(next);
                        state.inspector_mobile_open.set(false);
                    },
                    "☰"
                }
                h1 { id: "active-topic-title", class: "topic-title", "{title_txt}" }
                span { id: "active-channel-badge", class: "{ch_cls}", "{ch_txt}" }
                if office_open {
                    span { id: "office-summary-pill", class: "pill office-summary-pill", "{office_summary}" }
                }
                span { id: "active-topic-key", class: "sr-only", "{sk_txt}" }
                span { id: "active-topic-state", class: "{state_cls}", "data-state": "{state_txt}", "{state_txt}" }
            }
            HeaderRightControls { show_new_btn, narrow }
        }
    }
}
