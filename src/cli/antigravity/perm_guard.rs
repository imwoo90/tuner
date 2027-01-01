//! # Antigravity PTY Tool-Permission Block Guard (`perm_guard.rs`)
//!
//! ## Overview
//! Detects hidden interactive tool-approval modals (`Grant requested permission?`,
//! `Allow calling this tool?`, `Run this command?`, `Do you want to proceed?`) that stall
//! headless `agy` PTY turns (for example when an external `PreToolUse` hook returns
//! `{"decision":"ask"}` under `agy 1.6.7+`), cleanly dismisses the wedged prompt via `Esc`
//! (falling back to session termination if unsettled), and emits a structured `AGY_ERROR`
//! instead of hanging until the 300-second inactivity timeout.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #perm-guard, #tool-confirmation, #agy-1-6-7, #fail-fast, #esc-cancel

use super::ask_fallback::is_esc_cancel_settled;
use super::pty_spawner::strip_ansi;
use super::session::SessionManager;
use std::time::{Duration, Instant};

const CONFIRM_HEADERS: &[&str] = &[
    "Grant requested permission?",
    "Allow calling this tool?",
    "Run this command?",
    "Do you want to proceed?",
];

const PERM_BLOCK_SETTLE: Duration = Duration::from_secs(2);
const ESC_CANCEL_TIMEOUT: Duration = Duration::from_secs(2);
const TAIL_SCAN_BYTES: usize = 65_536;
const TAIL_SCAN_LINES: usize = 30;

/// Describes an active tool-confirmation modal detected in a headless `agy` PTY.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PermissionBlock {
    /// Best-effort tool identifier parsed from `tool:<name>` or `○ <Tool>(...)`.
    pub tool_name: Option<String>,
    /// Exact confirmation prompt header matched in the terminal viewport.
    pub prompt_header: &'static str,
}

fn is_interactive_ask_tool(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "ask_question" | "askquestion" | "ask_permission" | "askpermission"
    )
}

fn extract_blocked_tool_name(preceding: &[&str]) -> Option<String> {
    for line in preceding.iter().rev() {
        if let Some(rest) = line.strip_prefix("tool:") {
            let name = rest.split_whitespace().next().unwrap_or("").trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    for line in preceding.iter().rev() {
        if let Some(rest) = line.strip_prefix("○ ").or_else(|| line.strip_prefix("● ")) {
            let head = rest.split('(').next().unwrap_or("").trim();
            if !head.is_empty() && head.len() <= 64 {
                return Some(head.to_string());
            }
        }
    }
    None
}

fn has_live_approval_choice(after_header: &[&str]) -> bool {
    let mut saw_choice = false;
    for line in after_header {
        if line.contains("? for shortcuts") || line.contains("Interrupted") {
            return false;
        }
        if line.contains("1. Yes,") || line.contains("1. Allow once") {
            saw_choice = true;
        }
    }
    saw_choice
}

/// Inspects the active turn slice of PTY bytes for a blocking tool-confirmation modal.
/// Returns `None` for normal output, dismissed prompts, and legitimate `ask_question` prompts.
pub(crate) fn detect_pty_permission_block(raw: &[u8], offset: usize) -> Option<PermissionBlock> {
    let start = offset.min(raw.len()).max(raw.len().saturating_sub(TAIL_SCAN_BYTES));
    let clean = strip_ansi(&String::from_utf8_lossy(&raw[start..]));
    let active = clean
        .rfind("Interrupted ·")
        .map_or(clean.as_str(), |idx| &clean[idx + "Interrupted ·".len()..]);
    let non_empty: Vec<&str> = active.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let tail_start = non_empty.len().saturating_sub(TAIL_SCAN_LINES);
    let tail = &non_empty[tail_start..];

    let (hdr_idx, prompt_header) = tail.iter().enumerate().rev().find_map(|(i, line)| {
        CONFIRM_HEADERS
            .iter()
            .copied()
            .find(|h| line.contains(h))
            .map(|h| (i, h))
    })?;

    if !has_live_approval_choice(&tail[hdr_idx + 1..]) {
        return None;
    }

    let ctx_start = hdr_idx.saturating_sub(6);
    let tool_name = extract_blocked_tool_name(&tail[ctx_start..hdr_idx]);
    if tool_name.as_deref().is_some_and(is_interactive_ask_tool) {
        return None;
    }
    Some(PermissionBlock { tool_name, prompt_header })
}

/// Formats a detected [`PermissionBlock`] into a structured `AGY_ERROR` payload.
pub(crate) fn format_permission_block_error(block: &PermissionBlock) -> String {
    let message = match block.tool_name.as_deref() {
        Some(tool) => format!(
            "Tool '{}' blocked by interactive terminal approval prompt ({}).",
            tool, block.prompt_header
        ),
        None => format!(
            "Tool execution blocked by interactive terminal approval prompt ({}).",
            block.prompt_header
        ),
    };
    let payload = serde_json::json!({
        "status": "TOOL_PERMISSION_BLOCKED",
        "message": message,
        "retryable": false,
    });
    format!("AGY_ERROR: {payload}")
}

/// Formats a `TOOL_PERMISSION_BLOCKED` [`super::error_parser::AgyErrorPayload`] for Telegram/Web UI.
pub(crate) fn format_user_facing_error(payload: &super::error_parser::AgyErrorPayload) -> Option<String> {
    let status = payload.effective_status().unwrap_or("");
    let code = payload.code_str().unwrap_or("");
    if !status.eq_ignore_ascii_case("TOOL_PERMISSION_BLOCKED")
        && !code.eq_ignore_ascii_case("TOOL_PERMISSION_BLOCKED")
    {
        return None;
    }
    let mut out = String::from(
        "❌ [tuner] Antigravity tool execution was blocked by an interactive permission prompt.\n\
         💡 Suggestion: Headless Tuner sessions cannot click terminal approval dialogs. \
         Check external PreToolUse hooks (~/.gemini/config/hooks.json or .agents/hooks.json) \
         for \"decision\":\"ask\", or verify permission_mode in config.json.",
    );
    if let Some(msg) = payload.effective_message().map(str::trim).filter(|m| !m.is_empty()) {
        out.push_str(&format!("\n\nDetails: {msg}"));
    }
    Some(out)
}

async fn snapshot_permission_block(
    sessions: &SessionManager,
    sid: &str,
) -> Option<(PermissionBlock, usize)> {
    let holders = sessions.holders.lock().await;
    let h = holders.get(sid)?;
    let raw = h.output.lock().await;
    let block = detect_pty_permission_block(&raw, h.turn_start_offset)?;
    Some((block, raw.len()))
}

async fn read_clean_delta(sessions: &SessionManager, sid: &str, from: usize) -> Option<String> {
    let slice = {
        let holders = sessions.holders.lock().await;
        let h = holders.get(sid)?;
        let raw = h.output.lock().await;
        let start = from.min(raw.len());
        raw[start..].to_vec()
    };
    Some(strip_ansi(&String::from_utf8_lossy(&slice)))
}

/// Sends `Esc` to cancel the wedged confirmation modal, terminating the PTY only if unsettled.
pub(crate) async fn recover_permission_block_with_timeout(
    sessions: &SessionManager,
    sid: &str,
    block: &PermissionBlock,
    pre_esc_len: usize,
    cancel_timeout: Duration,
) -> String {
    let mut settled = false;
    if sessions.write_to_session(sid, "\x1b").await.is_ok() {
        let deadline = Instant::now() + cancel_timeout;
        while Instant::now() < deadline {
            if let Some(delta) = read_clean_delta(sessions, sid, pre_esc_len).await
                && is_esc_cancel_settled(&delta)
            {
                settled = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    if !settled {
        sessions.terminate(sid).await;
    }
    format_permission_block_error(block)
}

/// Polls for a sustained hidden tool-confirmation modal during an incomplete turn.
/// Resets tracking whenever the transcript advances, and fires once the modal persists
/// for `PERM_BLOCK_SETTLE` without transcript progress.
pub(crate) async fn poll_permission_block(
    sessions: &SessionManager,
    sid: &str,
    log_advanced: bool,
    seen_since: &mut Option<Instant>,
) -> Result<(), String> {
    if log_advanced {
        *seen_since = None;
        return Ok(());
    }
    poll_permission_block_with_timers(sessions, sid, seen_since, PERM_BLOCK_SETTLE, ESC_CANCEL_TIMEOUT).await
}

pub(crate) async fn poll_permission_block_with_timers(
    sessions: &SessionManager,
    sid: &str,
    seen_since: &mut Option<Instant>,
    settle_delay: Duration,
    cancel_timeout: Duration,
) -> Result<(), String> {
    let Some((block, pty_len)) = snapshot_permission_block(sessions, sid).await else {
        *seen_since = None;
        return Ok(());
    };
    let first = *seen_since.get_or_insert_with(Instant::now);
    if first.elapsed() < settle_delay {
        return Ok(());
    }
    let err = recover_permission_block_with_timeout(sessions, sid, &block, pty_len, cancel_timeout).await;
    Err(err)
}
