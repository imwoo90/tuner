//! # Virtual Office Wave Barrier Completion, Hop Brake & Interrupts (`office/runner_wave.rs`)
//!
//! ## Overview
//! Finalizes single-bot turn outputs into the room ledger, advances or halts parallel `@mention`
//! waves (`MAX_AUTONOMOUS_HOPS = 8`), and handles `/stop` interrupts across active specialist bots.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-wave, #hop-brake, #office-stop

use super::async_observer::{has_pending_bg_task_for_bot, set_async_desk_seat};
use super::bots::{BotWorkerRuntime, OfficeBotSpec};
use super::coordinator::{complete_wave_member, emit_office_updated, is_room_settled};
use super::mentions::parse_office_mentions;
use super::rooms::{append_room_message, load_room_meta, save_room_meta, RoomMeta};
use super::runner::launch_wave;
use super::{registry_for, WebAppCtx};
use crate::messenger::telegram::history::log_telegram_message;
use crate::messenger::web::api_files::filter_safe_preview_paths;
use crate::messenger::web::events::{emit_session_updated, WebEvent};
use crate::session::{data::SessionData, key::SessionKey};
use std::sync::Arc;

const MAX_AUTONOMOUS_HOPS: usize = 8;

fn update_meta_after_bot_turn(
    ctx: &WebAppCtx,
    sk: &str,
    spec: &OfficeBotSpec,
    sid: &str,
    next_seq: usize,
    mentioned_bots: &[String],
    mentions_owner: bool,
) {
    let mut meta = load_room_meta(&ctx.tuner_home, sk)
        .unwrap_or_else(|| RoomMeta::new_1on1(sk, &spec.id));
    meta.bot_cursors.insert(spec.id.clone(), next_seq);
    if !sid.is_empty() {
        let prov = SessionData::effective_provider(&spec.provider, &ctx.config.provider).to_string();
        meta.bot_sessions.entry(spec.id.clone()).or_default().insert(prov, sid.to_string());
    }
    for b in mentioned_bots {
        if !meta.participants.contains(b) {
            meta.participants.push(b.clone());
        }
    }
    if mentions_owner {
        meta.needs_owner_attention = true;
    }
    let _ = save_room_meta(&ctx.tuner_home, &meta);
}

/// Commits `spec`'s turn output, publishes `OfficeBotResult`, and advances the room wave barrier.
pub(crate) async fn finish_bot_turn(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    spec: OfficeBotSpec,
    rt: &BotWorkerRuntime,
    sid: String,
    read_end_seq: usize,
    (reply_txt, is_err): (String, bool),
) {
    let sk = key.storage_key();
    let all_bots = registry_for(&ctx).bots.read().await.clone();
    let parsed = if is_err { Default::default() } else { parse_office_mentions(&reply_txt, &all_bots, Some(&spec.id)) };
    let files = filter_safe_preview_paths(&ctx, &reply_txt);
    let entry = append_room_message(
        &ctx.tuner_home,
        &sk,
        "bot",
        Some((&spec.id, &spec.name, &spec.avatar)),
        &reply_txt,
        (&parsed.bots, parsed.mentions_owner),
        (!is_err, files.clone()),
    );
    if !sid.is_empty() {
        log_telegram_message(&rt.working_dir, &sid, (key.topic_id, None), "bot", None, &reply_txt, (!is_err, is_err.then_some(reply_txt.as_str())));
    }
    let next_seq = if read_end_seq == entry.seq { entry.seq + 1 } else { read_end_seq };
    update_meta_after_bot_turn(&ctx, &sk, &spec, &sid, next_seq, &parsed.bots, parsed.mentions_owner);
    ctx.events
        .publish(WebEvent::OfficeBotResult {
            session_key: sk.clone(),
            bot_id: spec.id.clone(),
            bot_name: spec.name,
            bot_avatar: spec.avatar,
            text: reply_txt.clone(),
            is_error: is_err,
            files,
            timestamp: entry.timestamp,
        })
        .await;
    let next_wave = complete_wave_member(&ctx, &sk, &spec.id, &parsed.bots, &reply_txt).await;
    if !is_err && has_pending_bg_task_for_bot(rt, &sid) {
        set_async_desk_seat(&ctx, &sk, &spec.id, Some("⏳ Waiting for background task...")).await;
    }
    advance_or_halt_wave(ctx, key, next_wave).await;
}

/// Commits an asynchronous background wakeup reply from `spec` into `key` and advances `@mentions`.
pub(crate) async fn commit_reactive_bot_turn(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    spec: OfficeBotSpec,
    rt: &BotWorkerRuntime,
    sid: &str,
    reply_txt: String,
    still_bg: bool,
) {
    if reply_txt.trim().is_empty() {
        return;
    }
    let sk = key.storage_key();
    let all_bots = registry_for(&ctx).bots.read().await.clone();
    let parsed = parse_office_mentions(&reply_txt, &all_bots, Some(&spec.id));
    let files = filter_safe_preview_paths(&ctx, &reply_txt);
    let entry = append_room_message(
        &ctx.tuner_home,
        &sk,
        "bot",
        Some((&spec.id, &spec.name, &spec.avatar)),
        &reply_txt,
        (&parsed.bots, parsed.mentions_owner),
        (true, files.clone()),
    );
    if !sid.is_empty() {
        log_telegram_message(&rt.working_dir, sid, (key.topic_id, None), "bot", None, &reply_txt, (true, None));
    }
    update_meta_after_bot_turn(&ctx, &sk, &spec, sid, entry.seq + 1, &parsed.bots, parsed.mentions_owner);
    ctx.events
        .publish(WebEvent::OfficeBotResult {
            session_key: sk.clone(),
            bot_id: spec.id.clone(),
            bot_name: spec.name,
            bot_avatar: spec.avatar,
            text: reply_txt,
            is_error: false,
            files,
            timestamp: entry.timestamp,
        })
        .await;
    let next_wave = if parsed.bots.is_empty() {
        None
    } else {
        Some(parsed.bots.into_iter().map(|t| (spec.id.clone(), t)).collect())
    };
    if still_bg {
        set_async_desk_seat(&ctx, &sk, &spec.id, Some("⏳ Waiting for background task...")).await;
    }
    advance_or_halt_wave(ctx, key, next_wave).await;
}

async fn emit_hop_limit_halt(ctx: &Arc<WebAppCtx>, sk: &str, sess_opt: Option<&SessionData>) {
    registry_for(ctx).live.lock().await.waves.remove(sk);
    let msg = format!(
        "Autonomous bot discussion reached the {MAX_AUTONOMOUS_HOPS}-round safety limit and paused for `@owner` review."
    );
    let entry = append_room_message(
        &ctx.tuner_home,
        sk,
        "system",
        None,
        &msg,
        (&[], true),
        (true, Vec::new()),
    );
    ctx.events
        .publish(WebEvent::OfficeBotResult {
            session_key: sk.to_string(),
            bot_id: "system".to_string(),
            bot_name: "Office Guard".to_string(),
            bot_avatar: "\u{26a0}\u{fe0f}".to_string(),
            text: msg,
            is_error: false,
            files: Vec::new(),
            timestamp: entry.timestamp,
        })
        .await;
    registry_for(ctx).settle_notify.notify_waiters();
    if let Some(s) = sess_opt {
        emit_session_updated(ctx, s, false, false).await;
    }
    emit_office_updated(ctx).await;
}

async fn advance_or_halt_wave(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    next_wave: Option<Vec<(String, String)>>,
) {
    let sk = key.storage_key();
    let sess_opt = ctx.sessions.get_active(&key).await.ok().flatten();
    let Some(pairs) = next_wave else {
        if is_room_settled(&ctx, &sk).await {
            if let Some(mut meta) = load_room_meta(&ctx.tuner_home, &sk)
                && meta.bot_only
                && !meta.needs_owner_attention
                && !meta.archived
            {
                meta.archived = true;
                let _ = save_room_meta(&ctx.tuner_home, &meta);
            }
            if let Some(ref s) = sess_opt {
                let _ = ctx.sessions.update_session(s).await;
                emit_session_updated(&ctx, s, false, false).await;
            }
        }
        return;
    };
    let mut meta = load_room_meta(&ctx.tuner_home, &sk)
        .unwrap_or_else(|| RoomMeta::new_1on1(&sk, "default"));
    meta.autonomous_hops += 1;
    if meta.autonomous_hops > MAX_AUTONOMOUS_HOPS {
        meta.needs_owner_attention = true;
        let _ = save_room_meta(&ctx.tuner_home, &meta);
        emit_hop_limit_halt(&ctx, &sk, sess_opt.as_ref()).await;
        return;
    }
    let _ = save_room_meta(&ctx.tuner_home, &meta);
    let primary_caller = pairs[0].0.clone();
    let targets: Vec<String> = pairs.into_iter().map(|(_, t)| t).collect();
    launch_wave(
        ctx,
        key,
        sess_opt.and_then(|s| s.topic_name),
        primary_caller,
        targets,
        "Follow-up @mention".to_string(),
    )
    .await;
}

/// Soft-interrupts any active specialist bot wave in `key` when the user invokes `/stop`.
pub async fn interrupt_office_room(ctx: &Arc<WebAppCtx>, key: &SessionKey) -> bool {
    let sk = key.storage_key();
    let reg = registry_for(ctx);
    let active_bots: Vec<String> = {
        let mut live = reg.live.lock().await;
        let Some(mut wave) = live.waves.remove(&sk) else {
            return false;
        };
        wave.deferred_next.clear();
        for b in &wave.in_flight {
            if let Some(runs) = live.desk_runs.get_mut(b) {
                runs.remove(&sk);
                if runs.is_empty() {
                    live.desk_runs.remove(b);
                }
            }
        }
        for link in &mut live.links {
            if link.session_key == sk {
                link.in_flight = false;
            }
        }
        wave.in_flight.into_iter().collect()
    };
    let rts: Vec<Arc<BotWorkerRuntime>> = {
        let g = reg.runtimes.lock().await;
        active_bots.iter().filter_map(|b| g.get(b).cloned()).collect()
    };
    for rt in rts {
        let _ = rt.cli.sessions.interrupt(rt.slot_cid, key.topic_id).await;
        let _ = crate::cli::claude::interrupt_session(rt.slot_cid, key.topic_id).await;
        let _ = crate::cli::codex::interrupt_session(rt.slot_cid, key.topic_id).await;
    }
    reg.settle_notify.notify_waiters();
    emit_office_updated(ctx).await;
    !active_bots.is_empty()
}
