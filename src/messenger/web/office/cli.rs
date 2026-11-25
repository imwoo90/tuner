//! # Loopback CLI Client for Virtual Office Collaboration (`office/cli.rs`)
//!
//! ## Overview
//! Implements `tuner --office <bots | discuss | send>` so any running CLI agent (`agy`,
//! `claude`, or `codex`) can inspect office colleagues, spin up autonomous bot-only collaboration
//! rooms with `@mentions`, and collect multi-bot consensus directly from shell tools.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-cli, #bot-discuss-cli, #loopback-ipc

use super::load_office_ipc;
use crate::workspace::paths::resolve_paths;
use std::time::Duration;

const USAGE: &str = "Usage:\n  tuner --office bots\n  tuner --office discuss --from <bot_id> [--with <bot1,bot2>] [--title <title>] --message \"@bot1 ...\" [--no-wait]\n  tuner --office send --from <bot_id> --room <session_key> --message \"...\"";

fn resolve_ipc_connection() -> Result<(u16, String), String> {
    if let (Ok(p_str), Ok(tok)) = (
        std::env::var("TUNER_OFFICE_PORT"),
        std::env::var("TUNER_OFFICE_TOKEN"),
    ) && let Ok(port) = p_str.trim().parse::<u16>()
        && !tok.trim().is_empty()
    {
        return Ok((port, tok));
    }
    let paths = resolve_paths(None, None, None, Some("default".to_string()));
    let desc = load_office_ipc(&paths.vault_dir()).ok_or_else(|| {
        "Active Tuner Web Office server not found. Start the tuner daemon first.".to_string()
    })?;
    Ok((desc.port, desc.token))
}

fn flag_val(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|idx| args.get(idx + 1))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

async fn cmd_list_bots(client: &reqwest::Client, port: u16, token: &str) -> Result<(), String> {
    let url = format!("http://127.0.0.1:{port}/dashboard/api/office/state");
    let resp = client
        .get(&url)
        .header("x-tuner-office-token", token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(desks) = val.get("desks").and_then(|v| v.as_array()) {
        for d in desks {
            let b = &d["bot"];
            let st = if d["seated"].as_bool() == Some(true) { "SEATED" } else { "IDLE" };
            println!(
                "@{} — {} {} [{}] ({st})",
                b["id"].as_str().unwrap_or(""),
                b["avatar"].as_str().unwrap_or(""),
                b["name"].as_str().unwrap_or(""),
                b["role"].as_str().unwrap_or("")
            );
        }
    }
    Ok(())
}

fn print_discuss_result(val: &serde_json::Value) {
    println!("Room: {} (settled: {})", val["session_key"].as_str().unwrap_or(""), val["settled"]);
    if let Some(msgs) = val.get("messages").and_then(|v| v.as_array()) {
        for m in msgs {
            let who = m["bot_name"].as_str().or_else(|| m["sender"].as_str()).unwrap_or("actor");
            let bid = m["bot_id"].as_str().map(|id| format!(" (@{id})")).unwrap_or_default();
            println!("\n[{who}{bid}]:\n{}", m["text"].as_str().unwrap_or(""));
        }
    }
}

async fn cmd_discuss_or_send(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    sub: &str,
    args: &[String],
) -> Result<(), String> {
    let from_bot = flag_val(args, "--from")
        .or_else(|| std::env::var("TUNER_BOT_ID").ok())
        .unwrap_or_else(|| "default".to_string());
    let message = flag_val(args, "--message").ok_or_else(|| format!("Missing --message.\n{USAGE}"))?;
    let with_bots: Vec<String> = flag_val(args, "--with")
        .map(|s| s.split(',').map(|p| p.trim().trim_start_matches('@').to_string()).filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    let body = serde_json::json!({
        "from_bot": from_bot,
        "session_key": flag_val(args, "--room"),
        "with_bots": with_bots,
        "title": flag_val(args, "--title"),
        "message": message,
        "wait": sub == "discuss" && !args.iter().any(|a| a == "--no-wait"),
        "timeout_secs": 240
    });
    let url = format!("http://127.0.0.1:{port}/dashboard/api/office/discuss");
    let resp = client.post(&url).header("x-tuner-office-token", token).json(&body).send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(val["error"].as_str().unwrap_or("Office discuss request failed").to_string());
    }
    print_discuss_result(&val);
    Ok(())
}

/// Executes `tuner --office <subcommand> ...`.
pub async fn run_office_cli(args: &[String]) -> Result<(), String> {
    let idx = args.iter().position(|a| a == "--office").unwrap_or(0);
    let sub = args.get(idx + 1).map(String::as_str).unwrap_or("help");
    if matches!(sub, "help" | "--help" | "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let (port, token) = resolve_ipc_connection()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(310))
        .build()
        .map_err(|e| e.to_string())?;
    match sub {
        "bots" => cmd_list_bots(&client, port, &token).await,
        "discuss" | "send" => cmd_discuss_or_send(&client, port, &token, sub, args).await,
        other => Err(format!("Unknown --office subcommand `{other}`.\n{USAGE}")),
    }
}
