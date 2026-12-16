//! # Shared Dashboard REST API DTOs (`tuner-proto/dto.rs`)
//!
//! ## Overview
//! Defines `Serialize` + `Deserialize` Data Transfer Objects for `/dashboard/api/*`,
//! shared identically between the native daemon and WASM Web Dashboard client.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #dashboard-dto, #rest-contract, #ask-question-data, #session-summary

use serde::{Deserialize, Serialize};

/// Interactive multiple-choice question specification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskQuestionData {
    /// Question prompt.
    pub question: String,
    /// Answer options.
    pub options: Vec<String>,
    /// Multi-select flag.
    pub is_multi_select: bool,
}

/// Response payload from `GET /dashboard/api/auth/me`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthMeResponse {
    /// Authenticated flag.
    pub authenticated: bool,
    /// CSRF token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csrf_token: Option<String>,
    /// Owner PIN configured flag.
    #[serde(default)]
    pub has_pin: bool,
    /// Active profile slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Active language code.
    #[serde(default)]
    pub language: String,
    /// Telegram connected flag.
    #[serde(default)]
    pub telegram_connected: bool,
    /// Telegram bot username.
    #[serde(default)]
    pub bot_username: Option<String>,
    /// Default CLI provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    /// Default model ID.
    #[serde(default)]
    pub default_model: Option<String>,
    /// Default reasoning effort level.
    #[serde(default)]
    pub default_effort: Option<String>,
    /// First-run onboarding needed flag.
    #[serde(default)]
    pub needs_onboarding: bool,
    /// Authenticated provider IDs.
    #[serde(default)]
    pub ready_providers: Vec<String>,
}

/// Session summary returned by `/dashboard/api/sessions`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummaryDto {
    /// Composite storage key.
    pub session_key: String,
    /// Transport (`tg` or `web`).
    pub transport: String,
    /// Chat ID.
    #[serde(default)]
    pub chat_id: i64,
    /// Topic ID.
    #[serde(default)]
    pub topic_id: Option<i64>,
    /// Topic title.
    #[serde(default)]
    pub topic_name: Option<String>,
    /// Effective CLI provider.
    pub provider: String,
    /// Effective model ID.
    pub model: String,
    /// Reasoning effort level.
    #[serde(default)]
    pub effort: Option<String>,
    /// Provider session ID.
    #[serde(default)]
    pub session_id: String,
    /// Turn count.
    #[serde(default)]
    pub message_count: i64,
    /// Pending attachment paths.
    #[serde(default)]
    pub pending_attachments: Vec<String>,
    /// Last active RFC3339 time.
    #[serde(default)]
    pub last_active: String,
    /// Busy flag.
    #[serde(default)]
    pub busy: bool,
    /// Asking flag.
    #[serde(default)]
    pub asking: bool,
    /// Pinned flag.
    #[serde(default)]
    pub pinned: bool,
    /// Moderator bot ID.
    #[serde(default)]
    pub owner_bot_id: String,
    /// Room participants.
    #[serde(default)]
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
}

/// Unified chat transcript message entry (`GET /dashboard/api/sessions/history`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessageDto {
    /// Sequence index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<usize>,
    /// Provider session ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// RFC3339 timestamp.
    pub timestamp: String,
    /// Sender role.
    pub sender: String,
    /// Speaking bot ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<String>,
    /// Speaking bot name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_name: Option<String>,
    /// Speaking bot avatar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_avatar: Option<String>,
    /// Raw Markdown text.
    pub text: String,
    /// Success flag.
    #[serde(default)]
    pub is_success: bool,
    /// Optional error detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Mentioned bot IDs.
    #[serde(default)]
    pub mentioned_bots: Vec<String>,
    /// Owner mention flag.
    #[serde(default)]
    pub mentions_owner: bool,
    /// Preview file paths.
    #[serde(default)]
    pub files: Vec<String>,
}

/// Cron job entry (`GET /dashboard/api/cron`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CronJobDto {
    /// Job ID.
    pub id: String,
    /// Schedule title.
    pub title: String,
    /// Cron expression.
    pub schedule: String,
    /// IANA timezone.
    pub timezone: String,
    /// Enabled flag.
    pub enabled: bool,
    /// Last run timestamp.
    #[serde(default)]
    pub last_run_at: Option<String>,
    /// Last run status.
    #[serde(default)]
    pub last_run_status: Option<String>,
    /// Next formatted run time.
    #[serde(default)]
    pub next_run: Option<String>,
    /// Provider override.
    #[serde(default)]
    pub provider: Option<String>,
    /// Model override.
    #[serde(default)]
    pub model: Option<String>,
}

/// Masked credential entry (`/dashboard/api/vault/entries`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntryDto {
    /// Site key.
    pub site_key: String,
    /// Service title.
    pub title: String,
    /// Login URL.
    #[serde(default)]
    pub url: String,
    /// Masked username.
    #[serde(default)]
    pub masked_username: String,
    /// Password stored flag.
    #[serde(default)]
    pub has_password: bool,
    /// Updated Unix seconds.
    #[serde(default)]
    pub updated_at_secs: u64,
}

/// Discovered model and reasoning efforts (`GET /dashboard/api/models`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelOptionDto {
    /// Model ID.
    pub model: String,
    /// Effort tiers.
    #[serde(default)]
    pub efforts: Vec<String>,
    /// Per-model default effort tier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
}

/// Slash command catalog item (`GET /dashboard/api/models`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlashCommandDto {
    /// Command name.
    pub command: String,
    /// Description.
    pub description: String,
    /// Category (`builtin` or `workflow`).
    pub kind: String,
}

/// Background CLI installer state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallJobDto {
    /// Running flag.
    pub running: bool,
    /// Exit code.
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// Rolling log tail.
    #[serde(default)]
    pub log_tail: String,
}

/// Active interactive OAuth handshake view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthLoginDto {
    /// Provider ID.
    pub provider: String,
    /// External OAuth URL.
    pub oauth_url: String,
    /// Web-in-Web OAuth URL.
    pub web_in_web_url: String,
    /// Code paste expected flag.
    #[serde(default)]
    pub expects_code: bool,
}

/// Provider onboarding & readiness card (`GET /dashboard/api/providers/status`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCardDto {
    /// Provider ID.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Installed flag.
    pub installed: bool,
    /// Authenticated flag.
    pub authenticated: bool,
    /// CLI version.
    #[serde(default)]
    pub version: Option<String>,
    /// Executable path.
    #[serde(default)]
    pub binary_path: Option<String>,
    /// Auth detail summary.
    #[serde(default)]
    pub auth_detail: String,
    /// Installer job state.
    #[serde(default)]
    pub install_job: Option<InstallJobDto>,
    /// Active OAuth state.
    #[serde(default)]
    pub oauth_login: Option<OAuthLoginDto>,
}
