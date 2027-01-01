//! # Antigravity Error Message Templates (`error_messages.rs`)
//!
//! ## Overview
//! Centralizes user-facing diagnostic headers and actionable recovery suggestions used by
//! [`super::error_parser`] for Antigravity CLI runtime, API quota, and permission failures.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #error-messages, #error-parser, #diagnostics

pub(crate) const ERR_RATE_LIMIT: &str = "❌ [tuner] Model API rate limit or quota exceeded.";
pub(crate) const ERR_RATE_LIMIT_PREFIX: &str = "❌ [tuner] Model API rate limit or quota exceeded (model: ";
pub(crate) const ERR_CONTEXT_LIMIT: &str = "❌ [tuner] Context window or token limit exceeded.";
pub(crate) const ERR_UNAVAILABLE: &str = "❌ [tuner] Model service is temporarily overloaded or unavailable.";
pub(crate) const ERR_NOT_FOUND: &str = "❌ [tuner] Model not found or unsupported.";
pub(crate) const ERR_AUTH: &str = "❌ [tuner] Model API authentication or permission error.";

pub(crate) const SUGG_RETRY_LATER: &str = "💡 Suggestion: Rate limit reached. Please wait a short while before retrying, check 5-hour/weekly quotas with /usage, or switch models with /model (or @flash, @sonnet, @opus, @argon).";
pub(crate) const SUGG_QUOTA: &str = "💡 Suggestion: Your quota for this model pool has been exhausted. Check 5-hour/weekly reset timers with /usage, or switch models with /model (or @flash, @sonnet, @opus, @argon).";
pub(crate) const SUGG_CONTEXT: &str = "💡 Suggestion: The prompt or history exceeds the model's context window. Start a fresh session with /new.";
pub(crate) const SUGG_OVERLOADED: &str = "💡 Suggestion: The provider is experiencing high traffic. Try again shortly, or switch models using /model.";
pub(crate) const SUGG_MODEL_404: &str = "💡 Suggestion: The selected model does not exist or is unavailable. Use /model to switch to a valid model.";
pub(crate) const SUGG_AUTH: &str = "💡 Suggestion: Verify your API key in ~/.tuner/.env or check account permissions.";

pub(crate) const MSG_CODE_3: &str = "❌ [tuner] Antigravity model or agent failure (exit code 3).\n💡 Suggestion: The model provider failed to complete the turn. Try again shortly, or switch models with /model.";
pub(crate) const MSG_MISSING_KEY: &str = "❌ [tuner] API key is missing or not configured.\n💡 Suggestion: Write your API key into ~/.tuner/.env (e.g. PPLX_API_KEY=sk-...).";
pub(crate) const MSG_TIMEOUT: &str = "❌ [tuner] Antigravity execution timed out.\n💡 Suggestion: Retry with a smaller prompt, or extend the execution timeout.";
pub(crate) const MSG_PERM_DENIED: &str = "❌ [tuner] Permission denied when executing agy.\n💡 Suggestion: Check execute permissions (chmod +x) for agy.";
pub(crate) const MSG_NOT_FOUND: &str = "❌ [tuner] agy CLI is not installed or not in PATH.\n💡 Suggestion: Install agy CLI and verify system PATH.";
