//! # Onboarding, Telegram, HITL & Voice REST DTOs (`api/ops_dto.rs`)
//!
//! ## Overview
//! Typed `Deserialize` response envelopes for `/dashboard/api/providers/*`,
//! `/dashboard/api/telegram/status`, `/dashboard/api/hitl/start`, and `/dashboard/api/voice/status`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #ops-dto, #providers-status, #telegram-status, #voice-status

use crate::api::HitlSessionItemDto;
use serde::{Deserialize, Serialize};
use tuner_proto::dto::{OAuthLoginDto, ProviderCardDto};

/// `GEMINI_API_KEY` readiness status nested inside [`ProvidersStatusResponse`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeminiApiStatusDto {
    /// Configured flag.
    #[serde(default)]
    pub configured: bool,
    /// Masked key preview.
    #[serde(default)]
    pub masked_key: Option<String>,
    /// Active AI Studio browser flag.
    #[serde(default)]
    pub browser_active: bool,
}

/// Response payload for `GET /dashboard/api/providers/status`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProvidersStatusResponse {
    /// Any provider ready flag.
    #[serde(default)]
    pub any_ready: bool,
    /// CLI provider cards.
    #[serde(default)]
    pub providers: Vec<ProviderCardDto>,
    /// Gemini API key status.
    #[serde(default)]
    pub gemini_api: GeminiApiStatusDto,
}

/// Response payload for `GET /dashboard/api/telegram/status`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct TelegramStatusDto {
    /// Connected flag.
    #[serde(default)]
    pub connected: bool,
    /// Bot username.
    #[serde(default)]
    pub bot_username: Option<String>,
}

/// Response payload for `POST /dashboard/api/providers/login/start`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProviderLoginStartResponse {
    /// Success flag.
    #[serde(default)]
    pub ok: bool,
    /// OAuth URL view.
    #[serde(default)]
    pub login: Option<OAuthLoginDto>,
    /// Embedded HITL browser session.
    #[serde(default)]
    pub hitl_session: Option<HitlSessionItemDto>,
}

/// Response payload for `POST /dashboard/api/providers/gemini/browser`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct GeminiBrowserStartResponse {
    /// Success flag.
    #[serde(default)]
    pub ok: bool,
    /// Embedded HITL browser session.
    #[serde(default)]
    pub hitl_session: Option<HitlSessionItemDto>,
}

/// Response payload for `POST /dashboard/api/hitl/start`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct HitlStartResponse {
    /// Success flag.
    #[serde(default)]
    pub ok: bool,
    /// Registered remote browser session.
    #[serde(default)]
    pub session: Option<HitlSessionItemDto>,
}

/// Response payload for `GET /dashboard/api/voice/status`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct VoiceStatusDto {
    /// Ready flag.
    #[serde(default)]
    pub ready: bool,
    /// Voice model ID.
    #[serde(default)]
    pub model: String,
    /// CSRF token.
    #[serde(default)]
    pub csrf_token: String,
}
