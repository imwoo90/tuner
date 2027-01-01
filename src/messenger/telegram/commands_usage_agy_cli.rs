//! # Antigravity Native CLI Quota Reader (`commands_usage_agy_cli.rs`)
//!
//! ## Overview
//! Queries Antigravity (`agy`) quota via the official lock-free `agy usage --json`
//! subcommand (`agy 1.6+`), parses both snake_case CLI JSON and legacy camelCase schemas
//! into [`super::commands_usage::QuotaReport`], and resolves the active OAuth token path
//! (`antigravity-oauth-token-unified` preferred over legacy `antigravity-oauth-token`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #agy-usage-cli, #quota-json, #unified-oauth-token, #usage-command

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use serde_json::Value;
use tokio::process::Command;
use super::commands_usage::{ModelQuotaGroup, QuotaLimit, QuotaReport};
use super::commands_usage_claude::format_reset_timestamp;

const AGY_USAGE_CLI_TIMEOUT: Duration = Duration::from_secs(12);

/// Resolves the active Antigravity OAuth token path under `home`, preferring the unified
/// token file (`antigravity-oauth-token-unified`) introduced in newer `agy` releases.
pub fn resolve_agy_oauth_token_path(home: &Path) -> PathBuf {
    let dir = home.join(".gemini").join("antigravity-cli");
    let unified = dir.join("antigravity-oauth-token-unified");
    if unified.is_file() {
        return unified;
    }
    dir.join("antigravity-oauth-token")
}

/// Reads the signed-in email address from Antigravity's OAuth token file if available.
pub fn read_agy_account_email(home: &Path) -> Option<String> {
    let dir = home.join(".gemini").join("antigravity-cli");
    for name in ["antigravity-oauth-token-unified", "antigravity-oauth-token"] {
        let Ok(raw) = std::fs::read_to_string(dir.join(name)) else { continue };
        let Ok(doc) = serde_json::from_str::<Value>(&raw) else { continue };
        if let Some(email) = doc
            .get("id_token_email")
            .or_else(|| doc.get("email"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(email.to_string());
        }
    }
    None
}

fn parse_bucket_limit(item: &Value, default_available: bool) -> (String, String, String, QuotaLimit) {
    let bid = item
        .get("id")
        .or_else(|| item.get("bucketId"))
        .or_else(|| item.get("quotaId"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let win = item.get("window").and_then(Value::as_str).unwrap_or("").to_string();
    let label = item
        .get("name")
        .or_else(|| item.get("displayName"))
        .or_else(|| item.get("label"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let frac = item
        .get("remaining_fraction")
        .or_else(|| item.get("remainingFraction"))
        .and_then(Value::as_f64);
    let pct = (frac.unwrap_or(0.0) * 100.0).clamp(0.0, 100.0);
    let reset_raw = item
        .get("reset_time")
        .or_else(|| item.get("resetTime"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());
    let detail = if let Some(rt) = reset_raw {
        format_reset_timestamp(rt)
    } else if default_available && pct >= 99.9 {
        "Quota available".to_string()
    } else {
        String::new()
    };
    (bid, win, label, QuotaLimit { pct, detail })
}

/// Parses a single quota group's `buckets` or `entries` array into a [`ModelQuotaGroup`].
pub(crate) fn parse_quota_group_buckets(group: &Value, default_available: bool) -> Option<ModelQuotaGroup> {
    let (mut weekly, mut five_hour) = (None, None);
    let items = group.get("buckets").or_else(|| group.get("entries")).and_then(Value::as_array)?;
    for item in items {
        let (bid, win, label, lim) = parse_bucket_limit(item, default_available);
        let low_label = label.to_ascii_lowercase();
        if win == "weekly" || bid.ends_with("weekly") || low_label.contains("weekly") {
            weekly = Some(lim);
        } else if win == "5h"
            || bid.ends_with("5h")
            || low_label.contains("5-hour")
            || low_label.contains("five hour")
        {
            five_hour = Some(lim);
        }
    }
    if weekly.as_ref().is_some_and(|w| w.pct == 0.0)
        && let Some(ref mut fh) = five_hour
        && fh.pct == 0.0
        && fh.detail.is_empty()
    {
        fh.detail = "Disabled: Weekly limit hit.".to_string();
    }
    (weekly.is_some() || five_hour.is_some()).then_some(ModelQuotaGroup { weekly, five_hour })
}

/// Parses `agy usage --json` stdout into a structured [`QuotaReport`].
pub fn parse_agy_usage_cli_json(raw: &str, email: Option<&str>) -> Result<QuotaReport, String> {
    let trimmed = raw.trim();
    let json_slice = trimmed
        .find('{')
        .map(|i| &trimmed[i..])
        .ok_or_else(|| "Missing JSON object in agy usage output".to_string())?;
    let doc: Value = serde_json::from_str(json_slice).map_err(|e| format!("Invalid agy usage JSON: {e}"))?;
    if let Some(status) = doc.get("status").and_then(Value::as_str)
        && !status.eq_ignore_ascii_case("SUCCESS")
    {
        return Err(format!("agy usage returned status {status}"));
    }
    let groups = doc
        .pointer("/command/data/groups")
        .or_else(|| doc.get("groups"))
        .and_then(Value::as_array)
        .ok_or_else(|| "Missing 'groups' array in agy usage JSON".to_string())?;

    let (mut gemini, mut claude) = (None, None);
    for g in groups {
        let lower = g
            .get("name")
            .or_else(|| g.get("displayName"))
            .or_else(|| g.get("groupName"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if let Some(parsed) = parse_quota_group_buckets(g, true) {
            if lower.contains("gemini") {
                gemini = Some(parsed);
            } else if lower.contains("claude") || lower.contains("gpt") {
                claude = Some(parsed);
            }
        }
    }
    if gemini.is_none() && claude.is_none() {
        return Err("No recognized quota groups in agy usage JSON".to_string());
    }
    let account = email.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    Ok(QuotaReport { account, gemini, claude, raw_fallback: String::new() })
}

/// Executes `<agy_bin> usage --json` in a lock-free subprocess and parses the quota report.
pub async fn query_antigravity_quota_cli(
    agy_bin: &str,
    env: &HashMap<String, String>,
) -> Result<QuotaReport, String> {
    let mut cmd = Command::new(agy_bin);
    cmd.args(["usage", "--json"])
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = tokio::time::timeout(AGY_USAGE_CLI_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "agy usage --json timed out".to_string())?
        .map_err(|e| format!("Failed to run {agy_bin} usage --json: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("{agy_bin} usage --json exited with {}", output.status)
        } else {
            err
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let home = env
        .get("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(PathBuf::from));
    let email = home.as_deref().and_then(read_agy_account_email);
    parse_agy_usage_cli_json(&stdout, email.as_deref())
}
