//! # Virtual Office State & Specialist Bot CRUD Endpoints (`office/api_bots.rs`)
//!
//! ## Overview
//! Handles `GET /dashboard/api/office/state` and specialist bot creation, updates, and deletion
//! under `/dashboard/api/office/bots`, verifying either browser CSRF auth or loopback IPC tokens.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-api-bots, #bot-crud, #ipc-auth

use crate::messenger::web::auth_http::{json_err, require_auth, require_mutation_auth};
use crate::messenger::web::{resolve_ctx, WebAppCtx};
use crate::office::bots::{ensure_bot_workspace, save_bots_atomic, validate_bot_id, OfficeBotSpec};
use crate::office::coordinator::{build_office_state_json, emit_office_updated};
use crate::office::registry_for;
use crate::session::data::SessionData;
use axum::{
    extract::Path,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use chrono::Utc;
use serde::Deserialize;
use std::sync::Arc;

pub(crate) fn verify_loopback_office_token(ctx: &WebAppCtx, headers: &HeaderMap) -> bool {
    let Some(provided) = headers.get("x-tuner-office-token").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let expected = &registry_for(ctx).ipc_token;
    if provided.len() != expected.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&a, &b) in provided.as_bytes().iter().zip(expected.as_bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

pub(crate) async fn require_web_or_ipc_read(
    ctx: &Arc<WebAppCtx>,
    headers: &HeaderMap,
) -> Result<(), Box<Response>> {
    if verify_loopback_office_token(ctx, headers) {
        return Ok(());
    }
    require_auth(ctx, headers).await.map(|_| ())
}

pub(crate) async fn require_web_or_ipc_write(
    ctx: &Arc<WebAppCtx>,
    headers: &HeaderMap,
) -> Result<(), Box<Response>> {
    if verify_loopback_office_token(ctx, headers) {
        return Ok(());
    }
    require_mutation_auth(ctx, headers).await.map(|_| ())
}

/// Returns live desk occupancy, active inter-desk links, and room metadata (`GET /dashboard/api/office/state`).
pub async fn handle_get_office_state(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_web_or_ipc_read(&ctx, &headers).await {
        return *r;
    }
    Json(build_office_state_json(&ctx).await).into_response()
}

/// Payload for `POST /dashboard/api/office/bots`.
#[derive(Deserialize)]
pub struct CreateBotPayload {
    /// Unique lowercase bot slug (`marketing`, `dev`, etc.).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Role / title description.
    #[serde(default)]
    pub role: String,
    /// Single emoji avatar.
    #[serde(default)]
    pub avatar: String,
    /// Default CLI provider.
    pub provider: Option<String>,
    /// Default model identifier.
    pub model: Option<String>,
    /// Optional default reasoning effort.
    pub effort: Option<String>,
    /// Optional role instructions.
    #[serde(default)]
    pub persona_prompt: String,
    /// Optional `@mention` aliases.
    #[serde(default)]
    pub aliases: Vec<String>,
}

fn build_spec_from_create(ctx: &WebAppCtx, p: CreateBotPayload, id: String) -> OfficeBotSpec {
    let prov = p
        .provider
        .as_deref()
        .and_then(SessionData::canonical_provider)
        .unwrap_or_else(|| SessionData::effective_provider(&ctx.config.provider, "antigravity"));
    let model = p
        .model
        .as_deref()
        .filter(|m| !m.trim().is_empty())
        .and_then(|m| SessionData::canonicalize_model_for_provider(prov, m))
        .unwrap_or_else(|| SessionData::default_model_for_provider(prov, ctx.config.model.as_deref()));
    OfficeBotSpec {
        id,
        name: p.name.trim().to_string(),
        role: if p.role.trim().is_empty() { "Specialist Bot".to_string() } else { p.role.trim().to_string() },
        avatar: if p.avatar.trim().is_empty() { "\u{1f9d1}\u{200d}\u{1f4bb}".to_string() } else { p.avatar.trim().to_string() },
        provider: prov.to_string(),
        model,
        effort: p.effort.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()),
        persona_prompt: p.persona_prompt.trim().to_string(),
        aliases: p.aliases.into_iter().map(|a| a.trim().trim_start_matches('@').to_string()).filter(|a| !a.is_empty()).collect(),
        is_secretary: false,
        created_at: Utc::now().to_rfc3339(),
    }
}

/// Hires a new specialist bot with an isolated profile workspace (`POST /dashboard/api/office/bots`).
pub async fn handle_create_bot(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Json(payload): Json<CreateBotPayload>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_web_or_ipc_write(&ctx, &headers).await {
        return *r;
    }
    let id = match validate_bot_id(&payload.id) {
        Ok(v) => v,
        Err(msg) => return json_err(StatusCode::BAD_REQUEST, &msg),
    };
    if payload.name.trim().is_empty() {
        return json_err(StatusCode::BAD_REQUEST, "Bot display name is required");
    }
    let spec = build_spec_from_create(&ctx, payload, id.clone());
    let reg = registry_for(&ctx);
    let mut bots = reg.bots.write().await;
    if bots.iter().any(|b| b.id == id) {
        return json_err(StatusCode::CONFLICT, &format!("Bot `{id}` already exists"));
    }
    if let Err(e) = ensure_bot_workspace(&ctx.tuner_home, &spec) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    bots.push(spec.clone());
    if let Err(e) = save_bots_atomic(&ctx.tuner_home, &bots) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    drop(bots);
    emit_office_updated(&ctx).await;
    (StatusCode::CREATED, Json(spec)).into_response()
}

/// Payload for `PATCH /dashboard/api/office/bots/:bot_id`.
#[derive(Deserialize)]
pub struct UpdateBotPayload {
    /// Updated display name.
    pub name: Option<String>,
    /// Updated role title.
    pub role: Option<String>,
    /// Updated emoji avatar.
    pub avatar: Option<String>,
    /// Updated default CLI provider.
    pub provider: Option<String>,
    /// Updated default model.
    pub model: Option<String>,
    /// Updated default effort.
    pub effort: Option<String>,
    /// Updated persona instructions.
    pub persona_prompt: Option<String>,
    /// Updated `@mention` aliases.
    pub aliases: Option<Vec<String>>,
}

fn apply_bot_patch(bot: &mut OfficeBotSpec, payload: UpdateBotPayload) {
    if let Some(n) = payload.name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        bot.name = n;
    }
    if let Some(r) = payload.role.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        bot.role = r;
    }
    if let Some(av) = payload.avatar.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        bot.avatar = av;
    }
    if let Some(raw_p) = payload.provider.as_deref().and_then(SessionData::canonical_provider) {
        bot.provider = raw_p.to_string();
        bot.model = SessionData::default_model_for_provider(raw_p, Some(&bot.model));
    }
    if let Some(raw_m) = payload.model.as_deref().filter(|s| !s.trim().is_empty())
        && let Some(canon_m) = SessionData::canonicalize_model_for_provider(&bot.provider, raw_m)
    {
        bot.model = canon_m;
    }
    if let Some(eff) = payload.effort {
        let trimmed = eff.trim().to_lowercase();
        bot.effort = (!trimmed.is_empty()).then_some(trimmed);
    }
    if let Some(pp) = payload.persona_prompt {
        bot.persona_prompt = pp.trim().to_string();
    }
    if let Some(al) = payload.aliases {
        bot.aliases = al.into_iter().map(|a| a.trim().trim_start_matches('@').to_string()).filter(|a| !a.is_empty()).collect();
    }
}

/// Updates an existing office bot (`PATCH /dashboard/api/office/bots/:bot_id`).
pub async fn handle_update_bot(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Path(bot_id): Path<String>,
    Json(payload): Json<UpdateBotPayload>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_web_or_ipc_write(&ctx, &headers).await {
        return *r;
    }
    let reg = registry_for(&ctx);
    let mut bots = reg.bots.write().await;
    let Some(bot) = bots.iter_mut().find(|b| b.id == bot_id) else {
        return json_err(StatusCode::NOT_FOUND, "Bot not found");
    };
    apply_bot_patch(bot, payload);
    let updated = bot.clone();
    let _ = ensure_bot_workspace(&ctx.tuner_home, &updated);
    if let Err(e) = save_bots_atomic(&ctx.tuner_home, &bots) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    drop(bots);
    reg.runtimes.lock().await.remove(&bot_id);
    emit_office_updated(&ctx).await;
    Json(updated).into_response()
}

/// Removes a specialist bot from the roster (`DELETE /dashboard/api/office/bots/:bot_id`).
pub async fn handle_delete_bot(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Path(bot_id): Path<String>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_web_or_ipc_write(&ctx, &headers).await {
        return *r;
    }
    if bot_id == "default" {
        return json_err(StatusCode::BAD_REQUEST, "Default executive secretary bot cannot be deleted");
    }
    let reg = registry_for(&ctx);
    let mut bots = reg.bots.write().await;
    let before = bots.len();
    bots.retain(|b| b.id != bot_id);
    if bots.len() == before {
        return json_err(StatusCode::NOT_FOUND, "Bot not found");
    }
    if let Err(e) = save_bots_atomic(&ctx.tuner_home, &bots) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    drop(bots);
    if let Some(rt) = reg.runtimes.lock().await.remove(&bot_id) {
        rt.cli.sessions.terminate_all().await;
    }
    emit_office_updated(&ctx).await;
    Json(serde_json::json!({ "ok": true, "deleted": bot_id })).into_response()
}
