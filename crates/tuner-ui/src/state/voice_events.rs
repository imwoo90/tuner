//! # Voice Stage Event Forwarding & JS Interop (`state/voice_events.rs`)
//!
//! ## Overview
//! Forwards background `WebEvent` frames into [`crate::state::voice_state::VoiceState`] sub-topic
//! deck signals, hydrates `#voice-peek-sheet` history, and exposes `window.__tunerVoice`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-events, #tuner-voice-bridge, #voice-peek-loader

use crate::api::http::api_get_json;
use crate::api::{ActiveAskDto, SessionHistoryResponse};
use crate::state::AppState;
use crate::state::voice_state::VoiceResultEntry;
use crate::utils::dom::scroll_element_to_bottom;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use tuner_proto::WebEvent;
use tuner_proto::dto::{AskQuestionData, ChatMessageDto};
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

/// Loads `#voice-peek-sheet` transcript history for `session_key`.
pub fn refresh_voice_peek(mut state: AppState, session_key: String) {
    if session_key.is_empty() {
        return;
    }
    state.voice.peek_session_key.set(session_key.clone());
    state.voice.peek_loading.set(true);
    wasm_bindgen_futures::spawn_local(async move {
        let url = format!(
            "/dashboard/api/sessions/history?session_key={}",
            encode_uri_component(&session_key)
        );
        if let Ok(hist) = api_get_json::<SessionHistoryResponse>(&url).await
            && *state.voice.peek_session_key.peek() == session_key
        {
            let tail: Vec<ChatMessageDto> = hist
                .messages
                .into_iter()
                .rev()
                .take(20)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            state.voice.peek_messages.set(tail);
            state.voice.peek_live_stream.set(hist.live_stream);
            state.voice.peek_loading.set(false);
            TimeoutFuture::new(16).await;
            scroll_element_to_bottom("voice-peek-body");
        } else {
            state.voice.peek_loading.set(false);
        }
    });
}

fn store_voice_ask(mut state: AppState, ask: ActiveAskDto) {
    let sk = ask.session_key.clone();
    state.voice.touched_keys.write().insert(sk.clone());
    state.voice.open_asks.write().insert(sk, ask);
}

fn record_voice_turn_result(mut state: AppState, sk: &str, text: &str, is_error: bool) {
    state.voice.touched_keys.write().insert(sk.to_string());
    state.voice.live_deltas.write().remove(sk);
    state.voice.recent_results.write().insert(
        sk.to_string(),
        VoiceResultEntry { text: text.to_string(), is_error },
    );
    if *state.voice.peek_session_key.peek() == sk {
        refresh_voice_peek(state, sk.to_string());
    }
}

/// Applies a [`WebEvent`] to the Voice Stage sub-topic deck when `voice_open` is active.
pub fn forward_web_event_to_voice(mut state: AppState, ev: &WebEvent) {
    if !*state.voice_open.peek() {
        return;
    }
    match ev {
        WebEvent::SessionUpdated { session_key, busy, asking, .. } => {
            if *busy || *asking {
                state.voice.touched_keys.write().insert(session_key.clone());
            }
            if !*asking {
                state.voice.open_asks.write().remove(session_key);
            }
        }
        WebEvent::StreamDelta { session_key, text, .. } => {
            state.voice.touched_keys.write().insert(session_key.clone());
            state.voice.live_deltas.write().insert(session_key.clone(), text.clone());
            if *state.voice.peek_session_key.peek() == *session_key {
                state.voice.peek_live_stream.set(text.clone());
            }
        }
        WebEvent::AskQuestion {
            session_key,
            session_id,
            provider,
            questions,
            current_index,
            answers,
        } => store_voice_ask(
            state,
            ActiveAskDto {
                session_key: session_key.clone(),
                session_id: session_id.clone(),
                provider: provider.clone(),
                questions: questions.clone(),
                current_index: *current_index,
                answers: answers.clone(),
            },
        ),
        WebEvent::AskResolved { session_key, .. } => {
            state.voice.open_asks.write().remove(session_key);
        }
        WebEvent::TurnResult { session_key, text, is_error, .. } => {
            record_voice_turn_result(state, session_key, text, *is_error);
        }
        _ => {}
    }
}

fn handle_js_ask_event(state: AppState, sk: &str, val: &serde_json::Value) {
    let qs: Vec<AskQuestionData> = val
        .get("questions")
        .and_then(|q| serde_json::from_value(q.clone()).ok())
        .unwrap_or_default();
    let cidx = val.get("current_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    store_voice_ask(
        state,
        ActiveAskDto {
            session_key: sk.to_string(),
            session_id: String::new(),
            provider: String::new(),
            questions: qs,
            current_index: cidx,
            answers: Vec::new(),
        },
    );
}

fn handle_synthetic_voice_js_event(mut state: AppState, val: &serde_json::Value) {
    if !*state.voice_open.peek() {
        return;
    }
    let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or_default();
    let sk = val.get("session_key").and_then(|v| v.as_str()).unwrap_or_default();
    if sk.is_empty() {
        return;
    }
    match kind {
        "session_updated" => {
            let busy = val.get("busy").and_then(|v| v.as_bool()).unwrap_or(false);
            let asking = val.get("asking").and_then(|v| v.as_bool()).unwrap_or(false);
            if busy || asking {
                state.voice.touched_keys.write().insert(sk.to_string());
            }
            if !asking {
                state.voice.open_asks.write().remove(sk);
            }
        }
        "stream_delta" => {
            let txt = val.get("text").and_then(|v| v.as_str()).unwrap_or_default();
            state.voice.touched_keys.write().insert(sk.to_string());
            state.voice.live_deltas.write().insert(sk.to_string(), txt.to_string());
        }
        "ask_question" => handle_js_ask_event(state, sk, val),
        "ask_resolved" => {
            state.voice.open_asks.write().remove(sk);
        }
        "turn_result" => {
            let txt = val.get("text").and_then(|v| v.as_str()).unwrap_or_default();
            let is_err = val.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
            record_voice_turn_result(state, sk, txt, is_err);
        }
        _ => {}
    }
}

/// Installs `window.__tunerVoice` (`handleWsEvent`, `isActive`, `sendText`, `notifyActiveTopic`).
pub fn install_voice_js_bridge(state: AppState) {
    let Some(win) = web_sys::window() else {
        return;
    };
    let obj = js_sys::Object::new();

    let st_ev = state;
    let on_ws_ev = Closure::<dyn FnMut(JsValue)>::new(move |js_ev: JsValue| {
        if let Ok(json_js) = js_sys::JSON::stringify(&js_ev)
            && let Some(raw) = json_js.as_string()
            && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw)
        {
            handle_synthetic_voice_js_event(st_ev, &parsed);
        }
    });
    let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("handleWsEvent"), on_ws_ev.as_ref());
    on_ws_ev.forget();

    let st_act = state;
    let is_act = Closure::<dyn Fn() -> bool>::new(move || *st_act.voice_open.peek());
    let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("isActive"), is_act.as_ref());
    is_act.forget();

    let mut st_txt = state;
    let send_txt = Closure::<dyn FnMut(String) -> bool>::new(move |txt: String| {
        st_txt.voice.send_quick_text(&txt)
    });
    let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("sendText"), send_txt.as_ref());
    send_txt.forget();

    let notify_topic = Closure::<dyn FnMut(String)>::new(move |sk: String| {
        if *state.voice_open.peek() {
            let _ = state.voice.send_ws_json(&serde_json::json!({
                "type": "active_topic",
                "session_key": sk,
            }));
        }
    });
    let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("notifyActiveTopic"), notify_topic.as_ref());
    notify_topic.forget();

    let _ = js_sys::Reflect::set(&win, &JsValue::from_str("__tunerVoice"), &obj);
}
