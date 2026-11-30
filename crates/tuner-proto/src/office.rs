//! # Multi-Profile Virtual Office Protocol Types (`tuner-proto/office.rs`)
//!
//! ## Overview
//! Shared serializable data structures for the Virtual Office subsystem: loopback IPC
//! descriptors, specialist bot specs, room metadata & message entries, active comm links,
//! per-desk topic seats, and the live office state snapshot.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-proto, #bot-spec, #room-ledger-dto, #desk-telemetry

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Loopback IPC descriptor stored at `<vault_dir>/office_ipc.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficeIpcDescriptor {
    /// Owning PID.
    pub pid: u32,
    /// HTTP port.
    pub port: u16,
    /// Hex shared token.
    pub token: String,
}

/// Persistent specification for an office bot employee.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficeBotSpec {
    /// Bot slug.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Role summary.
    pub role: String,
    /// Emoji avatar.
    pub avatar: String,
    /// Default CLI provider.
    pub provider: String,
    /// Default model ID.
    pub model: String,
    /// Default effort level.
    pub effort: Option<String>,
    /// Persona prompt.
    #[serde(default)]
    pub persona_prompt: String,
    /// `@mention` aliases.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Executive secretary flag.
    #[serde(default)]
    pub is_secretary: bool,
    /// RFC3339 creation time.
    pub created_at: String,
}

/// Single message entry in a Virtual Office room transcript.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomMessage {
    /// Monotonic sequence index.
    pub seq: usize,
    /// RFC3339 timestamp.
    pub timestamp: String,
    /// Sender role (`user`, `bot`, `system`).
    pub sender: String,
    /// Speaking bot ID.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bot_id: Option<String>,
    /// Speaking bot name.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bot_name: Option<String>,
    /// Speaking bot avatar.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bot_avatar: Option<String>,
    /// Markdown text.
    pub text: String,
    /// Mentioned bot IDs.
    #[serde(default)]
    pub mentioned_bots: Vec<String>,
    /// Owner mention flag.
    #[serde(default)]
    pub mentions_owner: bool,
    /// Success flag.
    pub is_success: bool,
    /// Preview file paths.
    #[serde(default)]
    pub files: Vec<String>,
}

/// Backwards-compatible alias for [`RoomMessage`].
pub type RoomMessageEntry = RoomMessage;

/// Persisted metadata for an office room (`<safe_key>.meta.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomMeta {
    /// Session storage key.
    pub session_key: String,
    /// Moderator bot ID.
    pub owner_bot_id: String,
    /// Participant IDs.
    pub participants: Vec<String>,
    /// Bot-only room flag.
    #[serde(default)]
    pub bot_only: bool,
    /// Owner attention flag.
    #[serde(default)]
    pub needs_owner_attention: bool,
    /// Archived flag.
    #[serde(default)]
    pub archived: bool,
    /// Consecutive bot-to-bot hop count.
    #[serde(default)]
    pub autonomous_hops: usize,
    /// Next unseen message index per bot.
    #[serde(default)]
    pub bot_cursors: HashMap<String, usize>,
    /// Provider session IDs per bot.
    #[serde(default)]
    pub bot_sessions: HashMap<String, HashMap<String, String>>,
}

impl RoomMeta {
    /// Creates default 1:1 metadata for `(owner, owner_bot_id)`.
    pub fn new_1on1(session_key: &str, owner_bot_id: &str) -> Self {
        Self {
            session_key: session_key.to_string(),
            owner_bot_id: owner_bot_id.to_string(),
            participants: vec!["owner".to_string(), owner_bot_id.to_string()],
            bot_only: false,
            needs_owner_attention: false,
            archived: false,
            autonomous_hops: 0,
            bot_cursors: HashMap::new(),
            bot_sessions: HashMap::new(),
        }
    }

    /// Creates multi-actor or bot-only room metadata.
    pub fn new_room(
        session_key: &str,
        owner_bot_id: &str,
        participants: Vec<String>,
        bot_only: bool,
    ) -> Self {
        Self {
            session_key: session_key.to_string(),
            owner_bot_id: owner_bot_id.to_string(),
            participants,
            bot_only,
            needs_owner_attention: false,
            archived: false,
            autonomous_hops: 0,
            bot_cursors: HashMap::new(),
            bot_sessions: HashMap::new(),
        }
    }
}

/// Real-time inter-profile communication link on the Virtual Office floor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveCommLink {
    /// Room storage key.
    pub session_key: String,
    /// Room title.
    pub topic_name: Option<String>,
    /// Caller actor ID.
    pub from_actor: String,
    /// Target bot ID.
    pub to_bot: String,
    /// Preview text.
    pub preview: String,
    /// In-flight flag.
    pub in_flight: bool,
    /// Epoch milliseconds.
    pub updated_at_ms: i64,
}

/// Active or attention-awaiting topic entry running under a Profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicSeatView {
    /// Session key.
    pub session_key: String,
    /// Topic title.
    pub title: String,
    /// Transport (`web` or `tg`).
    pub transport: String,
    /// CLI provider.
    pub provider: String,
    /// Model ID.
    pub model: String,
    /// Bot-only room flag.
    pub bot_only: bool,
    /// Activity preview.
    pub preview: String,
    /// Owner attention flag.
    pub needs_attention: bool,
}

/// Serialized live Profile status for `/dashboard/api/office/state`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeskStatusView {
    /// Bot specification.
    pub bot: OfficeBotSpec,
    /// Seated flag.
    pub seated: bool,
    /// Active topic count.
    pub active_count: usize,
    /// Active session keys.
    pub active_session_keys: Vec<String>,
    /// Active topic seats.
    pub seats: Vec<TopicSeatView>,
    /// Owner attention flag.
    pub needs_attention: bool,
    /// Attention session keys.
    pub attention_keys: Vec<String>,
    /// Latest preview text.
    pub latest_preview: Option<String>,
}

/// Full live Multi-Profile Office snapshot (`GET /dashboard/api/office/state`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficeStateSnapshot {
    /// Desk status entries.
    #[serde(default)]
    pub desks: Vec<DeskStatusView>,
    /// Active comm links.
    #[serde(default)]
    pub links: Vec<ActiveCommLink>,
    /// Room metadata map.
    #[serde(default)]
    pub rooms: HashMap<String, RoomMeta>,
}
