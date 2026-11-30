//! # Inspector Tree, Usage, Cron & Vault REST DTOs (`api/inspector_dto.rs`)
//!
//! ## Overview
//! Typed `Deserialize` response envelopes for `/dashboard/api/subagents`, `/dashboard/api/usage`,
//! `/dashboard/api/cron`, and `/dashboard/api/vault/entries`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #inspector-dto, #subagents-tree, #usage-telemetry, #cron-dto, #vault-dto

use crate::api::WarmPoolCountsDto;
use serde::Deserialize;
use tuner_proto::dto::{CronJobDto, VaultEntryDto};

/// Per-session active CLI PIDs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct SessionPidsDto {
    /// Antigravity PID.
    #[serde(default)]
    pub agy: Option<u32>,
    /// Claude PID.
    #[serde(default)]
    pub claude: Option<u32>,
    /// Codex PID.
    #[serde(default)]
    pub codex: Option<u32>,
}

/// Child subagent node.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct SubagentItemDto {
    /// Conversation ID.
    #[serde(default)]
    pub conversation_id: String,
    /// Subagent role.
    #[serde(default)]
    pub role: String,
    /// State label.
    #[serde(default)]
    pub state: String,
}

/// Native Swarm member entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct SwarmMemberDto {
    /// Roster name.
    #[serde(default)]
    pub name: String,
    /// Model ID.
    #[serde(default)]
    pub model: String,
    /// Member state.
    #[serde(default)]
    pub state: String,
}

/// Background shell task log tail.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct TaskLogDto {
    /// Task ID.
    #[serde(default)]
    pub task_id: String,
    /// Log tail.
    #[serde(default)]
    pub tail: String,
}

/// Latest transcript step summary.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct LatestStepDto {
    /// Step number.
    #[serde(default)]
    pub step_index: Option<u64>,
    /// Step kind.
    #[serde(default)]
    pub r#type: String,
    /// Step status.
    #[serde(default)]
    pub status: String,
    /// Tool names.
    #[serde(default)]
    pub tools: Vec<String>,
}

/// Conversation node in `/dashboard/api/subagents`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct AgentTreeNodeDto {
    /// Conversation ID.
    #[serde(default)]
    pub conversation_id: String,
    /// Root flag.
    #[serde(default)]
    pub is_root: bool,
    /// Node label.
    #[serde(default)]
    pub label: Option<String>,
    /// Subagents.
    #[serde(default)]
    pub subagents: Vec<SubagentItemDto>,
    /// Swarm members.
    #[serde(default)]
    pub swarm_members: Vec<SwarmMemberDto>,
    /// Task logs.
    #[serde(default)]
    pub tasks: Vec<TaskLogDto>,
    /// Latest step.
    #[serde(default)]
    pub latest_step: Option<LatestStepDto>,
}

/// Response payload for `GET /dashboard/api/subagents`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SubagentsResponse {
    /// Warm pools.
    #[serde(default)]
    pub warm_pools: WarmPoolCountsDto,
    /// Session PIDs.
    #[serde(default)]
    pub session_pids: Option<SessionPidsDto>,
    /// Tree nodes.
    #[serde(default)]
    pub nodes: Vec<AgentTreeNodeDto>,
}

/// Rate-limit window (`five_hour` or `weekly`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct QuotaWindowDto {
    /// Percentage (`0.0..=100.0`).
    #[serde(default)]
    pub pct: f64,
    /// Reset detail.
    #[serde(default)]
    pub detail: String,
}

/// Paired 5-hour and weekly quota windows.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct QuotaGroupDto {
    /// 5-hour window.
    #[serde(default)]
    pub five_hour: Option<QuotaWindowDto>,
    /// Weekly window.
    #[serde(default)]
    pub weekly: Option<QuotaWindowDto>,
}

/// Antigravity quota block.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct AgyUsageDto {
    /// Account label.
    #[serde(default)]
    pub account: Option<String>,
    /// Error text.
    #[serde(default)]
    pub error: Option<String>,
    /// Gemini group.
    #[serde(default)]
    pub gemini: Option<QuotaGroupDto>,
    /// Claude/GPT group.
    #[serde(default)]
    pub claude: Option<QuotaGroupDto>,
}

/// Claude Code quota & token block.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ClaudeUsageDto {
    /// Auth label.
    #[serde(default)]
    pub auth_label: String,
    /// Turn count.
    #[serde(default)]
    pub turns: u64,
    /// Input tokens.
    #[serde(default)]
    pub input_tokens: u64,
    /// Output tokens.
    #[serde(default)]
    pub output_tokens: u64,
    /// Quota group.
    #[serde(default)]
    pub quota: Option<QuotaGroupDto>,
}

/// OpenAI Codex quota & token block.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CodexUsageDto {
    /// Auth label.
    #[serde(default)]
    pub auth_label: String,
    /// Total tokens.
    #[serde(default)]
    pub total_tokens: u64,
    /// Context window.
    #[serde(default)]
    pub context_window: u64,
    /// Quota group.
    #[serde(default)]
    pub quota: Option<QuotaGroupDto>,
}

/// Response payload for `GET /dashboard/api/usage`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct UsageResponse {
    /// Antigravity telemetry.
    #[serde(default)]
    pub antigravity: Option<AgyUsageDto>,
    /// Claude telemetry.
    #[serde(default)]
    pub claude: Option<ClaudeUsageDto>,
    /// Codex telemetry.
    #[serde(default)]
    pub codex: Option<CodexUsageDto>,
}

/// Response payload for `GET /dashboard/api/cron`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct CronListResponse {
    /// Profile slug.
    #[serde(default)]
    pub profile: String,
    /// Cron jobs.
    #[serde(default)]
    pub jobs: Vec<CronJobDto>,
}

/// Response payload for `/dashboard/api/vault/entries`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct VaultListResponse {
    /// Profile slug.
    #[serde(default)]
    pub profile: String,
    /// Masked entries.
    #[serde(default)]
    pub entries: Vec<VaultEntryDto>,
}
