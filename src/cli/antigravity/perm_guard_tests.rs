//! # Antigravity PTY Tool-Permission Block Guard Tests (`perm_guard_tests.rs`)
//!
//! ## Overview
//! Verifies detection of hidden `agy 1.6.7+` tool-approval modals, exclusion of legitimate
//! `ask_question` prompts and dismissed dialogs, structured `TOOL_PERMISSION_BLOCKED`
//! `AGY_ERROR` formatting, and clean Esc-settle vs. fallback termination recovery.
//!
//! ## Submodules
//! None (leaf test module).
//!
//! ## Search Tags
//! #perm-guard-tests, #tool-confirmation, #agy-1-6-7, #unit-tests

use super::error_parser::parse_cli_error;
use super::perm_guard::{
    detect_pty_permission_block, format_permission_block_error, poll_permission_block_with_timers,
    PermissionBlock,
};
use super::session::SessionManager;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[test]
fn test_detect_permission_block_for_non_scoped_tools() {
    let pty = b"\x1b[32m\xe2\x97\x8b WebSearch(rust tokio)\r\ntool:search_web\r\nGrant requested permission?\r\n> 1. Yes, grant permission\r\n  2. No, deny permission\r\n  \xe2\x86\x91/\xe2\x86\x93 navigate\r\n";
    let block = detect_pty_permission_block(pty, 0).unwrap();
    assert_eq!(
        block,
        PermissionBlock {
            tool_name: Some("search_web".to_string()),
            prompt_header: "Grant requested permission?",
        }
    );

    let err = format_permission_block_error(&block);
    assert!(err.starts_with("AGY_ERROR: "));
    let formatted = parse_cli_error(&err, 1, None);
    assert!(formatted.contains("interactive permission prompt"));
    assert!(formatted.contains("hooks.json"));
    assert!(formatted.contains("search_web"));
}

#[test]
fn test_detect_permission_block_extracts_bullet_tool_and_shell_modal() {
    let pty = b"\xe2\x97\x8b UpdateSteps(3 items)\r\nAllow calling this tool?\r\n> 1. Yes, allow tool call\r\n  2. No, reject call\r\n";
    let block = detect_pty_permission_block(pty, 0).unwrap();
    assert_eq!(block.tool_name.as_deref(), Some("UpdateSteps"));
    assert_eq!(block.prompt_header, "Allow calling this tool?");

    let cmd_pty = b"Run this command?\r\n> 1. Yes, allow once\r\n  2. No\r\n";
    let cmd_block = detect_pty_permission_block(cmd_pty, 0).unwrap();
    assert_eq!(cmd_block.tool_name, None);
    assert_eq!(cmd_block.prompt_header, "Run this command?");
}

#[test]
fn test_detect_permission_block_ignores_ask_question_and_dismissed_or_prose() {
    let ask_perm = b"\xe2\x97\x8b AskQuestion(Pick fruit)\r\ntool:ask_question\r\nGrant requested permission?\r\n> 1. Yes, grant permission\r\n";
    assert_eq!(detect_pty_permission_block(ask_perm, 0), None);

    let dismissed = b"tool:search_web\r\nGrant requested permission?\r\n> 1. Yes, grant permission\r\n\xe2\x97\x8f WebSearch\r\n  Interrupted \xc2\xb7 What should Antigravity CLI do instead?\r\n? for shortcuts\r\n";
    assert_eq!(detect_pty_permission_block(dismissed, 0), None);

    let prose = b"The dialog header is \"Grant requested permission?\" in agy 1.6.7.\r\n";
    assert_eq!(detect_pty_permission_block(prose, 0), None);
}

#[test]
fn test_detect_permission_block_ignores_stale_prior_turn_output() {
    let prior = b"tool:search_web\r\nGrant requested permission?\r\n> 1. Yes, grant permission\r\n";
    let mut buf = prior.to_vec();
    let offset = buf.len();
    buf.extend_from_slice(b"> hello\r\nThinking...\r\n");
    assert_eq!(detect_pty_permission_block(&buf, offset), None);
}

#[tokio::test]
async fn test_poll_permission_block_keeps_warm_pty_when_esc_settles() {
    let ws = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mgr = SessionManager::new();
    mgr.ensure_session("perm-settle", &ws, "cat", &[], &HashMap::new())
        .await
        .unwrap();

    {
        let hs = mgr.holders.lock().await;
        let h = hs.get("perm-settle").unwrap();
        let mut out = h.output.lock().await;
        out.extend_from_slice(
            b"tool:search_web\r\nGrant requested permission?\r\n> 1. Yes, grant permission\r\n",
        );
    }

    let mut seen: Option<Instant> = None;
    assert!(
        poll_permission_block_with_timers(
            &mgr,
            "perm-settle",
            &mut seen,
            Duration::from_millis(60),
            Duration::from_millis(250),
        )
        .await
        .is_ok()
    );
    assert!(seen.is_some());

    let mgr_clone = std::sync::Arc::new(mgr);
    let mgr_bg = mgr_clone.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(90)).await;
        let hs = mgr_bg.holders.lock().await;
        if let Some(h) = hs.get("perm-settle") {
            let mut out = h.output.lock().await;
            out.extend_from_slice(b"\r\nInterrupted \xc2\xb7 ? for shortcuts\r\n");
        }
    });

    tokio::time::sleep(Duration::from_millis(70)).await;
    let err = poll_permission_block_with_timers(
        &mgr_clone,
        "perm-settle",
        &mut seen,
        Duration::from_millis(60),
        Duration::from_millis(400),
    )
    .await
    .unwrap_err();
    assert!(err.contains("TOOL_PERMISSION_BLOCKED"));
    assert!(err.contains("search_web"));
    assert!(
        mgr_clone.is_active("perm-settle").await,
        "Warm PTY should stay alive when Esc settles cleanly"
    );
    mgr_clone.terminate("perm-settle").await;
}

#[tokio::test]
async fn test_poll_permission_block_terminates_wedged_pty_when_esc_does_not_settle() {
    let ws = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mgr = SessionManager::new();
    mgr.ensure_session("perm-wedged", &ws, "cat", &[], &HashMap::new())
        .await
        .unwrap();

    {
        let hs = mgr.holders.lock().await;
        let h = hs.get("perm-wedged").unwrap();
        let mut out = h.output.lock().await;
        out.extend_from_slice(
            b"tool:invoke_subagent\r\nGrant requested permission?\r\n> 1. Yes, grant permission\r\n",
        );
    }

    let mut seen = Some(Instant::now() - Duration::from_secs(3));
    let err = poll_permission_block_with_timers(
        &mgr,
        "perm-wedged",
        &mut seen,
        Duration::from_millis(50),
        Duration::from_millis(120),
    )
    .await
    .unwrap_err();
    assert!(err.contains("TOOL_PERMISSION_BLOCKED"));
    assert!(err.contains("invoke_subagent"));
    assert!(
        !mgr.is_active("perm-wedged").await,
        "Wedged PTY must be terminated when Esc fails to settle"
    );
}
