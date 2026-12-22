//! # Reactive Global Application State (`state/mod.rs`)
//!
//! ## Overview
//! Centralizes Dashboard reactive signals inside `AppState` (`Copy`) for leaf Dioxus components.
//!
//! ## Submodules
//! - [`actions`] (`actions.rs`): Session selection, history, and model/office refresh.
//! - [`boot`] (`boot.rs`): Initial `/auth/me`, viewport/postMessage listeners, and boot.
//! - [`chat_actions`] (`chat_actions.rs`): Ask, uploads, HITL, theme toggles.
//! - [`send_actions`] (`send_actions.rs`): Send lock, optimistic UI, Draft creation.
//! - [`session_ops`] (`session_ops.rs`): Session patch, delete, prune, and preview.
//! - [`slash_ops`] (`slash_ops.rs`): Composer config updates and built-in slash runner.
//! - [`studio_state`] (`studio_state.rs`): Studio draft memos and iframe bridge.
//! - [`studio_sync`] (`studio_sync.rs`): Studio artifact discovery and session auto-sync.
//! - [`voice_events`] (`voice_events.rs`): Voice Stage forwarding and `window.__tunerVoice`.
//! - [`voice_state`] (`voice_state.rs`): Gemini Live Voice Desk signals.
//! - [`ws_dispatch`] (`ws_dispatch.rs`): Real-time `WebEvent` dispatcher.
//! - [`ws_office`] (`ws_office.rs`): Session and Virtual Office WS handlers.
//!
//! ## Search Tags
//! #app-state, #dioxus-signals, #reactive-store, #draft-first

pub mod actions;
pub mod boot;
pub mod chat_actions;
pub mod send_actions;
pub mod session_ops;
pub mod slash_ops;
pub mod studio_state;
pub mod studio_sync;
pub mod voice_events;
pub mod voice_state;
pub mod ws_dispatch;
pub mod ws_office;

use crate::api::{ActiveAskDto, FilePreviewDto, HitlSessionItemDto};
use crate::i18n::{Lang, detect_initial_lang};
use crate::state::studio_state::StudioState;
use crate::state::voice_state::VoiceState;
use crate::utils::dom::{effective_is_dark_theme, is_compact_mobile_viewport};
use dioxus::prelude::*;
use std::collections::{BTreeMap, HashMap};
use tuner_proto::dto::{
    AuthMeResponse, ChatMessageDto, ModelOptionDto, SessionSummaryDto, SlashCommandDto,
};
use tuner_proto::office::{OfficeBotSpec, OfficeStateSnapshot};

/// Live streaming preview entry for a Virtual Office bot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveBotStream {
    /// Bot ID.
    pub bot_id: String,
    /// Display name.
    pub name: String,
    /// Emoji avatar.
    pub avatar: String,
    /// Markdown preview text.
    pub text: String,
}

/// Draft configuration held when `active_session_key` is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftConfig {
    /// CLI provider.
    pub provider: String,
    /// Model ID.
    pub model: String,
    /// Reasoning effort.
    pub effort: String,
}

impl Default for DraftConfig {
    fn default() -> Self {
        Self {
            provider: "antigravity".to_string(),
            model: String::new(),
            effort: String::new(),
        }
    }
}

/// Global `Copy` signal store provided via `use_context_provider`.
#[derive(Clone, Copy)]
pub struct AppState {
    /// `/auth/me` snapshot.
    pub auth_me: Signal<AuthMeResponse>,
    /// CSRF token.
    pub csrf_token: Signal<String>,
    /// WebSocket connected flag.
    pub ws_online: Signal<bool>,
    /// Selected profile filter.
    pub active_profile: Signal<String>,
    /// Virtual Office snapshot.
    pub office_state: Signal<OfficeStateSnapshot>,
    /// Transport tab (`web` or `tg`).
    pub transport_tab: Signal<String>,
    /// Telegram connected flag.
    pub telegram_connected: Signal<bool>,
    /// Telegram bot username.
    pub telegram_bot_username: Signal<String>,
    /// Persisted sessions.
    pub sessions: Signal<Vec<SessionSummaryDto>>,
    /// Active warm pool count.
    pub warm_pool_active: Signal<usize>,
    /// Selected session key (`""` = Draft).
    pub active_session_key: Signal<String>,
    /// Archive drawer open flag.
    pub show_archived: Signal<bool>,
    /// Session search query.
    pub search_query: Signal<String>,
    /// Inline-renaming session key.
    pub renaming_key: Signal<String>,
    /// Confirm-delete Telegram key.
    pub confirming_delete_key: Signal<String>,
    /// Prune toast message.
    pub prune_toast: Signal<Option<String>>,
    /// Active session transcript.
    pub messages: Signal<Vec<ChatMessageDto>>,
    /// Single-agent stream text.
    pub live_stream_text: Signal<String>,
    /// Multi-bot stream map.
    pub live_bot_streams: Signal<BTreeMap<String, LiveBotStream>>,
    /// Active `AskQuestion` state.
    pub ask_state: Signal<Option<ActiveAskDto>>,
    /// Pending attachments.
    pub pending_attachments: Signal<Vec<String>>,
    /// Active uploads.
    pub uploading_attachments: Signal<usize>,
    /// Composer text.
    pub composer_text: Signal<String>,
    /// Send lock.
    pub is_sending: Signal<bool>,
    /// Composer error.
    pub composer_error: Signal<Option<String>>,
    /// Optimistic echoes.
    pub pending_user_echoes: Signal<Vec<String>>,
    /// Inline TG topic form.
    pub tg_topic_creating: Signal<bool>,
    /// Model catalogs by provider.
    pub models_by_provider: Signal<HashMap<String, Vec<ModelOptionDto>>>,
    /// Slash catalogs by provider.
    pub slash_commands: Signal<HashMap<String, Vec<SlashCommandDto>>>,
    /// Ready provider IDs.
    pub ready_providers: Signal<Vec<String>>,
    /// Draft config.
    pub draft: Signal<DraftConfig>,
    /// Mobile sidebar open flag.
    pub sidebar_open: Signal<bool>,
    /// Profile switcher dropdown open flag.
    pub profile_menu_open: Signal<bool>,
    /// Profile switcher inline creation form flag.
    pub profile_creating: Signal<bool>,
    /// Inspector open flag.
    pub inspector_open: Signal<bool>,
    /// Mobile Inspector open flag.
    pub inspector_mobile_open: Signal<bool>,
    /// Active Inspector tab.
    pub inspector_tab: Signal<String>,
    /// Inspector refresh counter.
    pub inspector_refresh_seq: Signal<u64>,
    /// Provider setup / OAuth / Telegram refresh counter.
    pub provider_setup_seq: Signal<u64>,
    /// Preview file path.
    pub preview_path: Signal<String>,
    /// Loaded preview result.
    pub preview_data: Signal<Option<Result<FilePreviewDto, String>>>,
    /// Studio draft memos.
    pub studio: StudioState,
    /// HITL sessions.
    pub hitl_sessions: Signal<Vec<HitlSessionItemDto>>,
    /// Active browser token.
    pub active_browser_token: Signal<String>,
    /// Browser done notice.
    pub browser_done_site: Signal<Option<String>>,
    /// Browser launching flag.
    pub browser_launching: Signal<bool>,
    /// Browser launch error.
    pub browser_launch_error: Signal<String>,
    /// Office open flag.
    pub office_open: Signal<bool>,
    /// Voice open flag.
    pub voice_open: Signal<bool>,
    /// Voice state bundle.
    pub voice: VoiceState,
    /// Engine manager flag.
    pub engine_manager_open: Signal<bool>,
    /// Onboarding flag.
    pub needs_onboarding: Signal<bool>,
    /// UI language.
    pub lang: Signal<Lang>,
    /// Dark theme flag.
    pub is_dark: Signal<bool>,
    /// Mobile viewport flag.
    pub is_mobile_narrow: Signal<bool>,
}

fn sig<T: Default + 'static>() -> Signal<T> {
    use_signal(T::default)
}

fn s_str(val: &'static str) -> Signal<String> {
    use_signal(move || val.to_string())
}

impl AppState {
    /// Initializes all reactive signals with Draft-first defaults.
    pub fn use_init() -> Self {
        Self {
            auth_me: sig(), csrf_token: sig(), ws_online: sig(),
            active_profile: s_str("default"), office_state: sig(),
            transport_tab: s_str("web"), telegram_connected: use_signal(|| true),
            telegram_bot_username: sig(), sessions: sig(), warm_pool_active: sig(),
            active_session_key: sig(), show_archived: sig(), search_query: sig(),
            renaming_key: sig(), confirming_delete_key: sig(), prune_toast: sig(),
            messages: sig(), live_stream_text: sig(), live_bot_streams: sig(),
            ask_state: sig(), pending_attachments: sig(), uploading_attachments: sig(),
            composer_text: sig(),
            is_sending: sig(), composer_error: sig(), pending_user_echoes: sig(),
            tg_topic_creating: sig(),
            models_by_provider: sig(), slash_commands: sig(), ready_providers: sig(),
            draft: sig(), sidebar_open: sig(), profile_menu_open: sig(),
            profile_creating: sig(), inspector_open: sig(), inspector_mobile_open: sig(),
            inspector_tab: s_str("preview"), inspector_refresh_seq: sig(),
            provider_setup_seq: sig(), preview_path: sig(), preview_data: sig(),
            studio: StudioState::use_init(), hitl_sessions: sig(),
            active_browser_token: sig(), browser_done_site: sig(),
            browser_launching: sig(), browser_launch_error: sig(),
            office_open: sig(), voice_open: sig(), voice: VoiceState::use_init(),
            engine_manager_open: sig(), needs_onboarding: sig(),
            lang: use_signal(|| detect_initial_lang(None)),
            is_dark: use_signal(effective_is_dark_theme),
            is_mobile_narrow: use_signal(is_compact_mobile_viewport),
        }
    }

    /// Returns the currently selected [`SessionSummaryDto`] if not in Draft mode.
    pub fn active_session(&self) -> Option<SessionSummaryDto> {
        let key = self.active_session_key.read();
        if key.is_empty() {
            return None;
        }
        self.sessions.read().iter().find(|s| s.session_key == *key).cloned()
    }

    /// Returns the active session's provider or Draft provider.
    pub fn effective_provider(&self) -> String {
        if let Some(s) = self.active_session() && !s.provider.is_empty() {
            return s.provider;
        }
        let d = self.draft.read().provider.clone();
        if d.is_empty() { "antigravity".to_string() } else { d }
    }

    /// Returns all known [`OfficeBotSpec`] entries from the latest office state.
    pub fn office_bots(&self) -> Vec<OfficeBotSpec> {
        self.office_state.read().desks.iter().map(|d| d.bot.clone()).collect()
    }

    /// Finds a specific [`OfficeBotSpec`] by slug ID.
    pub fn find_bot(&self, bot_id: &str) -> Option<OfficeBotSpec> {
        self.office_state.read().desks.iter().find(|d| d.bot.id == bot_id).map(|d| d.bot.clone())
    }

    /// Resolves the owner bot ID for new Web draft sessions.
    pub fn draft_owner_bot_id(&self) -> String {
        let f = self.active_profile.read().clone();
        if f.is_empty() || f == "all" || f == "bot_only" { "default".to_string() } else { f }
    }

    /// Resolves the isolated profile ID used by Inspector Vault/Browser/Cron tabs.
    pub fn inspector_profile_id(&self) -> String {
        let f = self.active_profile.read().clone();
        if !f.is_empty() && f != "all" {
            return f;
        }
        if let Some(s) = self.active_session() && !s.owner_bot_id.is_empty() {
            return s.owner_bot_id;
        }
        "default".to_string()
    }

    /// Finds the preferred Telegram `chat_id` when auto-creating a Telegram topic from Draft mode.
    pub fn preferred_tg_chat_id(&self) -> Option<i64> {
        if let Some(s) = self.active_session() && s.transport == "tg" && s.chat_id != 0 {
            return Some(s.chat_id);
        }
        self.sessions
            .read()
            .iter()
            .find(|s| s.transport == "tg" && s.chat_id != 0 && s.topic_id.is_some())
            .map(|s| s.chat_id)
    }
}
