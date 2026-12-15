//! # Right Collapsible 8-Tab Inspector Drawer (`components/inspector/mod.rs`)
//!
//! ## Overview
//! Renders `aside#inspector` (`.collapsed` when closed, `.open` on mobile, `.wide-browser` on the
//! `browser` tab), `#inspector-tabs`, and `#inspector-content` with instant 0ms tab transitions
//! across all 8 specialist operational tabs.
//!
//! ## Submodules
//! - [`browser_tab`] (`browser_tab.rs`): Embedded Web-in-Web remote Chrome HITL viewer & launcher.
//! - [`cron_tab`] (`cron_tab.rs`): Profile-scoped scheduled cron job list, toggle, and run-now.
//! - [`engines_tab`] (`engines_tab.rs`): CLI provider setup, OAuth, API keys, and Gemini key card.
//! - [`preview_tab`] (`preview_tab.rs`): Sandboxed Split-Pane file, Markdown, image, and PDF viewer.
//! - [`security_tab`] (`security_tab.rs`): Owner PIN configuration, browser logout, and revoke-all.
//! - [`studio_host`] (`studio_host.rs`): Studio plugin iframe slot and Topic Artifact Switcher.
//! - [`tree_tab`] (`tree_tab.rs`): Warm CLI pools, OS PIDs, subagents, swarm, and task logs.
//! - [`usage_tab`] (`usage_tab.rs`): Multi-provider quota bars and live bilingual token telemetry.
//! - [`vault_tab`] (`vault_tab.rs`): Profile-isolated Zero-Knowledge credential vault CRUD.
//!
//! ## Search Tags
//! #inspector, #eight-tab-inspector, #right-drawer, #instant-tab-switch

pub mod browser_tab;
pub mod cron_tab;
pub mod engines_tab;
pub mod preview_tab;
pub mod security_tab;
pub mod studio_host;
pub mod tree_tab;
pub mod usage_tab;
pub mod vault_tab;

use browser_tab::BrowserTabPane;
use cron_tab::CronTabPane;
use engines_tab::EnginesTabPane;
use preview_tab::PreviewTabPane;
use security_tab::SecurityTabPane;
use studio_host::resolve_studio_plugin_url;
use tree_tab::TreeTabPane;
use usage_tab::UsageTabPane;
use vault_tab::VaultTabPane;

use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::actions::notify_inspector_refresh;
use dioxus::prelude::*;

const INSPECTOR_TABS: &[(&str, &str)] = &[
    ("preview", "tabPreview"),
    ("browser", "tabBrowser"),
    ("tree", "tabTree"),
    ("usage", "tabUsage"),
    ("cron", "tabCron"),
    ("vault", "tabVault"),
    ("engines", "tabEngines"),
    ("security", "tabSecurity"),
];

fn resolve_inspector_scope_badge(state: &AppState, lang: Lang, active_tab: &str) -> (String, &'static str) {
    match active_tab {
        "engines" | "security" => (
            t(lang, "inspectorScopeGlobal").to_string(),
            "inspector-scope-badge global",
        ),
        "tree" | "usage" => (
            t(lang, "inspectorScopeSession").to_string(),
            "inspector-scope-badge global",
        ),
        _ => {
            let prof_id = state.inspector_profile_id();
            let avatar = state
                .find_bot(&prof_id)
                .map(|b| b.avatar)
                .filter(|a| !a.is_empty())
                .unwrap_or_else(|| if prof_id == "default" { "🤖".into() } else { "🗂️".into() });
            (format!("{avatar} @{prof_id}"), "inspector-scope-badge")
        }
    }
}

#[component]
fn InspectorTabsNav(lang: Lang, active_tab: String, has_hitl: bool) -> Element {
    let mut state = use_context::<AppState>();
    let dot_cls = if has_hitl { "pulse-dot" } else { "pulse-dot hidden" };

    rsx! {
        nav { id: "inspector-tabs", class: "inspector-tabs", role: "tablist",
            for &(tab_id, i18n_key) in INSPECTOR_TABS {
                button {
                    key: "itab-{tab_id}",
                    class: if active_tab == tab_id { "tab-btn active" } else { "tab-btn" },
                    "data-tab": "{tab_id}",
                    r#type: "button",
                    onclick: move |_| {
                        if tab_id == "engines" {
                            state.engine_manager_open.set(false);
                        }
                        state.inspector_tab.set(tab_id.to_string());
                        state.inspector_open.set(true);
                        notify_inspector_refresh(state);
                    },
                    if tab_id == "browser" {
                        span { "{t(lang, i18n_key)}" }
                        span { id: "tab-browser-dot", class: "{dot_cls}" }
                    } else {
                        "{t(lang, i18n_key)}"
                    }
                }
            }
        }
    }
}

#[component]
fn InspectorPanelHeader(
    lang: Lang,
    dedicated_studio: bool,
    scope_txt: String,
    scope_cls: &'static str,
) -> Element {
    let mut state = use_context::<AppState>();
    rsx! {
        div { class: "inspector-header",
            div { class: "inspector-hdr-left",
                if dedicated_studio {
                    strong { "🎬 {t(lang, \"studioBtn\")}" }
                } else {
                    strong { "{t(lang, \"toolsPanel\")}" }
                    span { id: "inspector-scope-badge", class: "{scope_cls}", "{scope_txt}" }
                }
            }
            div { class: "inspector-hdr-right",
                if dedicated_studio {
                    button {
                        id: "btn-switch-to-tools",
                        class: "btn btn-sm",
                        r#type: "button",
                        onclick: move |_| {
                            state.studio.studio_mode.set(false);
                            notify_inspector_refresh(state);
                        },
                        "{t(lang, \"toolsPanel\")}"
                    }
                }
                button {
                    id: "btn-close-inspector",
                    class: "ghost-icon-btn",
                    r#type: "button",
                    title: "{t(lang, \"closePanel\")}",
                    "aria-label": "{t(lang, \"closePanel\")}",
                    onclick: move |_| {
                        state.studio.studio_mode.set(false);
                        state.inspector_open.set(false);
                        state.inspector_mobile_open.set(false);
                    },
                    "✕"
                }
            }
        }
    }
}

/// Renders `aside#inspector` on the right side of `#app-shell`.
#[component]
pub fn InspectorPanel() -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let is_open = *state.inspector_open.read();
    let mob_open = *state.inspector_mobile_open.read();
    let active_tab = state.inspector_tab.read().clone();
    let has_hitl = !state.hitl_sessions.read().is_empty();
    let (scope_txt, scope_cls) = resolve_inspector_scope_badge(&state, lang, &active_tab);

    let is_studio_preview = active_tab == "preview"
        && state
            .preview_data
            .read()
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .is_some_and(|dto| resolve_studio_plugin_url(&dto.language).is_some());
    let dedicated_studio = *state.studio.studio_mode.read() && active_tab == "preview";

    let mut cls = String::from("inspector");
    if !is_open { cls.push_str(" collapsed"); }
    if mob_open { cls.push_str(" open"); }
    if active_tab == "browser" {
        cls.push_str(" wide-browser");
    } else if is_studio_preview || dedicated_studio {
        cls.push_str(" wide-studio");
    }
    if dedicated_studio {
        cls.push_str(" studio-pane-mode");
    }

    rsx! {
        aside { id: "inspector", class: "{cls}", "aria-label": "Inspector",
            InspectorPanelHeader { lang, dedicated_studio, scope_txt, scope_cls }
            if !dedicated_studio {
                InspectorTabsNav { lang, active_tab: active_tab.clone(), has_hitl }
            }
            div { id: "inspector-content", class: "inspector-content",
                match active_tab.as_str() {
                    "preview" => rsx! { PreviewTabPane { lang } },
                    "browser" => rsx! { BrowserTabPane { lang } },
                    "engines" => rsx! { EnginesTabPane {} },
                    "usage" => rsx! { UsageTabPane { lang } },
                    "cron" => rsx! { CronTabPane { lang } },
                    "vault" => rsx! { VaultTabPane { lang } },
                    "security" => rsx! { SecurityTabPane { lang } },
                    "tree" => rsx! { TreeTabPane { lang } },
                    _ => rsx! { PreviewTabPane { lang } },
                }
            }
        }
    }
}
