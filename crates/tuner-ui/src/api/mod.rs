//! # Typed HTTP & WebSocket API Client (`api/mod.rs`)
//!
//! ## Overview
//! Defines typed response envelopes for `/dashboard/api/*` endpoints alongside the CSRF-aware
//! `fetch` wrapper (`http.rs`) and auto-reconnecting `WebEvent` WebSocket stream (`ws.rs`).
//!
//! ## Submodules
//! - [`http`] (`http.rs`): `fetch_with_request` HTTP client, multipart uploader, and JS bridges.
//! - [`inspector_dto`] (`inspector_dto.rs`): Subagent tree, usage quota, cron, and vault REST DTOs.
//! - [`ops_dto`] (`ops_dto.rs`): Onboarding, Telegram, HITL, and Voice REST DTOs.
//! - [`ws`] (`ws.rs`): Auto-reconnecting `/dashboard/api/ws` client deserializing `WebEvent`.
//!
//! ## Search Tags
//! #api-client, #rest-dto, #csrf-fetch, #websocket-stream

pub mod http;
pub mod inspector_dto;
pub mod ops_dto;
pub mod ws;

pub use inspector_dto::*;
pub use ops_dto::*;

use serde::{Deserialize, Deserializer, Serialize};
use tuner_proto::dto::{
    AskQuestionData, ChatMessageDto, ModelOptionDto, SessionSummaryDto, SlashCommandDto,
};

/// Deserializes `null` or missing JSON fields into `T::default()`.
pub fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Raw HTTP response outcome returned by [`http::api_fetch`].
#[derive(Clone, Debug)]
pub struct RawApiResponse {
    /// HTTP status code (`200`, `401`, `403`, `429`, etc.).
    pub status: u16,
    /// Raw UTF-8 response body text.
    pub body: String,
}

impl RawApiResponse {
    /// Returns `true` for `2xx` HTTP status codes.
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Parses the response body into `T` via `serde_json`.
    pub fn json<T: for<'de> Deserialize<'de>>(&self) -> Option<T> {
        serde_json::from_str(&self.body).ok()
    }

    /// Extracts an `"error"` string message from JSON error payloads if present.
    pub fn error_message(&self) -> Option<String> {
        let val: serde_json::Value = serde_json::from_str(&self.body).ok()?;
        val.get("error")?.as_str().map(str::to_string)
    }
}

/// Warm pool counts included in `GET /dashboard/api/sessions`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarmPoolCountsDto {
    /// Active Antigravity warm sessions.
    #[serde(default)]
    pub agy: usize,
    /// Active Claude warm sessions.
    #[serde(default)]
    pub claude: usize,
    /// Active Codex warm sessions.
    #[serde(default)]
    pub codex: usize,
    /// Combined active warm sessions.
    #[serde(default)]
    pub total_active: usize,
}

/// Response payload for `GET /dashboard/api/sessions`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SessionsListResponse {
    /// Ordered session summaries.
    #[serde(default)]
    pub sessions: Vec<SessionSummaryDto>,
    /// Warm pool counters.
    #[serde(default)]
    pub warm_pools: WarmPoolCountsDto,
}

/// Active interactive `AskQuestion` card state attached to a session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveAskDto {
    /// Session storage key.
    pub session_key: String,
    /// Provider session ID.
    #[serde(default)]
    pub session_id: String,
    /// Provider name.
    #[serde(default)]
    pub provider: String,
    /// Question items.
    #[serde(default)]
    pub questions: Vec<AskQuestionData>,
    /// Zero-based index of the active question.
    #[serde(default)]
    pub current_index: usize,
    /// Collected prior answers.
    #[serde(default)]
    pub answers: Vec<String>,
}

/// Response payload for `GET /dashboard/api/sessions/history`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SessionHistoryResponse {
    /// Updated session metadata.
    #[serde(default)]
    pub session: Option<SessionSummaryDto>,
    /// Chronological chat messages.
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub messages: Vec<ChatMessageDto>,
    /// Active live streaming markdown buffer.
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub live_stream: String,
    /// Active `AskQuestion` state if open.
    #[serde(default)]
    pub active_ask: Option<ActiveAskDto>,
}

/// Response payload for `GET /dashboard/api/models`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ModelsCatalogResponse {
    /// Available models for the provider.
    #[serde(default)]
    pub models: Vec<ModelOptionDto>,
    /// Slash commands for the provider.
    #[serde(default)]
    pub commands: Vec<SlashCommandDto>,
}

/// Active HITL remote browser entry in `GET /dashboard/api/hitl`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitlSessionItemDto {
    /// One-time auth proxy token.
    #[serde(default)]
    pub token: String,
    /// Target site key.
    #[serde(default)]
    pub site_key: String,
    /// Remaining session TTL in seconds.
    #[serde(default)]
    pub remaining_secs: u64,
    /// Relative same-origin viewer path (`/auth/<token>`).
    #[serde(default)]
    pub viewer_path: String,
    /// Optional initial URL.
    #[serde(default)]
    pub url: String,
}

/// Response payload for `GET /dashboard/api/hitl`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct HitlStatusResponse {
    /// Whether at least one HITL session is active.
    #[serde(default)]
    pub active: bool,
    /// Active HITL session items.
    #[serde(default)]
    pub sessions: Vec<HitlSessionItemDto>,
}

/// File preview metadata and text returned by `GET /dashboard/api/file`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct FilePreviewDto {
    /// Canonical absolute path.
    #[serde(default)]
    pub path: String,
    /// Base filename.
    #[serde(default)]
    pub filename: String,
    /// Detected language (`markdown`, `rust`, `image`, `pdf`, etc.).
    #[serde(default)]
    pub language: String,
    /// Byte length.
    #[serde(default)]
    pub size_bytes: usize,
    /// Binary flag.
    #[serde(default)]
    pub is_binary: bool,
    /// Truncated at 512KB flag.
    #[serde(default)]
    pub truncated: bool,
    /// UTF-8 text content for non-binary files.
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub content: String,
}

/// Response payload for `POST /dashboard/api/sessions/upload`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct UploadFileResponse {
    /// Relative uploaded path.
    #[serde(default)]
    pub path: String,
    /// Updated pending attachment list.
    #[serde(default)]
    pub pending_attachments: Vec<String>,
}
