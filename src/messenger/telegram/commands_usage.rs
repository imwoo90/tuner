//! # Model Quota and Usage Telegram Command
//!
//! ## Overview
//! Handles the `/usage` slash command by querying the Antigravity CLI quota modal,
//! parsing model quota percentages and limits, and formatting the output for Telegram.
//!
//! ## Search Tags
//! #usage-command, #quota-modal, #token-usage

use std::time::{Duration, Instant};
use teloxide::prelude::*;
use crate::config::CliConfig;
use crate::session::{key::SessionKey, manager::SessionManager};
use crate::cli::antigravity::{pty_spawner::strip_ansi, AntigravityCli};
use super::commands::send_reply;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
/// Represents `QuotaLimit` (quota limit).
pub struct QuotaLimit {
    /// Pct.
    pub pct: f64,
    /// Detail.
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
/// Represents `ModelQuotaGroup` (model quota group).
pub struct ModelQuotaGroup {
    /// Weekly.
    pub weekly: Option<QuotaLimit>,
    /// Five hour.
    pub five_hour: Option<QuotaLimit>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
/// Represents `QuotaReport` (quota report).
pub struct QuotaReport {
    /// Account.
    pub account: Option<String>,
    /// Gemini.
    pub gemini: Option<ModelQuotaGroup>,
    /// Claude.
    pub claude: Option<ModelQuotaGroup>,
    /// Raw fallback.
    pub raw_fallback: String,
}

/// Executes `format_progress_bar` (format progress bar).
pub fn format_progress_bar(pct: f64) -> String {
    let total = 10;
    let filled = ((pct / 100.0) * (total as f64)).round().clamp(0.0, total as f64) as usize;
    format!("[{}{}]", "█".repeat(filled), "░".repeat(total - filled))
}

/// Executes `parse_limit` (parse limit).
pub fn parse_limit(text: &str, header: &str) -> Option<QuotaLimit> {
    let pos = text.find(header)?;
    let slice = &text[pos..];
    let end_pos = slice.find("\n\n").unwrap_or_else(|| slice.len().min(400));
    let chunk = &slice[..end_pos];

    if let Some(pct_pos) = chunk.find('%') {
        let pct = chunk[..pct_pos]
            .split_whitespace()
            .last()?
            .trim_matches(|c: char| !c.is_ascii_digit() && c != '.')
            .parse::<f64>()
            .ok()?;

        let mut lines = chunk.lines().map(|l| l.trim());
        lines.next();
        let mut detail = String::new();
        for line in lines {
            if line.is_empty() || line.starts_with('[') || line.starts_with('|') { continue; }
            if line.contains("Limit") || line.contains("MODELS") || line.contains("Models") { break; }
            detail = line.to_string();
            break;
        }

        return Some(QuotaLimit { pct, detail });
    }

    for line in chunk.lines().skip(1).map(|l| l.trim()) {
        if line.starts_with("Disabled") {
            return Some(QuotaLimit {
                pct: 0.0,
                detail: line.to_string(),
            });
        }
    }

    None
}

/// Executes `parse_group_block` (parse group block).
pub fn parse_group_block(text: &str, marker: &str) -> Option<ModelQuotaGroup> {
    let slice = &text[text.rfind(marker)?..];
    let block: String = slice.lines().skip(1).take_while(|l| !l.contains("MODELS")).collect::<Vec<_>>().join("\n");
    let weekly = parse_limit(&block, "Weekly Limit");
    let five_hour = ["Five Hour Limit", "5-Hour Limit", "5 Hour Limit"].iter().find_map(|h| parse_limit(&block, h));
    (weekly.is_some() || five_hour.is_some()).then_some(ModelQuotaGroup { weekly, five_hour })
}

/// Executes `parse_quota_report` (parse quota report).
pub fn parse_quota_report(raw: &str) -> QuotaReport {
    let s = strip_ansi(raw);
    let account = s.lines()
        .find(|l| l.contains("Account:") || l.contains("Account :"))
        .and_then(|l| l.split("Account").nth(1))
        .map(|v| v.trim_start_matches(':').trim().to_string())
        .filter(|v| !v.is_empty());
    let gemini = parse_group_block(&s, "GEMINI MODELS").or_else(|| parse_group_block(&s, "GEMINI"));
    let claude = parse_group_block(&s, "CLAUDE AND GPT MODELS").or_else(|| parse_group_block(&s, "CLAUDE"));
    QuotaReport { account, gemini, claude, raw_fallback: s }
}

/// Evaluates whether the Antigravity quota modal has finished loading its model groups.
pub fn is_quota_modal_ready(text: &str) -> bool {
    let clean = strip_ansi(text);
    if !clean.contains("GEMINI MODELS") || !clean.contains("CLAUDE AND GPT MODELS") {
        return false;
    }
    let after = clean.rsplit("CLAUDE AND GPT MODELS").next().unwrap_or("");
    let has_5h = ["Five Hour Limit", "5-Hour Limit", "5 Hour Limit"].iter().any(|p| after.contains(p));
    has_5h && ["Refreshes", "Resets", "Disabled", "Quota available", "Quota exhausted"].iter().any(|p| after.contains(p))
}

async fn read_quota_modal_pass(cli: &AntigravityCli, sid: &str, settle_ms: u64) -> Result<String, String> {
    let start_len = cli.sessions.get_output_len(sid).await.unwrap_or(0);
    cli.sessions.write_to_session(sid, "/usage\r").await?;
    let (mut acc, start, mut ready_at) = (Vec::new(), Instant::now(), None);
    while start.elapsed() < Duration::from_millis(4000) {
        tokio::time::sleep(Duration::from_millis(80)).await;
        if let Some(bytes) = cli.sessions.get_output_from(sid, start_len).await {
            acc = bytes;
            let raw = String::from_utf8_lossy(&acc);
            if is_quota_modal_ready(&raw) {
                let first = *ready_at.get_or_insert_with(Instant::now);
                if raw.contains("Loading quota") || settle_ms == 0 || first.elapsed() >= Duration::from_millis(settle_ms) {
                    break;
                }
            }
        }
    }
    let _ = cli.sessions.write_to_session(sid, "\x1b").await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    Ok(String::from_utf8_lossy(&acc).to_string())
}

pub(crate) async fn query_quota_from_pty(cli: &AntigravityCli, sid: &str) -> Result<QuotaReport, String> {
    let pty_lock = cli.pty_sync.lock_for(sid).await;
    let _pty_g = pty_lock.lock().await;
    if cli.is_pty_busy_or_asking(sid, cli.config.chat_id, cli.config.topic_id).await {
        return Err("Session is busy or waiting for user input".to_string());
    }
    cli.ensure_interactive_ready_locked(sid).await?;
    let first = read_quota_modal_pass(cli, sid, 550).await?;
    let text = if !first.contains("Loading quota") && is_quota_modal_ready(&first) {
        read_quota_modal_pass(cli, sid, 0).await.ok().filter(|s| is_quota_modal_ready(s)).unwrap_or(first)
    } else {
        first
    };
    if !text.contains("Models & Quota") && !text.contains("GEMINI MODELS") {
        return Err("Quota modal did not appear or timed out".to_string());
    }
    Ok(parse_quota_report(&text))
}

fn push_limit_line(out: &mut String, branch: &str, sub: &str, label: &str, lim: &QuotaLimit) {
    out.push_str(&format!("{} 🔹 {}: <code>{}</code> {:.1}%\n", branch, label, format_progress_bar(lim.pct), lim.pct));
    if !lim.detail.is_empty() {
        out.push_str(&format!("{}   └ {}\n", sub, html_escape::encode_safe(&lim.detail)));
    }
}

pub(crate) fn render_group_markdown(icon: &str, title: &str, group: &ModelQuotaGroup) -> String {
    let mut out = format!("\n{} <b>{}</b>\n", icon, title);
    match (&group.weekly, &group.five_hour) {
        (Some(w), Some(f)) => {
            push_limit_line(&mut out, "├", "│", "Weekly Limit", w);
            push_limit_line(&mut out, "└", " ", "5-Hour Limit", f);
        }
        (Some(w), None) => push_limit_line(&mut out, "└", " ", "Weekly Limit", w),
        (None, Some(f)) => push_limit_line(&mut out, "└", " ", "5-Hour Limit", f),
        (None, None) => {}
    }
    out
}

pub(crate) fn render_quota_message(report: &QuotaReport) -> String {
    let mut text = String::from("📊 <b>[tuner] Model Quota & Usage</b>\n");
    if let Some(ref acc) = report.account {
        text.push_str(&format!("👤 <code>{}</code>\n", html_escape::encode_safe(acc)));
    }

    let mut rendered = false;
    if let Some(ref gemini) = report.gemini {
        text.push_str(&render_group_markdown("🤖", "GEMINI MODELS (Flash, Pro)", gemini));
        rendered = true;
    }
    if let Some(ref claude) = report.claude {
        text.push_str(&render_group_markdown("🧠", "CLAUDE AND GPT MODELS (Opus, Sonnet, GPT)", claude));
        rendered = true;
    }

    if !rendered {
        text.push_str(&format!("\n<pre>{}</pre>", html_escape::encode_safe(report.raw_fallback.trim())));
    }
    text
}

pub(crate) async fn handle_usage_command(
    bot: &Bot,
    msg: &Message,
    config: &CliConfig,
    sessions: &SessionManager,
    cli: &AntigravityCli,
) -> Result<(), teloxide::RequestError> {
    let raw_cfg_model = config.model.as_deref().unwrap_or("");
    let topic_id = crate::telegram::get_topic_id(msg);
    let key = SessionKey::telegram(msg.chat.id.0, topic_id);
    let mut sess = sessions.get_active(&key).await.ok().flatten().unwrap_or_else(|| {
        crate::session::create_seeded_session(&key, &config.provider, raw_cfg_model, None)
    });
    let _ = crate::session::heal_session_defaults(&mut sess, &config.provider, raw_cfg_model, None);

    let tok = std::env::var("TELEGRAM_TOKEN").unwrap_or_else(|_| config.telegram_token.clone());
    let _g = super::typing::TelegramTypingGuard::new(bot.clone(), tok, msg).await;
    let html = match sess.provider.as_str() {
        "claude" => super::commands_usage_claude::query_claude_usage_html(&sess, None, None).await,
        "codex" => super::commands_usage_codex::query_codex_usage_html(&sess).await,
        _ => {
            let Some(h) = super::commands_usage_agy::query_antigravity_usage_html(bot, msg, sessions, cli, &sess).await else {
                return Ok(());
            };
            h
        }
    };
    drop(_g);
    let mut req = bot.send_message(msg.chat.id, &html).parse_mode(teloxide::types::ParseMode::Html);
    if let Some(tid) = msg.thread_id { req = req.message_thread_id(tid); }
    if req.await.is_err() { let _ = send_reply(bot, msg, html).await; }
    Ok(())
}
