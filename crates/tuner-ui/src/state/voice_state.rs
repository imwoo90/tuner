//! # Reactive Voice Desk Stage Signals (`state/voice_state.rs`)
//!
//! ## Overview
//! Holds `Copy` reactive signals and caption/WebSocket send helpers for the Gemini Live Voice
//! Desk Stage (`turns`, `status_key`, `vol_pct`, `voice_lang`, `mic_mode`, sub-topic deck maps,
//! peek sheet state, and active `WebSocket`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-state, #voice-signals, #voice-transcript

use crate::api::ActiveAskDto;
use crate::i18n::Lang;
use crate::utils::dom::{local_storage_get, scroll_element_to_bottom};
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use std::collections::{HashMap, HashSet};
use tuner_proto::dto::ChatMessageDto;

pub use crate::state::voice_events::{
    forward_web_event_to_voice, install_voice_js_bridge, refresh_voice_peek,
};

const VOL_PRESETS: [u32; 4] = [60, 100, 135, 170];

/// Single live caption bubble inside `#voice-transcript`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceTurnItem {
    /// Role (`"user"`, `"bot"`, `"tool"`).
    pub role: String,
    /// Transcript text.
    pub text: String,
    /// Open streaming flag.
    pub open: bool,
}

/// Completed sub-topic result snippet cached for `#voice-topic-deck`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceResultEntry {
    /// Result snippet.
    pub text: String,
    /// Error flag.
    pub is_error: bool,
}

/// Reactive signal bundle for the Voice Desk Stage stored inside [`crate::state::AppState`].
#[derive(Clone, Copy)]
pub struct VoiceState {
    /// Status i18n key.
    pub status_key: Signal<&'static str>,
    /// Visual orb mode.
    pub status_mode: Signal<&'static str>,
    /// Subtitle override.
    pub subtitle_override: Signal<Option<String>>,
    /// Mic muted flag.
    pub muted: Signal<bool>,
    /// Text drawer open flag.
    pub kbd_open: Signal<bool>,
    /// Audio config open flag.
    pub cfg_open: Signal<bool>,
    /// PTT talking flag.
    pub ptt_talking: Signal<bool>,
    /// Speaker volume percent.
    pub vol_pct: Signal<u32>,
    /// Spoken language override.
    pub voice_lang: Signal<String>,
    /// Mic shield mode.
    pub mic_mode: Signal<String>,
    /// Transcript turns.
    pub turns: Signal<Vec<VoiceTurnItem>>,
    /// Touched session keys.
    pub touched_keys: Signal<HashSet<String>>,
    /// Live delta map.
    pub live_deltas: Signal<HashMap<String, String>>,
    /// Open ask map.
    pub open_asks: Signal<HashMap<String, ActiveAskDto>>,
    /// Recent results map.
    pub recent_results: Signal<HashMap<String, VoiceResultEntry>>,
    /// Peek session key.
    pub peek_session_key: Signal<String>,
    /// Peek loading flag.
    pub peek_loading: Signal<bool>,
    /// Peek messages.
    pub peek_messages: Signal<Vec<ChatMessageDto>>,
    /// Peek live stream.
    pub peek_live_stream: Signal<String>,
    /// Active voice WS handle.
    pub ws_handle: Signal<Option<web_sys::WebSocket>>,
    /// Monotonic call generation.
    pub call_gen: Signal<u64>,
}

fn load_initial_vol() -> u32 {
    let raw = local_storage_get("tuner_voice_vol")
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(100);
    if raw <= 0 {
        return 100;
    }
    VOL_PRESETS
        .into_iter()
        .min_by_key(|&p| (p as i32 - raw).abs())
        .unwrap_or(100)
}

fn load_initial_mic_mode() -> String {
    match local_storage_get("tuner_voice_mic_mode").as_deref() {
        Some("strict") => "strict".to_string(),
        Some("ptt") => "ptt".to_string(),
        _ => "near".to_string(),
    }
}

fn load_initial_voice_lang() -> String {
    match local_storage_get("tuner_voice_lang").as_deref() {
        Some("ko") => "ko".to_string(),
        Some("en") => "en".to_string(),
        Some("auto") => "auto".to_string(),
        _ => String::new(),
    }
}

impl VoiceState {
    /// Initializes reactive [`VoiceState`] signals with persisted preferences.
    pub fn use_init() -> Self {
        Self {
            status_key: use_signal(|| "voiceListening"),
            status_mode: use_signal(|| "listening"),
            subtitle_override: use_signal(|| None),
            muted: use_signal(|| false),
            kbd_open: use_signal(|| false),
            cfg_open: use_signal(|| false),
            ptt_talking: use_signal(|| false),
            vol_pct: use_signal(load_initial_vol),
            voice_lang: use_signal(load_initial_voice_lang),
            mic_mode: use_signal(load_initial_mic_mode),
            turns: use_signal(Vec::new),
            touched_keys: use_signal(HashSet::new),
            live_deltas: use_signal(HashMap::new),
            open_asks: use_signal(HashMap::new),
            recent_results: use_signal(HashMap::new),
            peek_session_key: use_signal(String::new),
            peek_loading: use_signal(|| false),
            peek_messages: use_signal(Vec::new),
            peek_live_stream: use_signal(String::new),
            ws_handle: use_signal(|| None),
            call_gen: use_signal(|| 0),
        }
    }

    /// Resolves effective spoken language (`"ko"`, `"en"`, or `"auto"`).
    pub fn effective_lang(&self, ui_lang: Lang) -> &'static str {
        match self.voice_lang.read().as_str() {
            "ko" => "ko",
            "en" => "en",
            "auto" => "auto",
            _ => ui_lang.code(),
        }
    }

    /// Resolves effective spoken language without subscribing the current reactive scope.
    pub fn peek_effective_lang(&self, ui_lang: Lang) -> &'static str {
        match self.voice_lang.peek().as_str() {
            "ko" => "ko",
            "en" => "en",
            "auto" => "auto",
            _ => ui_lang.code(),
        }
    }

    /// Returns the `(i18n_key, orb_mode)` pair when the assistant is idle.
    pub fn idle_state_pair(&self) -> (&'static str, &'static str) {
        if *self.mic_mode.peek() == "ptt" {
            if *self.ptt_talking.peek() {
                ("voiceListening", "listening")
            } else {
                ("voicePttReadyBadge", "muted")
            }
        } else if *self.muted.peek() {
            ("voiceMuted", "muted")
        } else {
            ("voiceListening", "listening")
        }
    }

    /// Applies `(status_key, status_mode)` to the reactive signals.
    pub fn set_status(&mut self, key: &'static str, mode: &'static str) {
        self.status_key.set(key);
        self.status_mode.set(mode);
    }

    /// Marks all existing caption turns as closed (`open = false`).
    pub fn close_open_turns(&mut self) {
        for item in self.turns.write().iter_mut() {
            item.open = false;
        }
    }

    /// Appends or merges a caption chunk into `#voice-transcript` and scrolls down.
    pub fn append_caption(&mut self, role: &str, text: &str, replace_if_new: bool) {
        if text.trim().is_empty() {
            return;
        }
        if role == "tool" {
            self.close_open_turns();
            self.turns.write().push(VoiceTurnItem {
                role: "tool".to_string(),
                text: text.trim().to_string(),
                open: false,
            });
        } else {
            let mut list = self.turns.write();
            let can_merge = !replace_if_new
                && list.last().is_some_and(|last| last.role == role && last.open);
            if can_merge {
                if let Some(last) = list.last_mut() {
                    last.text.push_str(text);
                }
            } else {
                for item in list.iter_mut() {
                    item.open = false;
                }
                list.push(VoiceTurnItem {
                    role: role.to_string(),
                    text: text.to_string(),
                    open: !replace_if_new,
                });
            }
            if role == "bot"
                && let Some(last) = list.last()
            {
                self.subtitle_override.set(Some(last.text.trim().to_string()));
            }
        }
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(16).await;
            scroll_element_to_bottom("voice-transcript");
        });
    }

    /// Sends a serialized JSON frame over the active `/dashboard/api/voice/ws` socket.
    pub fn send_ws_json(&self, payload: &serde_json::Value) -> bool {
        let Some(sock) = self.ws_handle.peek().clone() else {
            return false;
        };
        if sock.ready_state() != web_sys::WebSocket::OPEN {
            return false;
        }
        sock.send_with_str(&payload.to_string()).is_ok()
    }

    /// Sends a silent text prompt over the active voice WebSocket.
    pub fn send_quick_text(&mut self, raw: &str) -> bool {
        let clean = raw.trim();
        if clean.is_empty() {
            return false;
        }
        let payload = serde_json::json!({ "type": "text", "text": clean });
        if !self.send_ws_json(&payload) {
            return false;
        }
        self.close_open_turns();
        self.append_caption("user", clean, true);
        self.set_status("voiceThinking", "thinking");
        true
    }
}
