//! # Gemini Live Voice WebSocket Lifecycle (`components/voice/ws_client.rs`)
//!
//! ## Overview
//! Connects `/dashboard/api/voice/ws?csrf=...&lang=...&topic=...`, verifies readiness via
//! `GET /dashboard/api/voice/status`, starts AudioWorklet capture on open, and auto-reconnects
//! transient WebSocket drops up to 4 times.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-ws-client, #gemini-live-signaling, #voice-call-lifecycle

use crate::api::VoiceStatusDto;
use crate::api::http::api_get_json;
use crate::components::voice::bridge::{
    bridge_flush_playback, bridge_set_capture_state, bridge_start_capture, bridge_stop_hardware,
    bridge_unlock_and_request_mic,
};
use crate::components::voice::ws_frames::handle_voice_ws_frame;
use crate::i18n::t;
use crate::state::AppState;
use crate::state::actions::{load_sessions, select_session};
use crate::utils::dom::local_storage_set;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

fn build_voice_ws_url(state: &AppState) -> Option<String> {
    let win = web_sys::window()?;
    let loc = win.location();
    let proto = loc.protocol().ok()?;
    let host = loc.host().ok()?;
    let ws_proto = if proto == "https:" { "wss:" } else { "ws:" };
    let sk = encode_uri_component(&state.active_session_key.peek());
    let lang = encode_uri_component(state.voice.peek_effective_lang(*state.lang.peek()));
    let csrf = encode_uri_component(&state.csrf_token.peek());
    Some(format!(
        "{ws_proto}//{host}/dashboard/api/voice/ws?csrf={csrf}&lang={lang}&topic={sk}"
    ))
}

/// Focuses `session_key` in the background Dashboard state when instructed by a voice tool call.
pub fn focus_voice_topic_in_dashboard(mut state: AppState, session_key: String) {
    wasm_bindgen_futures::spawn_local(async move {
        load_sessions(state).await;
        let target = state
            .sessions
            .peek()
            .iter()
            .find(|s| s.session_key == session_key)
            .cloned();
        if let Some(sess) = target {
            if *state.transport_tab.peek() != sess.transport {
                state.transport_tab.set(sess.transport.clone());
            }
            select_session(state, Some(sess)).await;
        }
    });
}

fn wire_ws_open(sock: &web_sys::WebSocket, state: AppState, my_gen: u64) {
    let on_open = Closure::<dyn FnMut()>::new(move || {
        if !*state.voice_open.peek() || *state.voice.call_gen.peek() != my_gen {
            return;
        }
        let st_frame = state;
        let mut st_warn = state;
        bridge_start_capture(
            move |b64: String| {
                if *st_frame.voice_open.peek() && *st_frame.voice.call_gen.peek() == my_gen {
                    let _ = st_frame.voice.send_ws_json(&serde_json::json!({
                        "type": "audio",
                        "data": b64,
                    }));
                }
            },
            move |warn_key: String| {
                if *st_warn.voice_open.peek() && *st_warn.voice.call_gen.peek() == my_gen {
                    let lang = *st_warn.lang.peek();
                    st_warn
                        .voice
                        .append_caption("tool", &format!("⚠️ {}", t(lang, &warn_key)), true);
                }
            },
        );
    });
    sock.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    on_open.forget();
}

fn open_voice_ws_leg(mut state: AppState, my_gen: u64, attempt: u32) {
    if !*state.voice_open.peek() || *state.voice.call_gen.peek() != my_gen {
        return;
    }
    let Some(ws_url) = build_voice_ws_url(&state) else {
        stop_voice_call(state);
        return;
    };
    let Ok(sock) = web_sys::WebSocket::new(&ws_url) else {
        stop_voice_call(state);
        return;
    };
    state.voice.ws_handle.set(Some(sock.clone()));
    wire_ws_open(&sock, state, my_gen);

    let st_msg = state;
    let on_msg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |ev: web_sys::MessageEvent| {
        if let Some(raw) = ev.data().as_string() {
            handle_voice_ws_frame(st_msg, my_gen, &raw);
        }
    });
    sock.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
    on_msg.forget();

    let mut st_close = state;
    let on_close = Closure::<dyn FnMut(web_sys::CloseEvent)>::new(move |_| {
        if !*st_close.voice_open.peek() || *st_close.voice.call_gen.peek() != my_gen {
            return;
        }
        st_close.voice.ws_handle.set(None);
        bridge_flush_playback();
        if attempt < 4 {
            let next_attempt = attempt + 1;
            st_close.voice.set_status("voiceReconnecting", "thinking");
            let delay_ms = (650 * next_attempt).min(3_500);
            wasm_bindgen_futures::spawn_local(async move {
                TimeoutFuture::new(delay_ms).await;
                open_voice_ws_leg(st_close, my_gen, next_attempt);
            });
        } else {
            stop_voice_call(st_close);
        }
    });
    sock.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    on_close.forget();
}

/// Terminates the active Voice Desk session, closes WebSocket & WebAudio, and restores Chat View.
pub fn stop_voice_call(mut state: AppState) {
    let next_gen = state.voice.call_gen.peek().wrapping_add(1);
    state.voice.call_gen.set(next_gen);
    if let Some(sock) = state.voice.ws_handle.write().take() {
        sock.set_onopen(None);
        sock.set_onmessage(None);
        sock.set_onclose(None);
        let _ = sock.close();
    }
    bridge_stop_hardware();
    state.voice_open.set(false);
    state.voice.muted.set(false);
    state.voice.kbd_open.set(false);
    state.voice.cfg_open.set(false);
    state.voice.ptt_talking.set(false);
    state.voice.peek_session_key.set(String::new());
}

fn reset_voice_signals_for_call(mut state: AppState) -> u64 {
    let my_gen = state.voice.call_gen.peek().wrapping_add(1);
    state.voice.call_gen.set(my_gen);
    state.voice.muted.set(false);
    state.voice.kbd_open.set(false);
    state.voice.cfg_open.set(false);
    state.voice.ptt_talking.set(false);
    state.voice.turns.write().clear();
    state.voice.touched_keys.write().clear();
    state.voice.live_deltas.write().clear();
    state.voice.open_asks.write().clear();
    state.voice.recent_results.write().clear();
    state.voice.peek_session_key.set(String::new());
    let lang = *state.lang.peek();
    state
        .voice
        .subtitle_override
        .set(Some(t(lang, "voiceConnectingHint").to_string()));
    state.voice.set_status("voiceConnecting", "thinking");
    my_gen
}

/// Starts a fresh Voice Desk call, unlocking WebAudio synchronously inside the click gesture.
pub fn start_voice_call(mut state: AppState) {
    let gain = (*state.voice.vol_pct.peek() as f64) / 100.0;
    let init_mode = state.voice.mic_mode.peek().clone();
    bridge_unlock_and_request_mic(gain);
    bridge_set_capture_state(false, &init_mode, false);
    state.office_open.set(false);

    wasm_bindgen_futures::spawn_local(async move {
        let Ok(st) = api_get_json::<VoiceStatusDto>("/dashboard/api/voice/status").await else {
            bridge_stop_hardware();
            return;
        };
        if !st.csrf_token.is_empty() {
            state.csrf_token.set(st.csrf_token);
        }
        if !st.ready {
            bridge_stop_hardware();
            state.engine_manager_open.set(true);
            return;
        }
        let my_gen = reset_voice_signals_for_call(state);
        state.voice_open.set(true);
        open_voice_ws_leg(state, my_gen, 0);
    });
}

/// Toggles the Voice Desk Stage from `#btn-voice`.
pub fn toggle_voice_call(state: AppState) {
    if *state.voice_open.peek() {
        stop_voice_call(state);
    } else {
        start_voice_call(state);
    }
}

/// Switches spoken language (`ko`, `en`, `auto`) and reconnects `/dashboard/api/voice/ws` live.
pub fn switch_voice_spoken_lang(mut state: AppState, next: &str) {
    let norm = match next {
        "en" => "en",
        "auto" => "auto",
        _ => "ko",
    };
    let cur_eff = state.voice.peek_effective_lang(*state.lang.peek());
    if norm == cur_eff && state.voice.voice_lang.peek().as_str() == norm {
        return;
    }
    state.voice.voice_lang.set(norm.to_string());
    local_storage_set("tuner_voice_lang", norm);
    if *state.voice_open.peek() {
        bridge_flush_playback();
        state.voice.close_open_turns();
        let next_gen = state.voice.call_gen.peek().wrapping_add(1);
        state.voice.call_gen.set(next_gen);
        if let Some(old) = state.voice.ws_handle.write().take() {
            old.set_onopen(None);
            old.set_onmessage(None);
            old.set_onclose(None);
            let _ = old.close();
        }
        state.voice.set_status("voiceConnecting", "thinking");
        open_voice_ws_leg(state, next_gen, 0);
    }
}
