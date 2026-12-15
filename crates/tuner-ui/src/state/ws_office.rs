//! # Session & Virtual Office WebEvent Handlers (`state/ws_office.rs`)
//!
//! ## Overview
//! Handles `SessionUpdated`, `OfficeBotDelta`, and `OfficeBotResult` WebSocket events on behalf
//! of `state/ws_dispatch.rs`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #ws-office, #session-updated, #multi-bot-delta

use crate::state::actions::{
    ensure_models_loaded, load_sessions, notify_inspector_refresh, refresh_office_state,
};
use crate::state::studio_sync::sync_studio_on_incoming_files;
use crate::state::ws_dispatch::{push_chat_message, schedule_scroll_if_sticky};
use crate::state::{AppState, LiveBotStream};
use crate::utils::dom::is_chat_near_bottom;
use dioxus::prelude::*;
use tuner_proto::WebEvent;
use tuner_proto::dto::ChatMessageDto;

pub(crate) fn on_session_updated(mut state: AppState, ev: WebEvent) {
    let WebEvent::SessionUpdated {
        session_key,
        provider,
        model,
        effort,
        topic_name,
        pinned,
        archived,
        busy,
        asking,
    } = ev
    else {
        return;
    };
    let is_active = *state.active_session_key.peek() == session_key;
    let mut found = false;
    {
        let mut list = state.sessions.write();
        if let Some(target) = list.iter_mut().find(|s| s.session_key == session_key) {
            target.provider = provider.clone();
            target.model = model.clone();
            target.effort = effort.clone();
            target.topic_name = topic_name;
            target.pinned = pinned;
            target.archived = archived;
            target.busy = busy;
            target.asking = asking;
            found = true;
        }
    }
    if is_active {
        if !asking && state.ask_state.peek().is_some() {
            state.ask_state.set(None);
        }
        if !busy && !state.live_stream_text.peek().is_empty() {
            state.live_stream_text.set(String::new());
        }
        let mut d = state.draft.write();
        d.provider = provider.clone();
        d.model = model;
        d.effort = effort.unwrap_or_default();
    }
    wasm_bindgen_futures::spawn_local(async move {
        if !found {
            load_sessions(state).await;
        }
        if is_active {
            ensure_models_loaded(state, &provider).await;
        }
        refresh_office_state(state).await;
    });
}

pub(crate) fn on_office_bot_delta(
    mut state: AppState,
    session_key: String,
    bot_id: String,
    bot_name: String,
    bot_avatar: String,
    text: String,
) {
    if *state.active_session_key.peek() == session_key {
        let stick = is_chat_near_bottom();
        state.live_bot_streams.write().insert(
            bot_id.clone(),
            LiveBotStream {
                bot_id,
                name: if bot_name.is_empty() { "Bot".to_string() } else { bot_name },
                avatar: if bot_avatar.is_empty() { "🤖".to_string() } else { bot_avatar },
                text,
            },
        );
        schedule_scroll_if_sticky(stick);
    }
}

pub(crate) fn on_office_bot_result(mut state: AppState, ev: WebEvent) {
    let WebEvent::OfficeBotResult {
        session_key,
        bot_id,
        bot_name,
        bot_avatar,
        text,
        is_error,
        files,
        timestamp,
    } = ev
    else {
        return;
    };
    if *state.active_session_key.peek() == session_key {
        state.live_bot_streams.write().remove(&bot_id);
        let incoming_files = files.clone();
        if !text.is_empty() {
            push_chat_message(
                state,
                ChatMessageDto {
                    seq: None,
                    session_id: None,
                    timestamp,
                    sender: "bot".to_string(),
                    bot_id: Some(bot_id),
                    bot_name: Some(bot_name),
                    bot_avatar: Some(bot_avatar),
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
