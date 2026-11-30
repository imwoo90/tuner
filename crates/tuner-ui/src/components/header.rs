//! # Center Chat Header (`components/header.rs`)
//!
//! ## Overview
//! Renders `header#topic-banner.chat-header` with `#btn-toggle-sidebar`, `#active-topic-title`,
//! `#active-channel-badge`, `#active-topic-key`, `#active-topic-state`, `#btn-office`
//! (`#office-active-badge`), `#btn-voice`, `#btn-new`, `#btn-toggle-inspector`, `#btn-lang`,
//! and `#btn-theme`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #chat-header, #topic-banner, #office-badge, #theme-toggle, #lang-toggle

use crate::components::sidebar_row::format_session_label;
use crate::components::voice::ws_client::{stop_voice_call, toggle_voice_call};
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::actions::{notify_inspector_refresh, refresh_office_state};
use crate::state::chat_actions::{reset_current_session, switch_ui_lang, toggle_theme};
use dioxus::prelude::*;
use std::collections::HashSet;
use tuner_proto::office::OfficeStateSnapshot;

fn compute_draft_title_and_badge(state: &AppState, lang: Lang) -> (String, String, &'static str) {
    let is_tg = *state.transport_tab.read() == "tg";
    let tg_connected = *state.telegram_connected.read();
    let tg_uname = state.telegram_bot_username.read().clone();

    if *state.needs_onboarding.read() {
        return (t(lang, "onboardHeroTitle").to_string(), String::new(), "pill hidden");
    }
    if is_tg && !tg_connected {
        return (t(lang, "tgSetupHeaderTitle").to_string(), t(lang, "tgNotConnectedBadge").to_string(), "pill");
    }
    if is_tg {
        let btxt = if !tg_uname.is_empty() { format!("✈️ @{tg_uname}") } else { t(lang, "channelBadgeTg").into() };
        return (t(lang, "draftTitleTg").to_string(), btxt, "pill pill-info");
    }
    let draft_part = state.draft_owner_bot_id();
    let title = if draft_part != "default" && let Some(bot) = state.find_bot(&draft_part) {
        let av = if bot.avatar.is_empty() { "🗂️" } else { &bot.avatar };
        format!("{} · {av} {} (@{})", t(lang, "draftTitleWeb"), bot.name, bot.id)
    } else {
        t(lang, "draftTitleWeb").to_string()
    };
    (title, t(lang, "channelBadgeWeb").to_string(), "pill")
}

fn compute_header_title_and_badge(state: &AppState, lang: Lang) -> (String, String, &'static str) {
    if *state.engine_manager_open.read() {
        return (t(lang, "engineMgrTitle").to_string(), String::new(), "pill hidden");
    }
    if let Some(sess) = state.active_session() {
        let title = format_session_label(&sess, lang);
        let tg_uname = state.telegram_bot_username.read().clone();
        let (badge_txt, badge_cls) = if sess.transport == "tg" {
            let txt = if !tg_uname.is_empty() { format!("✈️ @{tg_uname}") } else { t(lang, "channelBadgeTg").into() };
            (txt, "pill pill-info")
        } else {
            (t(lang, "channelBadgeWeb").to_string(), "pill")
        };
        return (title, badge_txt, badge_cls);
    }
    compute_draft_title_and_badge(state, lang)
}

fn compute_office_badge(snap: &OfficeStateSnapshot) -> (String, &'static str) {
    let mut seen_keys = HashSet::new();
    let mut attn_keys = HashSet::new();
    for desk in &snap.desks {
        for seat in &desk.seats {
            seen_keys.insert(seat.session_key.clone());
            if seat.needs_attention {
                attn_keys.insert(seat.session_key.clone());
            }
        }
    }
    if !attn_keys.is_empty() {
        (format!("!{}", attn_keys.len()), "office-hdr-badge attn")
    } else if !seen_keys.is_empty() {
        (seen_keys.len().to_string(), "office-hdr-badge active")
    } else {
        ("0".to_string(), "office-hdr-badge")
    }
}

#[component]
fn HeaderStageButtons(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let (office_badge_txt, office_badge_cls) = compute_office_badge(&state.office_state.read());
    let office_cls = if *state.office_open.read() { "ghost-btn office-btn active" } else { "ghost-btn office-btn" };
    let voice_cls = if *state.voice_open.read() { "ghost-btn voice-btn active" } else { "ghost-btn voice-btn" };

    rsx! {
        button {
            id: "btn-office",
            class: "{office_cls}",
            r#type: "button",
            title: "{t(lang, \"officeBtnTitle\")}",
            onclick: move |_| {
                let next = !*state.office_open.peek();
                if next {
                    if *state.voice_open.peek() {
                        stop_voice_call(state);
                    }
                    wasm_bindgen_futures::spawn_local(async move {
                        refresh_office_state(state).await;
                    });
                }
                state.office_open.set(next);
            },
            span { "🏢" }
            span { class: "office-btn-label", "{t(lang, \"officeBtn\")}" }
            span { id: "office-active-badge", class: "{office_badge_cls}", "{office_badge_txt}" }
        }
        button {
            id: "btn-voice",
            class: "{voice_cls}",
            r#type: "button",
            title: "{t(lang, \"voiceBtnTitle\")}",
            onclick: move |_| toggle_voice_call(state),
            span { class: "voice-mic-icon", "🎙️" }
            span { class: "voice-btn-label", "{t(lang, \"voiceBtn\")}" }
        }
    }
}

#[component]
fn HeaderRightControls(show_new_btn: bool) -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let is_dark = *state.is_dark.read();
    let new_cls = if show_new_btn { "ghost-btn" } else { "ghost-btn hidden" };
    let theme_icon = if is_dark { "☀" } else { "☾" };
    let theme_title = if is_dark { t(lang, "switchToLight") } else { t(lang, "switchToDark") };

    rsx! {
        div { class: "chat-header-right",
            HeaderStageButtons { lang }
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
            button {
                id: "btn-toggle-inspector",
                class: if *state.inspector_open.read() { "ghost-btn active" } else { "ghost-btn" },
                r#type: "button",
                title: "{t(lang, \"toolsPanelTitle\")}",
                onclick: move |_| {
                    let next = !*state.inspector_open.peek();
                    state.inspector_open.set(next);
                    state.inspector_mobile_open.set(next);
                    state.sidebar_open.set(false);
                    if next {
                        notify_inspector_refresh(state);
                    }
                },
                "{t(lang, \"toolsPanel\")}"
            }
            button {
                id: "btn-lang",
                class: "ghost-btn lang-btn",
                r#type: "button",
                title: "{t(lang, \"langToggleTitle\")}",
                onclick: move |_| switch_ui_lang(state, None),
                "{lang.badge()}"
            }
            button {
                id: "btn-theme",
                class: "ghost-icon-btn",
                r#type: "button",
                "aria-label": "Theme",
                title: "{theme_title}",
                onclick: move |_| toggle_theme(state),
                "{theme_icon}"
            }
        }
    }
}

/// Renders `#topic-banner` at the top of `#chat-pane`.
#[component]
pub fn ChatHeader() -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let managing_engines = *state.engine_manager_open.read();
    let active_sess = state.active_session();
    let (title_txt, ch_txt, ch_cls) = compute_header_title_and_badge(&state, lang);

    let (sk_txt, state_txt, state_cls, show_new_btn) = match (&active_sess, managing_engines) {
        (Some(s), false) => {
            let (st_label, st_cls) = if s.asking {
                ("Asking", "status-badge pill-warn")
            } else if s.busy {
                ("Running", "status-badge pill-ok")
            } else {
                ("Idle", "status-badge hidden")
            };
            (s.session_key.clone(), st_label, st_cls, true)
        }
        _ => (String::new(), "Idle", "status-badge hidden", false),
    };

    let hdr_cls = if *state.voice_open.read() {
        "chat-header hidden"
    } else {
        "chat-header"
    };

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
                span { id: "active-topic-key", class: "sr-only", "{sk_txt}" }
                span { id: "active-topic-state", class: "{state_cls}", "data-state": "{state_txt}", "{state_txt}" }
            }
            HeaderRightControls { show_new_btn }
        }
    }
}
