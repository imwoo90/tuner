//! # Composer Config & Built-in Slash Execution (`state/slash_ops.rs`)
//!
//! ## Overview
//! Updates Draft or active session `provider`/`model`/`effort` configuration and executes
//! client-side slash commands (`/usage`, `/cron`, `/vault`, `/auth`, `/security`, `/status`,
//! `/provider`, `/model`, `/effort`, `/lang`, `/new`, `/stop`, `/help`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #slash-ops, #composer-config, #builtin-commands

use crate::api::http::api_mutate_json;
use crate::i18n::{describe_slash_command, t, t_vars};
use crate::state::AppState;
use crate::state::actions::{ensure_models_loaded, load_sessions};
use crate::state::chat_actions::{
    append_local_notice, open_inspector_tab, reset_current_session, stop_current_session,
    switch_ui_lang,
};
use crate::utils::dom::focus_by_id;
use dioxus::prelude::*;
use tuner_proto::dto::SessionSummaryDto;

async fn update_draft_config(
    mut state: AppState,
    provider: Option<String>,
    model: Option<String>,
    effort: Option<String>,
) {
    if let Some(p) = provider {
        {
            let mut d = state.draft.write();
            d.provider = p.clone();
            d.model.clear();
            d.effort.clear();
        }
        ensure_models_loaded(state, &p).await;
    }
    if let Some(m) = model {
        let prov = state.draft.peek().provider.clone();
        let me = state.auth_me.peek().clone();
        let opt = state
            .models_by_provider
            .peek()
            .get(&prov)
            .and_then(|list| list.iter().find(|x| x.model == m))
            .cloned();
        let effs = opt.as_ref().map(|x| x.efforts.clone()).unwrap_or_default();
        let mut d = state.draft.write();
        d.model = m;
        if effs.is_empty() {
            d.effort.clear();
        } else if !d.effort.is_empty() && !effs.contains(&d.effort) {
            d.effort = crate::state::boot::clamp_effort_to_supported(&d.effort, &effs)
                .unwrap_or_else(|| {
                    crate::state::boot::preferred_effort_for_model(
                        &me,
                        &prov,
                        &d.model,
                        opt.as_ref(),
                        &effs,
                    )
                });
        } else if d.effort.is_empty() {
            d.effort = crate::state::boot::preferred_effort_for_model(
                &me,
                &prov,
                &d.model,
                opt.as_ref(),
                &effs,
            );
        }
    }
    if let Some(ef) = effort {
        state.draft.write().effort = ef;
    }
}

/// Updates provider, model, or effort on either the Draft state or the persisted active session.
pub async fn update_composer_config(
    mut state: AppState,
    provider: Option<String>,
    model: Option<String>,
    effort: Option<String>,
) {
    let key = state.active_session_key.peek().clone();
    if key.is_empty() {
        update_draft_config(state, provider, model, effort).await;
        return;
    }
    let mut patch = serde_json::Map::new();
    patch.insert("session_key".to_string(), serde_json::Value::String(key));
    if let Some(p) = provider {
        patch.insert("provider".to_string(), serde_json::Value::String(p));
    }
    if let Some(m) = model {
        patch.insert("model".to_string(), serde_json::Value::String(m));
    }
    if let Some(ef) = effort {
        patch.insert("effort".to_string(), serde_json::Value::String(ef));
    }
    let csrf = state.csrf_token.peek().clone();
    if let Ok(res) = api_mutate_json(
        "/dashboard/api/sessions/config",
        "PATCH",
        &csrf,
        &serde_json::Value::Object(patch),
    )
    .await
        && res.ok()
        && let Some(updated) = res.json::<SessionSummaryDto>()
    {
        {
            let mut d = state.draft.write();
            d.provider = updated.provider.clone();
            d.model = updated.model.clone();
            d.effort = updated.effort.clone().unwrap_or_default();
        }
        ensure_models_loaded(state, &updated.provider).await;
        load_sessions(state).await;
    }
}

fn show_slash_help(state: AppState) {
    let prov = state.effective_provider();
    let lang = *state.lang.peek();
    let cmds = state
        .slash_commands
        .peek()
        .get(&prov)
        .cloned()
        .unwrap_or_default();
    let lines: Vec<String> = cmds
        .iter()
        .map(|c| format!("- `/{}` — {}", c.command, describe_slash_command(lang, c)))
        .collect();
    let md = format!(
        "### {}\n{}\n\n{}",
        t_vars(lang, "helpHeader", &[("prov", &prov)]),
        lines.join("\n"),
        t(lang, "helpTip")
    );
    append_local_notice(state, md);
}

/// Opens Center `#engine-manager-card` while enforcing mutual exclusion with Office and Inspector `engines`.
pub fn open_engine_manager(mut state: AppState) {
    state.office_open.set(false);
    state.engine_manager_open.set(true);
    if *state.inspector_tab.peek() == "engines" {
        if state.hitl_sessions.peek().is_empty() {
            state.inspector_open.set(false);
            state.inspector_mobile_open.set(false);
        } else {
            state.inspector_tab.set("browser".to_string());
        }
    }
}

async fn apply_slash_provider(state: AppState, args: &str) {
    let low = args.to_ascii_lowercase();
    let norm = match low.as_str() {
        "agy" | "antigravity" => Some("antigravity"),
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        _ => None,
    };
    if let Some(target) = norm {
        let ready = state.ready_providers.peek().clone();
        if !ready.is_empty() && !ready.contains(&target.to_string()) {
            open_engine_manager(state);
        } else {
            update_composer_config(state, Some(target.to_string()), None, None).await;
        }
    } else {
        open_engine_manager(state);
    }
}

/// Executes built-in client-side slash commands (`/usage`, `/cron`, `/vault`, `/new`, `/stop`, etc.).
pub async fn run_builtin_slash(state: AppState, cmd: &str, args: &str) {
    match cmd {
        "usage" => open_inspector_tab(state, "usage"),
        "cron" => open_inspector_tab(state, "cron"),
        "vault" => open_inspector_tab(state, "vault"),
        "auth" => open_inspector_tab(state, "browser"),
        "security" => open_inspector_tab(state, "security"),
        "status" => open_inspector_tab(state, "tree"),
        "lang" => {
            switch_ui_lang(state, (!args.is_empty()).then_some(args));
            let lang = *state.lang.peek();
            if !state.active_session_key.peek().is_empty() {
                append_local_notice(state, t(lang, "langChangedNotice").to_string());
            }
        }
        "provider" => apply_slash_provider(state, args).await,
        "model" if !args.is_empty() => {
            update_composer_config(state, None, Some(args.to_string()), None).await;
        }
        "model" => focus_by_id("sel-model"),
        "effort" if !args.is_empty() => {
            update_composer_config(state, None, None, Some(args.to_ascii_lowercase())).await;
        }
        "effort" => focus_by_id("sel-effort"),
        "new" | "reset" => reset_current_session(state).await,
        "stop" | "abort" => stop_current_session(state).await,
        "help" => show_slash_help(state),
        _ => {}
    }
}
