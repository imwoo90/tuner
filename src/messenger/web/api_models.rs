//! # Web Dashboard Model & Slash Command Catalog (`api_models.rs`)
//!
//! ## Overview
//! Queries live CLI model discovery catalogs, groups variants with supported reasoning
//! effort levels, and exposes provider-specific slash command metadata for `/dashboard/api/models`.
//!
//! ## Search Tags
//! #model-catalog, #effort-levels, #slash-commands, #provider-models

use super::auth_http::require_auth;
use super::{resolve_ctx, WebAppCtx};
use crate::messenger::telegram::callbacks_effort::{
    discover_models_with_default, group_discovered_models,
};
use crate::messenger::telegram::commands_registry::workflow_commands_for_provider;
use crate::messenger::telegram::reply_directives::session_supports_effort;
use crate::session::data::SessionData;
use axum::{
    extract::Query,
    http::HeaderMap,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::Deserialize;
use std::sync::Arc;

/// Query parameters for `GET /dashboard/api/models`.
#[derive(Deserialize)]
pub struct ModelsQuery {
    /// Provider name (`antigravity`, `claude`, `codex`).
    pub provider: Option<String>,
}

const WEB_CORE_SESSION_COMMANDS: &[(&str, &str, &str)] = &[
    ("new", "Start a fresh conversation session", "builtin"),
    ("compact", "Condense conversation history to free context", "workflow"),
    ("stop", "Cancel active CLI processes in chat", "builtin"),
];

const WEB_AGY_EXTRA_COMMANDS: &[(&str, &str)] = &[
    ("browser", "Run interactive web browsing & UI verification workflow"),
    ("schedule", "Schedule a one-time timer or recurring instruction"),
];

fn build_slash_catalog(prov: &str) -> Vec<serde_json::Value> {
    let mut cmds = Vec::new();
    for &(cmd, desc, kind) in WEB_CORE_SESSION_COMMANDS {
        cmds.push(serde_json::json!({ "command": cmd, "description": desc, "kind": kind }));
    }
    for &(raw_cmd, desc) in workflow_commands_for_provider(prov) {
        let cmd = match raw_cmd {
            "grill_me" => "grill-me",
            "security_review" => "security-review",
            "deep_research" => "deep-research",
            "code_review" => "code-review",
            other => other,
        };
        if !cmds.iter().any(|c| c.get("command").and_then(|v| v.as_str()) == Some(cmd)) {
            cmds.push(serde_json::json!({ "command": cmd, "description": desc, "kind": "workflow" }));
        }
    }
    if prov == "antigravity" {
        for &(cmd, desc) in WEB_AGY_EXTRA_COMMANDS {
            if !cmds.iter().any(|c| c.get("command").and_then(|v| v.as_str()) == Some(cmd)) {
                cmds.push(serde_json::json!({ "command": cmd, "description": desc, "kind": "workflow" }));
            }
        }
    }
    cmds
}

/// Returns the per-model default reasoning effort for `(provider, model)`, or `None` when fixed.
pub(crate) fn default_effort_for_provider_model(provider: &str, model: &str) -> Option<String> {
    let prov = SessionData::canonical_provider(provider).unwrap_or("antigravity");
    if !session_supports_effort(prov, model) {
        return None;
    }
    match prov {
        "claude" => Some("high".to_string()),
        "codex" => Some("medium".to_string()),
        _ => crate::cli::antigravity::model_spec::default_effort_for_model(model),
    }
}

/// Lists discovered models, effort levels, and slash commands (`GET /dashboard/api/models`).
pub async fn handle_list_models(
    ext: Option<Extension<Arc<WebAppCtx>>>,
    headers: HeaderMap,
    Query(q): Query<ModelsQuery>,
) -> Response {
    let ctx = match resolve_ctx(ext) {
        Ok(c) => c,
        Err(r) => return *r,
    };
    if let Err(r) = require_auth(&ctx, &headers).await {
        return *r;
    }
    let prov = SessionData::effective_provider(q.provider.as_deref().unwrap_or(""), &ctx.config.provider);
    let raw_models = discover_models_with_default(&ctx.cli, prov).await;
    let grouped = group_discovered_models(&raw_models);
    let entries: Vec<serde_json::Value> = grouped
        .into_iter()
        .map(|(model, mut efforts)| {
            if efforts.is_empty() && session_supports_effort(prov, &model) {
                efforts = match prov {
                    "claude" => ["low", "medium", "high", "xhigh", "max"].map(str::to_string).to_vec(),
                    "codex" => ["minimal", "low", "medium", "high", "xhigh"].map(str::to_string).to_vec(),
                    _ => crate::cli::antigravity::AntigravityCli::supported_efforts_for_model(&model),
                };
            }
            let def_eff = default_effort_for_provider_model(prov, &model)
                .filter(|e| efforts.iter().any(|x| x == e));
            serde_json::json!({ "model": model, "efforts": efforts, "default_effort": def_eff })
        })
        .collect();
    let commands = build_slash_catalog(prov);
    Json(serde_json::json!({ "provider": prov, "models": entries, "commands": commands })).into_response()
}

/// Validates and canonicalizes optional `(model, effort)` inputs for `eff_prov`.
pub fn validate_model_and_effort(
    eff_prov: &str,
    model_opt: Option<&str>,
    effort_opt: Option<&str>,
) -> Result<(Option<String>, Option<String>), String> {
    let target_model = match model_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(
            SessionData::canonicalize_model_for_provider(eff_prov, raw)
                .ok_or_else(|| format!("Model `{raw}` is incompatible with `{eff_prov}`"))?,
        ),
        None => None,
    };
    let clean_eff = match effort_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let low = raw.to_ascii_lowercase();
            if !crate::messenger::telegram::commands_model::is_valid_effort_level(&low) {
                return Err(format!("Invalid effort level `{raw}`"));
            }
            Some(low)
        }
        None => None,
    };
    Ok((target_model, clean_eff))
}

/// Switches `sess` to `raw_prov` if specified and different from the current effective provider.
pub async fn maybe_switch_provider_patch(
    ctx: &WebAppCtx,
    key: &crate::session::key::SessionKey,
    sess: &mut SessionData,
    raw_prov: Option<&str>,
) -> Result<(), &'static str> {
    let Some(raw_p) = raw_prov else {
        return Ok(());
    };
    let Some(target_p) = SessionData::canonical_provider(raw_p) else {
        return Err("Unknown provider");
    };
    let cur_p = SessionData::effective_provider(&sess.provider, &ctx.config.provider);
    if cur_p != target_p {
        let _ = crate::messenger::telegram::commands_provider::switch_session_provider(
            target_p,
            &ctx.config,
            &ctx.sessions,
            &ctx.cli,
            sess,
        )
        .await;
        if key.transport == "tg"
            && let Some(bot) = ctx.bot_clone().await
        {
            crate::messenger::telegram::commands_registry::update_chat_commands_for_provider(
                &bot,
                teloxide::types::ChatId(key.chat_id),
                target_p,
            )
            .await;
        }
    }
    Ok(())
}
