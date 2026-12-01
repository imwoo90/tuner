//! # Single-Bot Isolated Turn Runner (`office/runner_exec.rs`)
//!
//! ## Overview
//! Executes an individual office bot's turn inside its isolated profile workspace, streams
//! `OfficeBotDelta` previews, and hands final output to [`super::runner_wave::finish_bot_turn`].
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-runner-exec, #bot-turn-stream

use super::bots::{get_or_init_runtime, BotWorkerRuntime, OfficeBotSpec};
use super::coordinator::{complete_wave_member, update_desk_preview};
use super::mentions::format_room_turn_prompt;
use super::rooms::{load_room_meta, read_room_messages, save_room_meta, RoomMeta};
use super::runner_wave::finish_bot_turn;
use super::{registry_for, WebAppCtx};
use crate::cli::{AgentProvider, StreamEvent};
use crate::messenger::web::events::WebEvent;
use crate::session::{data::SessionData, key::SessionKey};
use chrono::Utc;
use futures::StreamExt;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use tokio::sync::Mutex;

type BotRoomLockKey = (String, String);
type BotRoomLockMap = HashMap<BotRoomLockKey, Arc<Mutex<()>>>;

static BOT_ROOM_LOCKS: OnceLock<std::sync::Mutex<BotRoomLockMap>> = OnceLock::new();

fn lock_for_bot_in_room(sk: &str, bot_id: &str) -> Arc<Mutex<()>> {
    let map_m = BOT_ROOM_LOCKS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut g = map_m.lock().unwrap_or_else(|e| e.into_inner());
    g.entry((sk.to_string(), bot_id.to_string()))
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

async fn ensure_bot_cli_sid(
    ctx: &Arc<WebAppCtx>,
    rt: &BotWorkerRuntime,
    meta: &mut RoomMeta,
    prov: &str,
) -> Result<String, String> {
    let existing = meta
        .bot_sessions
        .get(&rt.bot_id)
        .and_then(|m| m.get(prov))
        .cloned()
        .unwrap_or_default();
    if !existing.is_empty() {
        let mut check_cli = (*rt.cli).clone();
        check_cli.config.provider = prov.to_string();
        if existing.starts_with("mock-") || check_cli.is_session_alive(&existing) {
            return Ok(existing);
        }
    }
    if cfg!(test) {
        let mock_sid = format!("mock-{}-{}", rt.bot_id, Utc::now().timestamp_micros());
        meta.bot_sessions
            .entry(rt.bot_id.clone())
            .or_default()
            .insert(prov.to_string(), mock_sid.clone());
        save_room_meta(&ctx.tuner_home, meta)?;
        return Ok(mock_sid);
    }
    let mut env_cli = (*rt.cli).clone();
    env_cli.config.provider = prov.to_string();
    env_cli.config.topic_id = meta.session_key.split(':').next_back().and_then(|s| s.parse().ok());
    let resp = env_cli
        .send(&crate::t!("bot.session_init_prompt"), None, false, env_cli.agy_workspace())
        .await?;
    let sid = resp
        .session_id
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Bot session init returned empty session_id".to_string())?;
    meta.bot_sessions.entry(rt.bot_id.clone()).or_default().insert(prov.to_string(), sid.clone());
    save_room_meta(&ctx.tuner_home, meta)?;
    Ok(sid)
}

#[cfg(test)]
fn synthesize_test_bot_reply(spec: &OfficeBotSpec, prompt: &str) -> String {
    if let Some(idx) = prompt.find("TRIGGER_PING_BACK_TO:") {
        let target = prompt[idx + "TRIGGER_PING_BACK_TO:".len()..]
            .split_whitespace()
            .next()
            .unwrap_or("");
        if !target.is_empty() && !prompt.contains(&format!("ACK_FROM_{}", spec.id)) {
            return format!("@{target} ACK_FROM_{} ready", spec.id);
        }
    }
    if prompt.contains("TRIGGER_INFINITE_LOOP_WITH:") {
        let peer = if spec.id == "dev" { "marketing" } else { "dev" };
        return format!("@{peer} endless ping TRIGGER_INFINITE_LOOP_WITH:{peer}");
    }
    if prompt.contains("TRIGGER_ESCALATE_OWNER") {
        return format!("@owner Need final decision from {}", spec.name);
    }
    format!("[{}] Completed review cleanly.", spec.name)
}

#[cfg(not(test))]
fn synthesize_test_bot_reply(_spec: &OfficeBotSpec, _prompt: &str) -> String {
    String::new()
}

pub(crate) async fn emit_bot_delta(ctx: &Arc<WebAppCtx>, sk: &str, spec: &OfficeBotSpec, d: String) {
    update_desk_preview(ctx, sk, &spec.id, &d).await;
    ctx.events
        .publish(WebEvent::OfficeBotDelta {
            session_key: sk.to_string(),
            bot_id: spec.id.clone(),
            bot_name: spec.name.clone(),
            bot_avatar: spec.avatar.clone(),
            text: d,
        })
        .await;
}

async fn run_bot_cli_stream(
    ctx: &Arc<WebAppCtx>,
    sk: &str,
    spec: &OfficeBotSpec,
    rt: &BotWorkerRuntime,
    target: (&str, &str, Option<&str>, &str),
    prompt: &str,
    topic_id: Option<i64>,
) -> (String, bool, Option<String>) {
    let (prov, model, eff, sid) = target;
    if cfg!(test) && sid.starts_with("mock-") {
        return (synthesize_test_bot_reply(spec, prompt), false, Some(sid.to_string()));
    }
    let mut cc = (*rt.cli).clone();
    cc.config.provider = prov.to_string();
    cc.config.model = Some(model.to_string());
    cc.config.effort = eff.map(str::to_string);
    cc.config.topic_id = topic_id;
    let Ok(mut stream) = cc
        .send_streaming(prompt, (!sid.is_empty()).then_some(sid), false, rt.working_dir.clone())
        .await
    else {
        return ("Failed to open bot CLI stream".to_string(), true, None);
    };
    let (mut last_delta, mut final_text, mut is_err) = (String::new(), String::new(), false);
    let mut out_sid = Some(sid.to_string());
    while let Some(ev) = stream.next().await {
        match ev {
            StreamEvent::TextDelta(d) => {
                last_delta = d.clone();
                emit_bot_delta(ctx, sk, spec, d).await;
            }
            StreamEvent::Result(r) => {
                is_err = r.is_error;
                out_sid = r.session_id.or(out_sid);
                final_text = if !r.result.trim().is_empty() {
                    r.result
                } else if r.is_error && !r.stderr.is_empty() {
                    r.stderr
                } else {
                    last_delta.clone()
                };
            }
            StreamEvent::AskQuestion(_) => {}
        }
    }
    (final_text, is_err, out_sid)
}

fn collect_unseen_for_bot(
    tuner_home: &std::path::Path,
    sk: &str,
    bot_id: &str,
    cursor: usize,
) -> (usize, Vec<super::rooms::RoomMessageEntry>) {
    let all_msgs = read_room_messages(tuner_home, sk);
    let read_end_seq = all_msgs.last().map(|m| m.seq + 1).unwrap_or(0);
    let unseen = all_msgs
        .into_iter()
        .filter(|m| m.seq >= cursor && m.bot_id.as_deref() != Some(bot_id))
        .collect();
    (read_end_seq, unseen)
}

async fn run_and_finish_bot_stream(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    spec: OfficeBotSpec,
    rt: Arc<BotWorkerRuntime>,
    mut meta: RoomMeta,
    sess_opt: Option<SessionData>,
    (read_end_seq, prompt): (usize, &str),
) {
    let sk = key.storage_key();
    let sess_ref = sess_opt.as_ref().filter(|_| !meta.bot_only);
    let (prov, model, eff) = SessionData::resolve_effective_target(sess_ref, &rt.config);
    match ensure_bot_cli_sid(&ctx, &rt, &mut meta, &prov).await {
        Ok(sid) => {
            super::async_observer::spawn_office_bot_async_observer(&prov, ctx.clone(), key.clone(), spec.clone(), rt.clone(), sid.clone());
            let (reply_txt, is_err, final_sid) =
                run_bot_cli_stream(&ctx, &sk, &spec, &rt, (&prov, &model, eff.as_deref(), &sid), prompt, key.topic_id).await;
            let eff_sid = final_sid.unwrap_or(sid);
            super::async_observer::spawn_office_bot_async_observer(&prov, ctx.clone(), key.clone(), spec.clone(), rt.clone(), eff_sid.clone());
            finish_bot_turn(ctx, key, spec, &rt, eff_sid, read_end_seq, (reply_txt, is_err)).await;
        }
        Err(e) => finish_bot_turn(ctx, key, spec, &rt, String::new(), read_end_seq, (e, true)).await,
    }
}

/// Runs a single bot's turn in `key` and advances the room's parallel wave barrier.
pub(crate) async fn execute_single_bot_turn(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    bot_id: String,
    caller_actor: String,
) {
    let sk = key.storage_key();
    let bot_lock = lock_for_bot_in_room(&sk, &bot_id);
    let _guard = bot_lock.lock().await;
    let _fg = crate::upgrade::begin_foreground_run();

    let Ok((spec, rt)) = get_or_init_runtime(&ctx, &bot_id).await else {
        let _ = complete_wave_member(&ctx, &sk, &bot_id, &[], "", false).await;
        return;
    };
    let all_bots = registry_for(&ctx).bots.read().await.clone();
    let sess_opt = ctx.sessions.get_active(&key).await.ok().flatten();
    let topic_name = sess_opt.as_ref().and_then(|s| s.topic_name.clone());
    let meta = load_room_meta(&ctx.tuner_home, &sk)
        .unwrap_or_else(|| RoomMeta::new_1on1(&sk, &bot_id));
    let cursor = meta.bot_cursors.get(&bot_id).copied().unwrap_or(0);
    let (read_end_seq, unseen) = collect_unseen_for_bot(&ctx.tuner_home, &sk, &bot_id, cursor);
    if unseen.is_empty() {
        let _ = complete_wave_member(&ctx, &sk, &bot_id, &[], "", false).await;
        return;
    }
    let prompt = format_room_turn_prompt(
        topic_name.as_deref(),
        &meta.participants,
        &all_bots,
        &bot_id,
        &caller_actor,
        &unseen,
    );
    run_and_finish_bot_stream(ctx, key, spec, rt, meta, sess_opt, (read_end_seq, &prompt)).await;
}
