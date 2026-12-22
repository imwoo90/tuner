//! # Session Selection, Model Catalog, and State Refresh Actions (`state/actions.rs`)
//!
//! ## Overview
//! Async state operations for loading sessions, switching Draft/Active sessions, filtering by
//! transport or profile, and refreshing Virtual Office, provider readiness, and HITL browser state.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #session-actions, #profile-filter, #draft-mode, #model-catalog

use crate::api::http::api_get_json;
use crate::api::{
    HitlStatusResponse, ModelsCatalogResponse, ProvidersStatusResponse, SessionHistoryResponse,
    SessionsListResponse,
};
use crate::state::AppState;
pub use crate::state::session_ops::{
    delete_session_by_key, open_file_preview, patch_session_meta, prune_old_sessions,
};
use crate::state::studio_sync::{close_dedicated_studio, sync_studio_for_session_messages};
use crate::utils::dom::{focus_by_id, scroll_chat_to_bottom};
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use tuner_proto::dto::SessionSummaryDto;
use tuner_proto::office::OfficeStateSnapshot;

/// Closes mobile sidebar and inspector drawers.
pub fn close_mobile_drawers(mut state: AppState) {
    state.sidebar_open.set(false);
    state.inspector_mobile_open.set(false);
}

/// Bumps `inspector_refresh_seq` when Inspector is open so active tabs reload cleanly.
pub fn notify_inspector_refresh(mut state: AppState) {
    if *state.inspector_open.peek() {
        let next = state.inspector_refresh_seq.peek().wrapping_add(1);
        state.inspector_refresh_seq.set(next);
    }
}

/// Ensures model and slash command catalogs are cached for `provider`.
pub async fn ensure_models_loaded(mut state: AppState, provider: &str) {
    if provider.is_empty() {
        return;
    }
    if state.models_by_provider.peek().contains_key(provider)
        && state.slash_commands.peek().contains_key(provider)
    {
        sync_draft_defaults_from_catalog(state, provider);
        return;
    }
    let url = format!("/dashboard/api/models?provider={}", encode_uri_component(provider));
    if let Ok(cat) = api_get_json::<ModelsCatalogResponse>(&url).await {
        state
            .models_by_provider
            .write()
            .insert(provider.to_string(), cat.models);
        state
            .slash_commands
            .write()
            .insert(provider.to_string(), cat.commands);
        sync_draft_defaults_from_catalog(state, provider);
    }
}

fn sync_draft_defaults_from_catalog(mut state: AppState, provider: &str) {
    if !state.active_session_key.peek().is_empty() {
        return;
    }
    let models = state
        .models_by_provider
        .peek()
        .get(provider)
        .cloned()
        .unwrap_or_default();
    if models.is_empty() {
        return;
    }
    let me = state.auth_me.peek().clone();
    let mut draft = state.draft.write();
    if draft.provider != provider {
        return;
    }
    if draft.model.is_empty() || !models.iter().any(|m| m.model == draft.model) {
        draft.model = me
            .default_model
            .as_ref()
            .filter(|_| me.default_provider.as_deref() == Some(provider))
            .filter(|dm| models.iter().any(|m| &m.model == *dm))
            .cloned()
            .unwrap_or_else(|| models[0].model.clone());
    }
    let opt = models.iter().find(|m| m.model == draft.model);
    let efforts = opt.map(|m| m.efforts.clone()).unwrap_or_default();
    if efforts.is_empty() {
        draft.effort.clear();
    } else if draft.effort.is_empty() || !efforts.contains(&draft.effort) {
        draft.effort = crate::state::boot::preferred_effort_for_model(
            &me,
            provider,
            &draft.model,
            opt,
            &efforts,
        );
    }
}

/// Reloads `/dashboard/api/sessions` while strictly preserving Draft mode if no session is active.
pub async fn load_sessions(mut state: AppState) {
    let Ok(data) = api_get_json::<SessionsListResponse>("/dashboard/api/sessions").await else {
        return;
    };
    if !data.sessions.is_empty() && *state.needs_onboarding.peek() {
        state.needs_onboarding.set(false);
    }
    state.warm_pool_active.set(data.warm_pools.total_active);
    let cur_key = state.active_session_key.peek().clone();
    if !cur_key.is_empty() && !data.sessions.iter().any(|s| s.session_key == cur_key) {
        state.active_session_key.set(String::new());
        state.messages.set(Vec::new());
        state.live_stream_text.set(String::new());
        state.ask_state.set(None);
    }
    state.sessions.set(data.sessions);
}

thread_local! {
    static OFFICE_REQ_SEQ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Refreshes `/dashboard/api/office/state` and reconciles `active_profile` if retired.
pub async fn refresh_office_state(mut state: AppState) {
    let my_seq = OFFICE_REQ_SEQ.with(|c| {
        let next = c.get().wrapping_add(1);
        c.set(next);
        next
    });
    let Ok(snap) = api_get_json::<OfficeStateSnapshot>("/dashboard/api/office/state").await else {
        return;
    };
    if OFFICE_REQ_SEQ.with(|c| c.get()) != my_seq {
        return;
    }
    let cur_prof = state.active_profile.peek().clone();
    if cur_prof != "all"
        && !snap.desks.is_empty()
        && !snap.desks.iter().any(|d| d.bot.id == cur_prof)
    {
        state.active_profile.set("default".to_string());
    }
    state.office_state.set(snap);
}

/// Refreshes `/dashboard/api/hitl` for the HITL banner and Browser tab dot.
pub async fn refresh_hitl_status(mut state: AppState) {
    if let Ok(res) = api_get_json::<HitlStatusResponse>("/dashboard/api/hitl").await {
        state.hitl_sessions.set(res.sessions);
    }
}

/// Refreshes `/dashboard/api/providers/status` and updates `ready_providers`.
pub async fn refresh_ready_providers(mut state: AppState) {
    let Ok(res) = api_get_json::<ProvidersStatusResponse>("/dashboard/api/providers/status").await
    else {
        return;
    };
    let ready: Vec<String> = res
        .providers
        .into_iter()
        .filter(|p| p.installed && p.authenticated)
        .map(|p| p.id)
        .collect();
    if state.active_session_key.peek().is_empty()
        && !ready.is_empty()
        && !ready.contains(&state.draft.peek().provider)
    {
        let first = ready[0].clone();
        {
            let mut d = state.draft.write();
            d.provider = first.clone();
            d.model.clear();
            d.effort.clear();
        }
        ensure_models_loaded(state, &first).await;
    }
    state.ready_providers.set(ready);
}

fn notify_voice_topic(state: &AppState, sk: &str) {
    if *state.voice_open.peek() {
        let _ = state.voice.send_ws_json(&serde_json::json!({
            "type": "active_topic",
            "session_key": sk,
        }));
    }
}

async fn hydrate_selected_history(mut state: AppState, sess_key: String) {
    let url = format!(
        "/dashboard/api/sessions/history?session_key={}",
        encode_uri_component(&sess_key)
    );
    if let Ok(hist) = api_get_json::<SessionHistoryResponse>(&url).await
        && *state.active_session_key.peek() == sess_key
    {
        sync_studio_for_session_messages(state, &hist.messages);
        state.messages.set(hist.messages);
        state.live_stream_text.set(hist.live_stream);
        state.ask_state.set(hist.active_ask);
        if let Some(fresh) = hist.session {
            state.pending_attachments.set(fresh.pending_attachments.clone());
            let mut list = state.sessions.write();
            if let Some(existing) = list.iter_mut().find(|x| x.session_key == fresh.session_key) {
                *existing = fresh;
            }
        }
        TimeoutFuture::new(20).await;
        scroll_chat_to_bottom();
    }
}

/// Selects a session (or `None` to enter clean Draft mode) and fetches its transcript history.
pub async fn select_session(mut state: AppState, target: Option<SessionSummaryDto>) {
    let next_key = target.as_ref().map(|s| s.session_key.as_str()).unwrap_or("");
    if *state.active_session_key.peek() != next_key {
        state.studio.clear_all();
    }
    state.engine_manager_open.set(false);
    state.tg_topic_creating.set(false);
    state.composer_error.set(None);
    state.pending_user_echoes.set(Vec::new());
    state.messages.set(Vec::new());
    state.live_stream_text.set(String::new());
    state.live_bot_streams.write().clear();
    state.ask_state.set(None);

    let Some(sess) = target else {
        if *state.studio.studio_mode.peek() {
            close_dedicated_studio(state, true);
        }
        state.active_session_key.set(String::new());
        state.pending_attachments.set(Vec::new());
        notify_voice_topic(&state, "");
        let prov = crate::state::boot::reset_draft_to_defaults(state);
        ensure_models_loaded(state, &prov).await;
        return;
    };

    state.active_session_key.set(sess.session_key.clone());
    notify_voice_topic(&state, &sess.session_key);
    {
        let mut d = state.draft.write();
        if !sess.provider.is_empty() {
            d.provider = sess.provider.clone();
        }
        d.model = sess.model.clone();
        d.effort = sess.effort.clone().unwrap_or_default();
    }
    state.pending_attachments.set(sess.pending_attachments.clone());
    ensure_models_loaded(state, &sess.provider).await;
    hydrate_selected_history(state, sess.session_key).await;
}

/// Enters blank Draft mode (`active_session_key = ""`) and focuses `#chat-input`.
pub async fn open_draft_mode(mut state: AppState) {
    state.confirming_delete_key.set(String::new());
    state.renaming_key.set(String::new());
    close_mobile_drawers(state);
    state.office_open.set(false);
    select_session(state, None).await;
    focus_by_id("chat-input");
}

/// Switches between `"web"` and `"tg"` transport tabs, entering Draft mode if transport differs.
pub async fn switch_transport_tab(mut state: AppState, next_transport: &str) {
    if *state.transport_tab.peek() == next_transport {
        return;
    }
    state.transport_tab.set(next_transport.to_string());
    state.tg_topic_creating.set(false);
    state.composer_error.set(None);
    state.renaming_key.set(String::new());
    state.confirming_delete_key.set(String::new());
    state.engine_manager_open.set(false);
    let matches_cur = state
        .active_session()
        .is_some_and(|s| s.transport == next_transport);
    if !matches_cur {
        select_session(state, None).await;
    }
}

/// Switches the active profile filter and resets to Draft if the current session belongs elsewhere.
pub async fn switch_profile_filter(mut state: AppState, next_profile: String) {
    state.active_profile.set(next_profile.clone());
    state.show_archived.set(false);
    if next_profile != "all" && next_profile != "default" && *state.transport_tab.peek() == "tg" {
        state.transport_tab.set("web".to_string());
    }
    let keep_cur = state
        .active_session()
        .is_some_and(|s| next_profile == "all" || s.owner_bot_id == next_profile);
    if !keep_cur {
        select_session(state, None).await;
    }
    notify_inspector_refresh(state);
}
