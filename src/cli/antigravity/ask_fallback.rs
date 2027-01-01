//! # Antigravity AskQuestion PTY TUI Detector & Esc-Fallback Helper (`ask_fallback.rs`)
//!
//! ## Overview
//! Detects whether an active `agy` PTY rendered the native interactive `Question 1/N:`
//! selector modal or stalled in `Waiting...` (observed in `agy 1.5.26..1.5.31` where
//! `AskQuestion` is routed through generic tool confirmation without opening the picker).
//! When stalled, collects all answers in [`crate::cli::antigravity::session::AskState`] without polluting the `>` composer,
//! then cancels the wedged step via `Esc` and injects a structured single-line answer turn.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #ask-fallback, #agy-tui-probe, #esc-cancel, #ask-question

use super::pty_spawner::strip_ansi;
use super::session::{AskState, SessionManager};
use crate::cli::AskQuestionData;
use std::time::{Duration, Instant};

/// Classification of the current `agy` PTY output while waiting on `ask_question`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskTuiProbe {
    /// The native interactive `Question k/N:` selector UI is rendered and accepting keystrokes.
    NativeReady,
    /// `agy` is stuck showing `? <question>` / `Waiting...` without rendering the choice picker.
    StuckWaiting,
    /// Neither marker has rendered yet; continue polling briefly.
    Pending,
}

/// Classifies ANSI-stripped PTY output for question index `q_idx` of `q_total`.
pub(crate) fn classify_ask_pty_output(clean: &str, q_idx: usize, q_total: usize) -> AskTuiProbe {
    let marker = format!("Question {}/{}:", q_idx + 1, q_total);
    let is_perm_prompt = clean.contains("Grant requested permission?");
    let lower = clean.to_ascii_lowercase();
    if clean.contains(&marker)
        || (q_idx == 0
            && !is_perm_prompt
            && clean.contains("Question")
            && (lower.contains("esc skip") || lower.contains("navigate ·")))
    {
        return AskTuiProbe::NativeReady;
    }
    if q_idx == 0
        && clean.contains("Waiting")
        && (clean.contains("esc to cancel") || clean.contains("? "))
    {
        return AskTuiProbe::StuckWaiting;
    }
    AskTuiProbe::Pending
}

/// Returns `true` when post-`Esc` PTY output indicates `agy` returned to the idle prompt.
pub(crate) fn is_esc_cancel_settled(clean_delta: &str) -> bool {
    clean_delta.contains("? for shortcuts") || clean_delta.contains("Interrupted")
}

fn collapse_single_line(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Formats collected `AskQuestion` responses into a safe single-line follow-up prompt.
pub(crate) fn format_ask_fallback_prompt(
    questions: &[AskQuestionData],
    answers: &[String],
) -> String {
    let mut parts = Vec::with_capacity(questions.len());
    for (idx, q) in questions.iter().enumerate() {
        let q_text = collapse_single_line(&q.question);
        let ans_raw = answers.get(idx).map(String::as_str).unwrap_or("");
        let ans = collapse_single_line(ans_raw);
        let eff_ans = if ans.is_empty() { "User Skipped" } else { ans.as_str() };
        parts.push(format!("Q{} ({}): {}", idx + 1, q_text, eff_ans));
    }
    format!(
        "[AskQuestion Answers] {} — Please proceed based on these answers.",
        parts.join(" | ")
    )
}

async fn read_turn_clean_pty(sessions: &SessionManager, sid: &str) -> Option<String> {
    let slice = {
        let holders = sessions.holders.lock().await;
        let h = holders.get(sid)?;
        let off = h.turn_start_offset;
        let raw = h.output.lock().await;
        let start = off.min(raw.len()).max(raw.len().saturating_sub(65_536));
        raw[start..].to_vec()
    };
    Some(strip_ansi(&String::from_utf8_lossy(&slice)))
}

async fn read_pty_clean_from(
    sessions: &SessionManager,
    sid: &str,
    offset: usize,
) -> Option<String> {
    let slice = {
        let holders = sessions.holders.lock().await;
        let h = holders.get(sid)?;
        let raw = h.output.lock().await;
        let start = offset.min(raw.len()).max(raw.len().saturating_sub(65_536));
        raw[start..].to_vec()
    };
    Some(strip_ansi(&String::from_utf8_lossy(&slice)))
}

async fn wait_native_subsequent_question(
    sessions: &SessionManager,
    sid: &str,
    q_idx: usize,
    q_total: usize,
) {
    let deadline = Instant::now() + Duration::from_millis(4500);
    while Instant::now() < deadline {
        let Some(clean) = read_turn_clean_pty(sessions, sid).await else {
            return;
        };
        if classify_ask_pty_output(&clean, q_idx, q_total) == AskTuiProbe::NativeReady {
            tokio::time::sleep(Duration::from_millis(120)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

/// Ensures `state.agy_fallback` is classified for the active `antigravity` ask prompt.
/// Returns `true` when Tuner should collect answers locally and resolve via Esc + prompt injection.
pub(crate) async fn ensure_agy_ask_mode(
    sessions: &SessionManager,
    sid: &str,
    state: &mut AskState,
) -> bool {
    if state.agy_fallback {
        return true;
    }
    if cfg!(test) || sid.starts_with("mock-") || !sessions.is_active(sid).await {
        return false;
    }
    let q_idx = state.current_index;
    let q_total = state.questions.len();
    if q_idx > 0 {
        wait_native_subsequent_question(sessions, sid, q_idx, q_total).await;
        return false;
    }
    let deadline = Instant::now() + Duration::from_millis(2400);
    let mut waiting_since: Option<Instant> = None;
    while Instant::now() < deadline {
        let Some(clean) = read_turn_clean_pty(sessions, sid).await else {
            return false;
        };
        match classify_ask_pty_output(&clean, 0, q_total) {
            AskTuiProbe::NativeReady => {
                tokio::time::sleep(Duration::from_millis(120)).await;
                return false;
            }
            AskTuiProbe::StuckWaiting => {
                let since = *waiting_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(850) {
                    state.agy_fallback = true;
                    return true;
                }
            }
            AskTuiProbe::Pending => {}
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    state.agy_fallback = true;
    true
}

/// Returns `(is_agy, send_native_pty)` for the active step, latching `state.agy_fallback`
/// when `agy` stalls in `Waiting...` without opening the native question picker.
pub(crate) async fn resolve_agy_step_pty_mode(
    sessions: &SessionManager,
    effective_provider: &str,
    sid: &str,
    state: &mut AskState,
) -> (bool, bool) {
    if effective_provider != "antigravity" {
        return (false, false);
    }
    let fallback = ensure_agy_ask_mode(sessions, sid, state).await;
    (true, !fallback)
}

/// Clears a previously typed write-in answer on a native `agy` interactive question prompt.
pub(crate) async fn clear_previous_write_in_if_any(
    sid: &str,
    sessions: &SessionManager,
    state: &AskState,
    should_clear: bool,
) {
    let prev = state.answers.get(state.current_index).cloned().unwrap_or_default();
    let Some(q) = state.questions.get(state.current_index).filter(|q| {
        should_clear && !prev.is_empty() && !q.options.contains(&prev)
    }) else {
        return;
    };
    let w_idx = crate::messenger::telegram::ask_helpers::find_write_in_index(&q.options);
    if w_idx <= q.options.len() {
        let bs = "\x7F".repeat(prev.chars().count());
        for s in [format!("{}", w_idx + 1), format!("{}\r", bs), "\x1B[D".to_string()] {
            let _ = sessions.write_to_session(sid, &s).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }
}

/// Cancels a wedged `agy` `AskQuestion` step via `Esc`, waits for the idle prompt,
/// and returns the structured follow-up prompt carrying all collected user answers.
pub(crate) async fn prepare_agy_ask_fallback_resume(
    sessions: &SessionManager,
    sid: &str,
    state: &AskState,
) -> Option<String> {
    if !state.agy_fallback {
        return None;
    }
    if !cfg!(test) && !sid.starts_with("mock-") && sessions.is_active(sid).await {
        let pre_esc_len = sessions.get_output_len(sid).await.unwrap_or(0);
        let _ = sessions.write_to_session(sid, "\x1b").await;
        let deadline = Instant::now() + Duration::from_millis(5000);
        while Instant::now() < deadline {
            if let Some(delta) = read_pty_clean_from(sessions, sid, pre_esc_len).await
                && is_esc_cancel_settled(&delta)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Some(format_ask_fallback_prompt(&state.questions, &state.answers))
}

/// Resolves the follow-up prompt when finishing an interactive `ask_question` turn.
/// Returns an empty string for native TUI / non-Antigravity flows, or the Esc-canceled
/// structured answer prompt when Antigravity stalled in fallback mode.
pub(crate) async fn resolve_agy_ask_resume_prompt(
    sessions: &SessionManager,
    effective_provider: &str,
    sid: &str,
    fallback_ask: Option<&AskState>,
) -> String {
    if effective_provider != "antigravity" {
        return String::new();
    }
    let Some(st) = fallback_ask else {
        return String::new();
    };
    prepare_agy_ask_fallback_resume(sessions, sid, st)
        .await
        .unwrap_or_default()
}
