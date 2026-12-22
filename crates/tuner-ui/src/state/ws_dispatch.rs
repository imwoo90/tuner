//! # Real-Time WebEvent Dispatcher (`state/ws_dispatch.rs`)
//!
//! ## Overview
//! Applies incoming `tuner_proto::WebEvent` messages from `/dashboard/api/ws` to `AppState`
//! signals, keeping session rows, streaming bubbles, multi-question `AskQuestion` cards,
//! Virtual Office desks, Voice Desk Stage, HITL banners, and Inspector tabs synchronized.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #ws-dispatch, #web-event, #streaming-chat, #ask-question-sync

use crate::api::ActiveAskDto;
use crate::state::AppState;
use crate::state::actions::{
    ensure_models_loaded, load_sessions, notify_inspector_refresh, refresh_hitl_status,
    refresh_office_state, refresh_ready_providers,
};
use crate::state::studio_sync::sync_studio_on_incoming_files;
use crate::state::voice_state::forward_web_event_to_voice;
use crate::state::ws_office::{on_office_bot_delta, on_office_bot_result, on_session_updated};
use crate::utils::dom::{is_chat_near_bottom, scroll_chat_to_bottom};
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use tuner_proto::WebEvent;
use tuner_proto::dto::ChatMessageDto;

pub(crate) fn schedule_scroll_if_sticky(was_near_bottom: bool) {
    if was_near_bottom {
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(16).await;
            scroll_chat_to_bottom();
        });
    }
}

pub(crate) fn push_chat_message(mut state: AppState, msg: ChatMessageDto) {
    state.messages.write().push(msg);
    schedule_scroll_if_sticky(true);
}

fn bump_provider_setup_seq(mut state: AppState) {
    let next = state.provider_setup_seq.peek().wrapping_add(1);
    state.provider_setup_seq.set(next);
}

fn on_ask_question(mut state: AppState, ev: WebEvent) {
    let WebEvent::AskQuestion {
        session_key,
        session_id,
        provider,
        questions,
        current_index,
        answers,
    } = ev
    else {
        return;
    };
    if *state.active_session_key.peek() == session_key {
        state.ask_state.set(Some(ActiveAskDto {
            session_key: session_key.clone(),
            session_id,
            provider,
            questions,
            current_index,
            answers,
        }));
        if let Some(s) = state.sessions.write().iter_mut().find(|x| x.session_key == session_key) {
            s.asking = true;
        }
        schedule_scroll_if_sticky(true);
    }
}

fn on_turn_result(mut state: AppState, ev: WebEvent) {
    let WebEvent::TurnResult {
        session_key,
        session_id,
        text,
        is_error,
        files,
        timestamp,
    } = ev
    else {
        return;
    };
    if *state.active_session_key.peek() == session_key {
        state.live_stream_text.set(String::new());
        let incoming_files = files.clone();
        if !text.is_empty() {
            push_chat_message(
                state,
                ChatMessageDto {
                    seq: None,
                    session_id,
                    timestamp,
                    sender: "bot".to_string(),
                    bot_id: None,
                    bot_name: None,
                    bot_avatar: None,
                    text,
                    is_success: !is_error,
                    error: None,
                    mentioned_bots: Vec::new(),
                    mentions_owner: false,
                    files,
                },
            );
        }
        sync_studio_on_incoming_files(state, &incoming_files);
    }
    wasm_bindgen_futures::spawn_local(async move {
        load_sessions(state).await;
        refresh_office_state(state).await;
    });
    if *state.inspector_tab.peek() == "tree" {
        notify_inspector_refresh(state);
    }
}

fn handle_provider_setup_updated(mut state: AppState, provider: String) {
    state.models_by_provider.write().remove(&provider);
    bump_provider_setup_seq(state);
    if *state.inspector_tab.peek() == "engines" {
        notify_inspector_refresh(state);
    }
    wasm_bindgen_futures::spawn_local(async move {
        refresh_ready_providers(state).await;
        if provider != "gemini" {
            ensure_models_loaded(state, &provider).await;
        }
        refresh_hitl_status(state).await;
        if *state.inspector_open.peek()
            && *state.inspector_tab.peek() == "browser"
            && state.hitl_sessions.peek().is_empty()
        {
            state.inspector_open.set(false);
            state.inspector_mobile_open.set(false);
        }
    });
}

fn dispatch_system_event(mut state: AppState, ev: WebEvent) {
    match ev {
        WebEvent::CronUpdated { .. } => {
            if *state.inspector_tab.peek() == "cron" {
                notify_inspector_refresh(state);
            }
        }
        WebEvent::HitlUpdated { .. } => {
            wasm_bindgen_futures::spawn_local(async move {
                let had_sessions = !state.hitl_sessions.peek().is_empty();
                refresh_hitl_status(state).await;
                if had_sessions && state.hitl_sessions.peek().is_empty() {
                    state.active_browser_token.set(String::new());
                    if state.browser_done_site.peek().is_none() {
                        state.browser_done_site.set(Some("site".to_string()));
                    }
                }
            });
            if *state.inspector_tab.peek() == "browser" {
                notify_inspector_refresh(state);
            }
        }
        WebEvent::ProviderSetupUpdated { provider } => {
            handle_provider_setup_updated(state, provider);
        }
        WebEvent::TelegramStatusUpdated { connected, bot_username } => {
            let next_name = bot_username.unwrap_or_default();
            let changed = *state.telegram_connected.peek() != connected
                || *state.telegram_bot_username.peek() != next_name;
            state.telegram_connected.set(connected);
            state.telegram_bot_username.set(next_name);
            if changed {
                bump_provider_setup_seq(state);
                if *state.inspector_tab.peek() == "engines" {
                    notify_inspector_refresh(state);
                }
            }
        }
        WebEvent::OfficeUpdated => {
            wasm_bindgen_futures::spawn_local(async move {
                refresh_office_state(state).await;
            });
        }
        _ => {}
    }
}

fn on_user_message(mut state: AppState, session_key: String, source: String, text: String, timestamp: String) {
    if *state.active_session_key.peek() == session_key {
        if source == "web" {
            let mut echoes = state.pending_user_echoes.write();
            if let Some(pos) = echoes.iter().position(|t| t == &text) {
                echoes.remove(pos);
                return;
            }
        }
        push_chat_message(
            state,
            ChatMessageDto {
                seq: None,
                session_id: None,
                timestamp,
                sender: "user".to_string(),
                bot_id: None,
                bot_name: None,
                bot_avatar: None,
                text,
                is_success: true,
                error: None,
                mentioned_bots: Vec::new(),
                mentions_owner: false,
                files: Vec::new(),
            },
        );
    }
}

/// Dispatches a deserialized [`WebEvent`] against the central [`AppState`].
pub fn handle_ws_event(mut state: AppState, ev: WebEvent) {
    forward_web_event_to_voice(state, &ev);
    match ev {
        ev @ WebEvent::SessionUpdated { .. } => on_session_updated(state, ev),
        WebEvent::UserMessage { session_key, source, text, timestamp } => {
            on_user_message(state, session_key, source, text, timestamp);
        }
        WebEvent::StreamDelta { session_key, text, .. } => {
            if *state.active_session_key.peek() == session_key {
                let stick = is_chat_near_bottom();
                state.live_stream_text.set(text);
                schedule_scroll_if_sticky(stick);
            }
        }
        WebEvent::OfficeBotDelta { session_key, bot_id, bot_name, bot_avatar, text } => {
            on_office_bot_delta(state, session_key, bot_id, bot_name, bot_avatar, text);
        }
        ev @ WebEvent::OfficeBotResult { .. } => on_office_bot_result(state, ev),
        ev @ WebEvent::AskQuestion { .. } => on_ask_question(state, ev),
        WebEvent::AskResolved { session_key, .. } => {
            if *state.active_session_key.peek() == session_key {
                state.ask_state.set(None);
                if let Some(s) = state.sessions.write().iter_mut().find(|x| x.session_key == session_key) {
                    s.asking = false;
                }
            }
        }
        ev @ WebEvent::TurnResult { .. } => on_turn_result(state, ev),
        other => dispatch_system_event(state, other),
    }
}
