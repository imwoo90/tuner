//! # Virtual Office Room Entry & Parallel Wave Dispatcher (`office/runner.rs`)
//!
//! ## Overview
//! Routes Web prompts containing specialist/multi-bot `@mentions` or belonging to Virtual Office
//! rooms into the room ledger and launches parallel `@mention` execution waves via [`super::runner_exec`].
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-runner, #room-dispatch, #wave-fanout

use super::coordinator::{emit_office_updated, register_wave_start};
use super::mentions::parse_office_mentions;
use super::rooms::{append_room_message, has_office_room, load_room_meta, save_room_meta, RoomMeta};
use super::runner_exec::execute_single_bot_turn;
use super::{registry_for, WebAppCtx};
use crate::messenger::telegram::media::inject_pre_downloaded_files;
use crate::messenger::web::api_files::filter_safe_preview_paths;
use crate::messenger::web::events::{emit_session_updated, WebEvent};
use crate::session::key::SessionKey;
use chrono::Utc;
use std::sync::Arc;

/// Returns `true` when `key` or `raw_text` requires multi-bot / specialist Virtual Office routing.
pub async fn should_route_via_office(ctx: &WebAppCtx, key: &SessionKey, raw_text: &str) -> bool {
    if key.transport == "tg" {
        return false;
    }
    if has_office_room(&ctx.tuner_home, key) {
        return true;
    }
    let bots = registry_for(ctx).bots.read().await.clone();
    let parsed = parse_office_mentions(raw_text, &bots, None);
    !parsed.bots.is_empty()
}

async fn drain_pending_files(ctx: &WebAppCtx, key: &SessionKey, extra: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let _ = ctx
        .sessions
        .mutate_session(key, None, |cur| {
            if cur.pending_attachments.is_empty() {
                return false;
            }
            out = std::mem::take(&mut cur.pending_attachments);
            true
        })
        .await;
    for f in extra {
        if !f.trim().is_empty() && !out.contains(f) {
            out.push(f.clone());
        }
    }
    out
}

/// Handles a human owner message inside a Virtual Office room (1:1 specialist or multi-bot).
pub async fn dispatch_human_turn_in_office(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    raw_text: String,
    extra_files: Vec<String>,
) {
    let Ok(Some(sess)) = ctx.sessions.get_active(&key).await else {
        return;
    };
    let sk = key.storage_key();
    let bots = registry_for(&ctx).bots.read().await.clone();
    let parsed = parse_office_mentions(&raw_text, &bots, None);
    let mut meta = load_room_meta(&ctx.tuner_home, &sk).unwrap_or_else(|| RoomMeta::new_1on1(&sk, "default"));
    meta.needs_owner_attention = false;
    meta.archived = false;
    meta.bot_only = false;
    meta.autonomous_hops = 0;
    if !meta.participants.iter().any(|p| p == "owner") {
        meta.participants.insert(0, "owner".to_string());
    }
    for mentioned in &parsed.bots {
        if !meta.participants.contains(mentioned) {
            meta.participants.push(mentioned.clone());
        }
    }
    let targets = if !parsed.bots.is_empty() { parsed.bots.clone() } else { vec![meta.owner_bot_id.clone()] };
    let _ = save_room_meta(&ctx.tuner_home, &meta);

    let files = drain_pending_files(&ctx, &key, &extra_files).await;
    let mut full_user_text = raw_text.trim().to_string();
    inject_pre_downloaded_files(&mut full_user_text, &files);

    append_room_message(&ctx.tuner_home, &sk, "user", None, &raw_text, (&parsed.bots, false), (true, files));
    ctx.events
        .publish(WebEvent::UserMessage {
            session_key: sk,
            source: "web".to_string(),
            text: raw_text,
            timestamp: Utc::now().to_rfc3339(),
        })
        .await;
    emit_session_updated(&ctx, &sess, true, false).await;
    launch_wave(ctx, key, sess.topic_name, "owner".to_string(), targets, full_user_text).await;
}

fn commit_seed_meta(
    ctx: &WebAppCtx,
    sk: &str,
    sender_bot_id: &str,
    mentioned: &[String],
    mentions_owner: bool,
    next_seq: usize,
) -> Result<(), String> {
    let mut meta = load_room_meta(&ctx.tuner_home, sk)
        .unwrap_or_else(|| RoomMeta::new_room(sk, sender_bot_id, vec![sender_bot_id.to_string()], true));
    if !meta.participants.iter().any(|p| p == sender_bot_id) {
        meta.participants.push(sender_bot_id.to_string());
    }
    for b in mentioned {
        if !meta.participants.contains(b) {
            meta.participants.push(b.clone());
        }
    }
    if mentions_owner {
        meta.needs_owner_attention = true;
    }
    meta.bot_cursors.insert(sender_bot_id.to_string(), next_seq);
    save_room_meta(&ctx.tuner_home, &meta)
}

/// Starts a bot-initiated message in `key` (e.g. via `tuner --office discuss` or `/office/rooms`).
pub async fn dispatch_bot_seed_message(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    sender_bot_id: String,
    raw_text: String,
) -> Result<(), String> {
    let sess = ctx.sessions.get_active(&key).await?.ok_or_else(|| "Room session not found".to_string())?;
    let sk = key.storage_key();
    let bots = registry_for(&ctx).bots.read().await.clone();
    let sender_spec = bots
        .iter()
        .find(|b| b.id == sender_bot_id)
        .cloned()
        .ok_or_else(|| format!("Unknown sender bot `{sender_bot_id}`"))?;
    let parsed = parse_office_mentions(&raw_text, &bots, Some(&sender_bot_id));
    let entry = append_room_message(
        &ctx.tuner_home,
        &sk,
        "bot",
        Some((&sender_spec.id, &sender_spec.name, &sender_spec.avatar)),
        &raw_text,
        (&parsed.bots, parsed.mentions_owner),
        (true, filter_safe_preview_paths(&ctx, &raw_text)),
    );
    commit_seed_meta(&ctx, &sk, &sender_bot_id, &parsed.bots, parsed.mentions_owner, entry.seq + 1)?;
    ctx.events
        .publish(WebEvent::OfficeBotResult {
            session_key: sk,
            bot_id: sender_spec.id,
            bot_name: sender_spec.name,
            bot_avatar: sender_spec.avatar,
            text: raw_text.clone(),
            is_error: false,
            files: entry.files,
            timestamp: entry.timestamp,
        })
        .await;
    if !parsed.bots.is_empty() {
        emit_session_updated(&ctx, &sess, true, false).await;
        launch_wave(ctx, key, sess.topic_name, sender_bot_id, parsed.bots, raw_text).await;
    } else {
        emit_office_updated(&ctx).await;
    }
    Ok(())
}

/// Registers and spawns a parallel wave of `targets` in `key`.
pub(crate) fn launch_wave<'a>(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    topic_name: Option<String>,
    caller: String,
    targets: Vec<String>,
    preview_src: String,
) -> futures::future::BoxFuture<'a, ()> {
    Box::pin(async move {
        if targets.is_empty() {
            return;
        }
        let sk = key.storage_key();
        register_wave_start(&ctx, &sk, topic_name, &caller, &targets, &preview_src).await;
        for bot_id in targets {
            let (ctx_bg, key_bg, caller_bg) = (ctx.clone(), key.clone(), caller.clone());
            tokio::spawn(async move {
                execute_single_bot_turn(ctx_bg, key_bg, bot_id, caller_bg).await;
            });
        }
    })
}
