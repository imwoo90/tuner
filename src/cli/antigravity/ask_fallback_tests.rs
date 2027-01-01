//! # Antigravity AskQuestion Fallback Unit Tests (`ask_fallback_tests.rs`)
//!
//! ## Overview
//! Verifies PTY output classification between native `Question 1/N:` selector modals
//! and stalled `Waiting...` states, post-Esc prompt settlement detection, single-line
//! answer prompt formatting, and canceled-step disk settlement behavior.
//!
//! ## Submodules
//! None (leaf test module).
//!
//! ## Search Tags
//! #ask-fallback-tests, #agy-tui-probe, #unit-tests

use super::ask_fallback::{
    classify_ask_pty_output, format_ask_fallback_prompt, is_esc_cancel_settled, AskTuiProbe,
};
use super::turn_settle::has_unsettled_turn_on_disk;
use crate::cli::AskQuestionData;

#[test]
fn test_classify_native_question_modal_ready() {
    let tui = "Question 1/2: Select E2E Target\n> 1. STM32H7\n  2. NRF52840\n  ↑/↓ Navigate · esc Skip";
    assert_eq!(classify_ask_pty_output(tui, 0, 2), AskTuiProbe::NativeReady);
    let tui_167 = "Question: Select Target\n> 1. STM32H7\n  ↑/↓ navigate · esc skip";
    assert_eq!(classify_ask_pty_output(tui_167, 0, 1), AskTuiProbe::NativeReady);
    assert_eq!(
        classify_ask_pty_output("Question 2/2: Select E2E Bus\n> 1. SPI_DMA", 1, 2),
        AskTuiProbe::NativeReady
    );
}

#[test]
fn test_classify_rejects_generic_permission_prompt_as_native_question() {
    let perm = "○ AskQuestion(Pick fruit)\ntool:ask_question\nGrant requested permission?\n> 1. Yes, grant permission\n  ↑/↓ Navigate · tab Amend";
    assert_eq!(classify_ask_pty_output(perm, 0, 1), AskTuiProbe::Pending);
}

#[test]
fn test_classify_agy_1_5_31_stuck_waiting_state() {
    let stuck = "○ AskQuestion(Pick fruit)\n? Pick fruit\n⣾  Waiting...\n────\n>\n────\nesc to cancel  Gemini 4 Neon · medium";
    assert_eq!(classify_ask_pty_output(stuck, 0, 1), AskTuiProbe::StuckWaiting);
    assert_eq!(classify_ask_pty_output(stuck, 1, 2), AskTuiProbe::Pending);
}

#[test]
fn test_esc_cancel_settled_matches_partial_status_bar_redraw() {
    assert!(is_esc_cancel_settled("● AskQuestion(Pick fruit)\n  ⎿  Interrupted · What should Antigravity CLI do instead?\n? for shortcuts"));
    assert!(is_esc_cancel_settled("\n? for shortcuts"));
    assert!(!is_esc_cancel_settled("⣾  Waiting...\nesc to cancel"));
}

#[test]
fn test_format_ask_fallback_prompt_single_line_and_skips() {
    let qs = vec![
        AskQuestionData {
            question: "Select Target\nMCU".to_string(),
            options: vec!["STM32H7".to_string(), "NRF52840".to_string()],
            is_multi_select: false,
        },
        AskQuestionData {
            question: "Select Bus".to_string(),
            options: vec!["SPI_DMA".to_string(), "I2C_FAST".to_string()],
            is_multi_select: false,
        },
        AskQuestionData {
            question: "Optional Note".to_string(),
            options: vec!["None".to_string()],
            is_multi_select: false,
        },
    ];
    let ans = vec![
        "STM32H7".to_string(),
        "SPI_DMA\nwith\tdouble".to_string(),
        String::new(),
    ];
    let formatted = format_ask_fallback_prompt(&qs, &ans);
    assert!(!formatted.contains('\n') && !formatted.contains('\r'));
    assert!(formatted.starts_with("[AskQuestion Answers] "));
    assert!(formatted.contains("Q1 (Select Target MCU): STM32H7"));
    assert!(formatted.contains("Q2 (Select Bus): SPI_DMA with double"));
    assert!(formatted.contains("Q3 (Optional Note): User Skipped"));
}

#[test]
fn test_has_unsettled_turn_on_disk_treats_canceled_generic_step_as_settled() {
    let td = tempfile::tempdir().unwrap();
    let tp = td.path().join("transcript_full.jsonl");
    let canceled = concat!(
        r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","tool_calls":[{"name":"ask_question","args":{"questions":"[]"}}]}"#,
        "\n",
        r#"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"CANCELED","content":"Step was canceled"}"#,
        "\n"
    );
    std::fs::write(&tp, canceled).unwrap();
    assert_eq!(has_unsettled_turn_on_disk(&tp), None);
}
