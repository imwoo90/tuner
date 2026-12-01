//! # Shared Provider Cards Panel (`components/onboarding/provider_panel.rs`)
//!
//! ## Overview
//! Renders `#onboarding-card` (Wizard), `#engine-manager-card` (Center Engine Manager), or
//! `#engines-panel` (Inspector `engines` tab), polling `GET /dashboard/api/providers/status`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #provider-panel, #onboarding-wizard, #engine-manager, #engines-panel

use crate::api::http::api_get_json;
use crate::api::{ProvidersStatusResponse, TelegramStatusDto};
use crate::components::onboarding::extra_cards::{GeminiApiCard, TelegramEngineCard};
use crate::components::onboarding::provider_actions::activate_ready_provider;
use crate::components::onboarding::provider_card::SingleProviderCard;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::utils::dom::focus_by_id;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

/// Context mode in which [`ProviderCardsPanel`] is mounted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderPanelMode {
    /// First-run zero-engine `#onboarding-card`.
    Wizard,
    /// Center-pane `#engine-manager-card`.
    Manager,
    /// Right Inspector `#engines-panel`.
    InspectorTab,
}

async fn fetch_panel_snapshot(
    mut state: AppState,
    is_wizard: bool,
    mut status_sig: Signal<Option<ProvidersStatusResponse>>,
    mut tg_sig: Signal<Option<TelegramStatusDto>>,
) -> bool {
    let Ok(st) = api_get_json::<ProvidersStatusResponse>("/dashboard/api/providers/status").await
    else {
        return false;
    };
    let ready: Vec<String> = st
        .providers
        .iter()
        .filter(|p| p.installed && p.authenticated)
        .map(|p| p.id.clone())
        .collect();
    state.ready_providers.set(ready);
    let keep_polling = st.providers.iter().any(|p| {
        p.install_job.as_ref().is_some_and(|j| j.running) || p.oauth_login.is_some()
    }) || st.gemini_api.browser_active;
    if let Ok(mut w) = status_sig.try_write() {
        *w = Some(st);
    } else {
        return false;
    }
    if !is_wizard
        && let Ok(tg) = api_get_json::<TelegramStatusDto>("/dashboard/api/telegram/status").await
        && let Ok(mut w) = tg_sig.try_write()
    {
        *w = Some(tg);
    }
    keep_polling
}

#[component]
fn PanelTopHeader(
    mode: ProviderPanelMode,
    any_ready: bool,
    first_ready: String,
    lang: Lang,
) -> Element {
    let mut state = use_context::<AppState>();
    if mode == ProviderPanelMode::Wizard {
        let ready_prov = first_ready.clone();
        return rsx! {
            div { class: "onboard-header",
                h2 { "🚀 {t(lang, \"onboardHeroTitle\")}" }
                p { "{t(lang, \"onboardHeroSub\")}" }
            }
            if any_ready {
                div { class: "card onboard-ready-banner",
                    div { class: "card-row",
                        strong { "{t(lang, \"onboardReadyBanner\")}" }
                        button {
                            id: "btn-finish-onboarding",
                            class: "btn btn-primary btn-sm",
                            "data-ready-prov": "{first_ready}",
                            r#type: "button",
                            onclick: move |_| activate_ready_provider(state, ready_prov.clone()),
                            "{t(lang, \"onboardStartChatBtn\")}"
                        }
                    }
                }
            }
        };
    }
    if mode == ProviderPanelMode::Manager {
        return rsx! {
            div { class: "card-row", style: "margin-bottom:4px;",
                div {
                    h2 { style: "margin:0;font-size:18px;font-weight:650;", "⚙ {t(lang, \"engineMgrTitle\")}" }
                    div { class: "muted", "{t(lang, \"engineMgrSub\")}" }
                }
                button {
                    id: "btn-close-engine-manager",
                    class: "btn btn-sm",
                    r#type: "button",
                    onclick: move |_| {
                        state.engine_manager_open.set(false);
                        focus_by_id("chat-input");
                    },
                    "{t(lang, \"backToChatBtn\")}"
                }
            }
        };
    }
    rsx! {}
}

#[component]
fn PanelLoadingFallback(mode: ProviderPanelMode, wrap_id: &'static str, lang: Lang) -> Element {
    if mode == ProviderPanelMode::InspectorTab {
        return rsx! {
            div { class: "inspector-loading", role: "status", "aria-live": "polite",
                span { class: "loading-spinner", "aria-hidden": "true" }
                span { "{t(lang, \"loadingEngines\")}" }
            }
        };
    }
    rsx! {
        div { id: "{wrap_id}", class: "onboarding-wrap",
            div { class: "inspector-loading", span { class: "loading-spinner" } }
        }
    }
}

/// Shared provider setup panel mounted inside Wizard, Engine Manager, and Inspector `engines` tab.
#[component]
pub fn ProviderCardsPanel(mode: ProviderPanelMode) -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let status_sig = use_signal(|| None::<ProvidersStatusResponse>);
    let tg_sig = use_signal(|| None::<TelegramStatusDto>);
    let err_sig = use_signal(String::new);
    let reload_seq = use_signal(|| 0u64);
    let mut poll_gen = use_signal(|| 0u64);

    let is_wizard = mode == ProviderPanelMode::Wizard;
    let is_manager = mode == ProviderPanelMode::Manager;
    let is_inspector = mode == ProviderPanelMode::InspectorTab;

    use_effect(move || {
        let _ = *state.provider_setup_seq.read();
        let _ = *state.inspector_refresh_seq.read();
        let _ = *reload_seq.read();
        let my_gen = poll_gen.peek().wrapping_add(1);
        poll_gen.set(my_gen);
        spawn(async move {
            loop {
                let keep = fetch_panel_snapshot(state, is_wizard, status_sig, tg_sig).await;
                if !keep || poll_gen.try_read().map(|g| *g != my_gen).unwrap_or(true) {
                    break;
                }
                TimeoutFuture::new(900).await;
                if poll_gen.try_read().map(|g| *g != my_gen).unwrap_or(true) {
                    break;
                }
            }
        });
    });

    let wrap_id = match mode {
        ProviderPanelMode::Wizard => "onboarding-card",
        ProviderPanelMode::Manager => "engine-manager-card",
        ProviderPanelMode::InspectorTab => "engines-panel",
    };

    let Some(data) = status_sig.read().clone() else {
        return rsx! { PanelLoadingFallback { mode, wrap_id, lang } };
    };

    let wrap_cls = if mode == ProviderPanelMode::InspectorTab { "engines-wrap" } else { "onboarding-wrap" };
    let first_ready = data
        .providers
        .iter()
        .find(|p| p.installed && p.authenticated)
        .map(|p| p.id.clone())
        .unwrap_or_else(|| "antigravity".to_string());
    let err_txt = err_sig.read().clone();
    let err_cls = if err_txt.is_empty() { "alert alert-danger hidden" } else { "alert alert-danger" };

    rsx! {
        div { id: "{wrap_id}", class: "{wrap_cls}",
            PanelTopHeader { mode, any_ready: data.any_ready, first_ready, lang }
            for p in data.providers {
                SingleProviderCard {
                    key: "pcard-{p.id}",
                    prov: p,
                    show_use_btn: is_manager,
                    from_inspector: is_inspector,
                    lang,
                    err_sig,
                    reload_seq,
                }
            }
            if !is_wizard || data.any_ready {
                GeminiApiCard { gem: data.gemini_api, from_inspector: is_inspector, lang, err_sig, reload_seq }
            }
            if !is_wizard {
                if let Some(tg) = tg_sig.read().clone() {
                    TelegramEngineCard { tg, lang, reload_seq }
                }
            }
            div { id: "onboard-err-msg", class: "{err_cls}", "{err_txt}" }
        }
    }
}
