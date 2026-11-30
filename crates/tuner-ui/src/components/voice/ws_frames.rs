//! # Voice WebSocket Frame Handlers (`components/voice/ws_frames.rs`)
//!
//! ## Overview
//! Decodes incoming JSON frames (`ready`, `interrupted`, `audio`, `user_transcript`,
//! `bot_transcript`, `tool_call`, `focus_topic`, `turn_complete`, `error`) from
//! `/dashboard/api/voice/ws` and routes audio/status updates to `VoiceState`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-ws-frames, #gemini-live-frames, #voice-audio-dispatch

use crate::components::voice::bridge::{
    bridge_enqueue_pcm24, bridge_flush_playback, bridge_is_playing,
};
use crate::components::voice::ws_client::focus_voice_topic_in_dashboard;
use crate::state::AppState;
use dioxus::prelude::*;

fn handle_audio_chunk(state: AppState, my_gen: u64, b64: &str) {
    if b64.is_empty() {
        return;
    }
    let mut st_start = state;
    let mut st_drain = state;
    bridge_enqueue_pcm24(
        b64,
        move || {
            if *st_start.voice_open.peek() && *st_start.voice.call_gen.peek() == my_gen {
                st_start.voice.set_status("voiceSpeaking", "speaking");
            }
        },
        move || {
            if *st_drain.voice_open.peek()
                && *st_drain.voice.call_gen.peek() == my_gen
                && !bridge_is_playing()
            {
                let (k, m) = st_drain.voice.idle_state_pair();
                st_drain.voice.set_status(k, m);
            }
        },
    );
}

fn settle_idle_if_quiet(mut state: AppState, flush: bool) {
    if flush {
        bridge_flush_playback();
    }
    state.voice.close_open_turns();
    if flush || !bridge_is_playing() {
        let (st_key, st_mode) = state.voice.idle_state_pair();
        state.voice.set_status(st_key, st_mode);
    }
}

fn handle_transcript_or_tool_frame(mut state: AppState, kind: &str, msg: &serde_json::Value) {
    let str_field = |k: &str| msg.get(k).and_then(|v| v.as_str());
    match kind {
        "user_transcript" => {
            if let Some(txt) = str_field("text") {
                state.voice.append_caption("user", txt, false);
            }
        }
        "bot_transcript" => {
            if let Some(txt) = str_field("text") {
                state.voice.append_caption("bot", txt, false);
            }
        }
        "tool_call" => {
            if let Some(name) = str_field("name") {
                state.voice.set_status("voiceThinking", "thinking");
                state.voice.append_caption("tool", name, true);
            }
        }
        "focus_topic" => {
            if let Some(sk) = str_field("session_key").filter(|s| !s.is_empty()) {
                state.voice.touched_keys.write().insert(sk.to_string());
                focus_voice_topic_in_dashboard(state, sk.to_string());
            }
        }
        "error" => {
            let err = str_field("error").unwrap_or("Voice error");
            state.voice.append_caption("tool", &format!("⚠️ {err}"), true);
        }
        _ => {}
    }
}

/// Processes a single JSON text frame received from `/dashboard/api/voice/ws`.
pub fn handle_voice_ws_frame(mut state: AppState, my_gen: u64, raw: &str) {
    if !*state.voice_open.peek() || *state.voice.call_gen.peek() != my_gen {
        return;
    }
    let Ok(msg) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    let kind = msg.get("type").and_then(|v| v.as_str()).unwrap_or_default();
    match kind {
        "ready" => {
            let (st_key, st_mode) = state.voice.idle_state_pair();
            state.voice.set_status(st_key, st_mode);
            if state.voice.turns.peek().is_empty() {
                state.voice.subtitle_override.set(None);
            }
        }
        "interrupted" => settle_idle_if_quiet(state, true),
        "turn_complete" => settle_idle_if_quiet(state, false),
        "audio" => {
            if let Some(b64) = msg.get("data").and_then(|v| v.as_str()) {
                handle_audio_chunk(state, my_gen, b64);
            }
        }
        other => handle_transcript_or_tool_frame(state, other, &msg),
    }
}
