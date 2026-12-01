//! # Provider Setup Actions & OAuth Code Box (`components/onboarding/provider_actions.rs`)
//!
//! ## Overview
//! Async HTTP actions for CLI installation, OAuth Web-in-Web / External login start, code submit,
//! login cancel, API key saving, and `<OAuthCodeBox />` rendering.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #provider-actions, #oauth-code-box, #cli-install-action

use crate::api::ProviderLoginStartResponse;
use crate::api::http::api_mutate_json;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::actions::{ensure_models_loaded, refresh_ready_providers};
use crate::state::chat_actions::{open_browser_session, update_composer_config};
use crate::utils::dom::{focus_by_id, open_external_url};
use dioxus::prelude::*;
use tuner_proto::dto::OAuthLoginDto;

pub(crate) fn bump_reload(mut reload_seq: Signal<u64>) {
    if let Ok(mut w) = reload_seq.try_write() {
        *w = w.wrapping_add(1);
    }
}

/// Switches the composer/session to `ready_prov`, closes Onboarding/Engine Manager, and focuses chat.
pub fn activate_ready_provider(mut state: AppState, ready_prov: String) {
    state.needs_onboarding.set(false);
    state.engine_manager_open.set(false);
    wasm_bindgen_futures::spawn_local(async move {
        refresh_ready_providers(state).await;
        let target = if ready_prov.is_empty() {
            state.effective_provider()
        } else {
            ready_prov
        };
        state.models_by_provider.write().remove(&target);
        if let Some(sess) = state.active_session() {
            if sess.provider != target {
                update_composer_config(state, Some(target), None, None).await;
            } else {
                ensure_models_loaded(state, &target).await;
            }
        } else {
            {
                let mut d = state.draft.write();
                d.provider = target.clone();
                d.model.clear();
                d.effort.clear();
            }
            ensure_models_loaded(state, &target).await;
        }
        focus_by_id("chat-input");
    });
}

pub(crate) fn spawn_install(
    state: AppState,
    prov: String,
    mut err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) {
    err_sig.set(String::new());
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let payload = serde_json::json!({ "provider": prov });
        match api_mutate_json("/dashboard/api/providers/install", "POST", &csrf, &payload).await {
            Ok(res) if !res.ok() => {
                if let Ok(mut w) = err_sig.try_write() {
                    *w = res.error_message().unwrap_or_else(|| format!("HTTP {}", res.status));
                }
            }
            Err(e) => {
                if let Ok(mut w) = err_sig.try_write() {
                    *w = e;
                }
            }
            _ => {}
        }
        bump_reload(reload_seq);
    });
}

pub(crate) fn spawn_login_start(
    mut state: AppState,
    prov: String,
    (web_in_web, from_inspector): (bool, bool),
    mut busy_sig: Signal<bool>,
    mut err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) {
    busy_sig.set(true);
    err_sig.set(String::new());
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let payload = serde_json::json!({ "provider": prov, "open_web_in_web": web_in_web });
        match api_mutate_json("/dashboard/api/providers/login/start", "POST", &csrf, &payload).await
        {
            Ok(res) if res.ok() => {
                if let Some(d) = res.json::<ProviderLoginStartResponse>() {
                    if web_in_web {
                        if from_inspector {
                            state.office_open.set(false);
                            state.engine_manager_open.set(true);
                        }
                        if let Some(hs) = d.hitl_session {
                            let tok = hs.token.clone();
                            state.hitl_sessions.set(vec![hs]);
                            open_browser_session(state, &tok);
                        }
                    } else if let Some(lg) = d.login
                        && !lg.oauth_url.is_empty()
                    {
                        open_external_url(&lg.oauth_url);
                    }
                }
            }
            Ok(res) => {
                if let Ok(mut w) = err_sig.try_write() {
                    *w = res.error_message().unwrap_or_else(|| format!("HTTP {}", res.status));
                }
            }
            Err(e) => {
                if let Ok(mut w) = err_sig.try_write() {
                    *w = e;
                }
            }
        }
        if let Ok(mut w) = busy_sig.try_write() {
            *w = false;
        }
        bump_reload(reload_seq);
    });
}

/// Saves an API key (`claude`, `codex`, or `gemini`) via `POST /dashboard/api/providers/apikey`.
pub fn spawn_save_apikey(
    state: AppState,
    prov: String,
    key_val: String,
    mut key_inp: Signal<String>,
    mut err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) {
    let trimmed = key_val.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    err_sig.set(String::new());
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let payload = serde_json::json!({ "provider": prov, "api_key": trimmed });
        match api_mutate_json("/dashboard/api/providers/apikey", "POST", &csrf, &payload).await {
            Ok(res) if res.ok() => {
                if let Ok(mut w) = key_inp.try_write() {
                    *w = String::new();
                }
                refresh_ready_providers(state).await;
            }
            Ok(res) => {
                if let Ok(mut w) = err_sig.try_write() {
                    *w = res.error_message().unwrap_or_else(|| format!("HTTP {}", res.status));
                }
            }
            Err(e) => {
                if let Ok(mut w) = err_sig.try_write() {
                    *w = e;
                }
            }
        }
        bump_reload(reload_seq);
    });
}

/// Renders `[data-oauth-box="{prov_id}"]` during an active CLI OAuth handshake.
#[component]
pub fn OAuthCodeBox(
    prov_id: String,
    oauth: OAuthLoginDto,
    lang: Lang,
    mut err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) -> Element {
    let state = use_context::<AppState>();
    let mut code_val = use_signal(String::new);
    let mut submitting = use_signal(|| false);
    let hint_key = if prov_id == "antigravity" { "provAgyCodeHint" } else { "provAutoCallbackHint" };
    let short_url: String = oauth.oauth_url.chars().take(72).collect();
    let p_sub = prov_id.clone();
    let p_can = prov_id.clone();

    rsx! {
        div { class: "onboard-oauth-box", "data-oauth-box": "{prov_id}",
            div { class: "muted", "{t(lang, hint_key)}" }
            div { class: "muted mono", style: "font-size:11px;",
                a { href: "{oauth.oauth_url}", target: "_blank", rel: "noopener", "{short_url}… ↗" }
            }
            div { class: "ask-writein-row",
                input {
                    class: "oauth-code-input",
                    "data-prov": "{prov_id}",
                    r#type: "text",
                    placeholder: "{t(lang, \"provCodePlaceholder\")}",
                    value: "{code_val}",
                    oninput: move |e| code_val.set(e.value()),
                }
                button {
                    class: "btn btn-primary btn-sm prov-submit-code-btn",
                    "data-prov": "{prov_id}",
                    r#type: "button",
                    disabled: *submitting.read(),
                    onclick: move |_| {
                        let code = code_val.peek().trim().to_string();
                        if code.is_empty() {
                            return;
                        }
                        submitting.set(true);
                        let csrf = state.csrf_token.peek().clone();
                        let pv = p_sub.clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let body = serde_json::json!({ "provider": pv, "code": code });
                            if let Ok(r) = api_mutate_json("/dashboard/api/providers/login/submit", "POST", &csrf, &body).await
                                && !r.ok()
                            {
                                err_sig.set(r.error_message().unwrap_or_else(|| format!("HTTP {}", r.status)));
                            }
                            submitting.set(false);
                            bump_reload(reload_seq);
                        });
                    },
                    "{t(lang, \"provCodeSubmitBtn\")}"
                }
                button {
                    class: "btn btn-sm prov-cancel-login-btn",
                    "data-prov": "{prov_id}",
                    r#type: "button",
                    onclick: move |_| {
                        let csrf = state.csrf_token.peek().clone();
                        let pv = p_can.clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let body = serde_json::json!({ "provider": pv });
                            let _ = api_mutate_json("/dashboard/api/providers/login/cancel", "POST", &csrf, &body).await;
                            bump_reload(reload_seq);
                        });
                    },
                    "{t(lang, \"cancel\")}"
                }
            }
        }
    }
}
