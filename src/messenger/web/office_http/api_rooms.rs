//! # Virtual Office Room Creation & Autonomous Discussion Endpoints (`office/api_rooms.rs`)
//!
//! ## Overview
//! Exposes `POST /dashboard/api/office/rooms` and `POST /dashboard/api/office/discuss` for
//! opening 1:1 specialist rooms, multi-bot rooms, and autonomous bot-only back-office discussions
//! with optional wave-settlement awaiting.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-api-rooms, #bot-only-room, #discuss-endpoint

use super::api_bots::require_web_or_ipc_write;
use crate::messenger::web::api_sessions::build_session_summary;
use crate::messenger::web::auth_http::json_err;
use crate::messenger::web::events::emit_session_updated;
use crate::messenger::web::{resolve_ctx, WebAppCtx};
use crate::office::bots::OfficeBotSpec;
use crate::office::coordinator::{emit_office_updated, is_room_settled};
use crate::office::registry_for;
use crate::office::rooms::{read_room_messages, save_room_meta, RoomMeta};
use crate::office::runner::{dispatch_bot_seed_message, dispatch_human_turn_in_office};
use crate::session::key::SessionKey;
use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::Deserialize;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn default_true() -> bool {
    true
}

fn default_wait_secs() -> u64 {
    180
}

/// Payload for `POST /dashboard/api/office/rooms`.
#[derive(Deserialize)]
pub struct CreateOfficeRoomPayload {
    /// Optional room display title.
    pub topic_name: Option<String>,
    /// Moderator / primary bot ID (`"default"` fallback).
    pub owner_bot_id: Option<String>,
    /// Participating bot IDs.
    #[serde(default)]
    pub bot_ids: Vec<String>,
    /// When `false`, creates a bot-only back-office room without `"owner"` in `participants`.
    #[serde(default = "default_true")]
    pub include_owner: bool,
    /// Optional initial message dispatched immediately.
    pub initial_message: Option<String>,
}

fn resolve_room_participants(
    bots: &[OfficeBotSpec],
    owner_opt: Option<&str>,
    bot_ids: &[String],
    include_owner: bool,
) -> (String, Vec<String>) {
    let owner_bot_id = owner_opt
        .filter(|id| bots.iter().any(|b| b.id == *id))
        .or_else(|| bot_ids.first().map(String::as_str).filter(|id| bots.iter().any(|b| b.id == *id)))
        .unwrap_or("default")
        .to_string();
    let mut parts = Vec::new();
    if include_owner {
        parts.push("owner".to_string());
    }
    parts.push(owner_bot_id.clone());
    for bid in bot_ids {
        if bots.iter().any(|b| b.id == *bid) && !parts.contains(bid) {
            parts.push(bid.clone());
        }
    }
    (owner_bot_id, parts)
}

fn spawn_room_initial_message(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    owner_bot_id: String,
    include_owner: bool,
    initial_message: Option<String>,
) {
    let Some(init_txt) = initial_message.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return;
    };
    tokio::spawn(async move {
        if include_owner {
            dispatch_human_turn_in_office(ctx, key, init_txt, Vec::new()).await;
        } else {
            let _ = dispatch_bot_seed_message(ctx, key, owner_bot_id, init_txt).await;
        }
    });
}

/// Creates a 1:1 specialist room, multi-bot group room, or bot-only room (`POST /dashboard/api/office/rooms`).
pub async fn handle_create_office_room(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Json(payload): Json<CreateOfficeRoomPayload>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_web_or_ipc_write(&ctx, &headers).await {
        return *r;
    }
    let bots = registry_for(&ctx).bots.read().await.clone();
    let (owner_bot_id, participants) = resolve_room_participants(
        &bots,
        payload.owner_bot_id.as_deref(),
        &payload.bot_ids,
        payload.include_owner,
    );
    let owner_spec = bots.iter().find(|b| b.id == owner_bot_id).cloned();
    let prov = owner_spec.as_ref().map(|b| b.provider.as_str()).unwrap_or("antigravity");
    let model = owner_spec.as_ref().map(|b| b.model.as_str()).unwrap_or("gemini-4-neon");
    let eff = owner_spec.as_ref().and_then(|b| b.effort.as_deref());
    let title = payload.topic_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

    let sess = match ctx.sessions.create_web_session(title, prov, model, eff).await {
        Ok(s) => s,
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };
    let sk = sess.session_key().storage_key();
    let meta = RoomMeta::new_room(&sk, &owner_bot_id, participants, !payload.include_owner);
    if let Err(e) = save_room_meta(&ctx.tuner_home, &meta) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    emit_session_updated(&ctx, &sess, false, false).await;
    emit_office_updated(&ctx).await;
    spawn_room_initial_message(ctx.clone(), sess.session_key(), owner_bot_id, payload.include_owner, payload.initial_message);
    (StatusCode::CREATED, Json(build_session_summary(&ctx, &sess).await)).into_response()
}

/// Payload for `POST /dashboard/api/office/discuss` (`tuner --office discuss`).
#[derive(Deserialize)]
pub struct OfficeDiscussPayload {
    /// Initiating bot ID (`default`, `marketing`, etc.).
    pub from_bot: String,
    /// Optional existing room `session_key`; creates a fresh bot-only room when omitted.
    pub session_key: Option<String>,
    /// Invited colleague bot IDs when creating a new room.
    #[serde(default)]
    pub with_bots: Vec<String>,
    /// Optional room title.
    pub title: Option<String>,
    /// Message text containing `@mentions`.
    pub message: String,
    /// When `true`, awaits room settlement up to `timeout_secs` and returns the full transcript.
    #[serde(default = "default_true")]
    pub wait: bool,
    /// Maximum wait duration in seconds (`1..=300`, default `180`).
    #[serde(default = "default_wait_secs")]
    pub timeout_secs: u64,
}

async fn resolve_or_create_discuss_room(
    ctx: &Arc<WebAppCtx>,
    bots: &[OfficeBotSpec],
    payload: &OfficeDiscussPayload,
) -> Result<SessionKey, (StatusCode, String)> {
    if let Some(ref raw_sk) = payload.session_key {
        return raw_sk
            .parse::<SessionKey>()
            .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid session_key".to_string()));
    }
    let mut parts = vec![payload.from_bot.clone()];
    for b in &payload.with_bots {
        if bots.iter().any(|x| x.id == *b) && !parts.contains(b) {
            parts.push(b.clone());
        }
    }
    let title = payload.title.clone().or_else(|| Some(format!("Office · {}", parts.join(" × "))));
    let sess = ctx
        .sessions
        .create_web_session(title, "antigravity", "gemini-4-neon", Some("medium"))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let sk = sess.session_key().storage_key();
    let meta = RoomMeta::new_room(&sk, &payload.from_bot, parts, true);
    let _ = save_room_meta(&ctx.tuner_home, &meta);
    emit_session_updated(ctx, &sess, true, false).await;
    Ok(sess.session_key())
}

async fn wait_until_room_settles(ctx: &WebAppCtx, sk: &str, timeout_secs: u64) {
    let reg = registry_for(ctx);
    let timeout = Duration::from_secs(timeout_secs.clamp(1, 300));
    let start = Instant::now();
    while start.elapsed() < timeout {
        let notified = reg.settle_notify.notified();
        if is_room_settled(ctx, sk).await {
            break;
        }
        let rem = timeout.saturating_sub(start.elapsed());
        let _ = tokio::time::timeout(rem.min(Duration::from_millis(500)), notified).await;
    }
}

/// Opens or continues a bot-to-bot room and optionally waits for `@mention` convergence.
pub async fn handle_office_discuss(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Json(payload): Json<OfficeDiscussPayload>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_web_or_ipc_write(&ctx, &headers).await {
        return *r;
    }
    if payload.message.trim().is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "message is required");
    }
    let bots = registry_for(&ctx).bots.read().await.clone();
    if !bots.iter().any(|b| b.id == payload.from_bot) {
        return json_err(StatusCode::BAD_REQUEST, &format!("Unknown from_bot `{}`", payload.from_bot));
    }
    let key = match resolve_or_create_discuss_room(&ctx, &bots, &payload).await {
        Ok(k) => k,
        Err((code, msg)) => return json_err(code, &msg),
    };
    let sk = key.storage_key();
    if let Err(e) = dispatch_bot_seed_message(ctx.clone(), key, payload.from_bot, payload.message).await {
        return json_err(StatusCode::BAD_REQUEST, &e);
    }
    if payload.wait {
        wait_until_room_settles(&ctx, &sk, payload.timeout_secs).await;
    }
    let messages = read_room_messages(&ctx.tuner_home, &sk);
    let settled = is_room_settled(&ctx, &sk).await;
    Json(serde_json::json!({
        "ok": true,
        "session_key": sk,
        "settled": settled,
        "messages": messages
    }))
    .into_response()
}
