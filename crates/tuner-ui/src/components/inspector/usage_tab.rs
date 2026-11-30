//! # Provider Quota & Token Telemetry Tab (`components/inspector/usage_tab.rs`)
//!
//! ## Overview
//! Renders `.loading-spinner` immediately on tab switch, fetches
//! `GET /dashboard/api/usage?session_key=...&all=1`, and displays `#usage-tab-heading`, quota bars
//! (`.quota-bar > .quota-fill`), and token breakdowns with 0ms live bilingual (`KO`/`EN`) reactivity.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #usage-tab, #provider-quotas, #token-telemetry, #bilingual-usage

use crate::api::http::api_fetch;
use crate::api::{QuotaGroupDto, QuotaWindowDto, UsageResponse};
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;

#[component]
fn QuotaWindowRow(label: String, win: QuotaWindowDto) -> Element {
    let pct = win.pct.clamp(0.0, 100.0);
    let pct_label = format!("{pct:.1}%");
    let fill_style = format!("width:{pct}%");

    rsx! {
        div { style: "display:flex;flex-direction:column;gap:4px;",
            div { class: "card-row",
                span { "{label}" }
                span { class: "mono", "{pct_label}" }
            }
            div { class: "quota-bar",
                div { class: "quota-fill", style: "{fill_style}" }
            }
            if !win.detail.is_empty() {
                div { class: "muted", "{win.detail}" }
            }
        }
    }
}

#[component]
fn QuotaBlockCard(title: String, group: Option<QuotaGroupDto>, lang: Lang) -> Element {
    let Some(g) = group else {
        return rsx! {};
    };
    if g.five_hour.is_none() && g.weekly.is_none() {
        return rsx! {};
    }
    rsx! {
        div { class: "card",
            strong { "{title}" }
            if let Some(fh) = g.five_hour {
                QuotaWindowRow { label: t(lang, "fiveHourLimit").to_string(), win: fh }
            }
            if let Some(wk) = g.weekly {
                QuotaWindowRow { label: t(lang, "weeklyLimit").to_string(), win: wk }
            }
        }
    }
}

#[component]
fn UsageProviderCards(d: UsageResponse, lang: Lang) -> Element {
    rsx! {
        if let Some(a) = d.antigravity {
            {
                let agy_sub = a
                    .account
                    .filter(|s| !s.is_empty())
                    .or(a.error.filter(|s| !s.is_empty()))
                    .unwrap_or_else(|| t(lang, "usageReady").to_string());
                rsx! {
                    div { class: "card",
                        strong { "Antigravity" }
                        div { class: "muted", "{agy_sub}" }
                    }
                    QuotaBlockCard { title: t(lang, "geminiGroup").to_string(), group: a.gemini, lang }
                    QuotaBlockCard { title: t(lang, "claudeGptGroup").to_string(), group: a.claude, lang }
                }
            }
        }
        if let Some(c) = d.claude {
            div { class: "card",
                strong { "Claude Code" }
                div { class: "muted",
                    "{c.auth_label} · {t(lang, \"turnsLabel\")} {c.turns} · {t(lang, \"inTokensLabel\")} {c.input_tokens} / {t(lang, \"outTokensLabel\")} {c.output_tokens}"
                }
            }
            QuotaBlockCard { title: t(lang, "claudeSubGroup").to_string(), group: c.quota, lang }
        }
        if let Some(x) = d.codex {
            div { class: "card",
                strong { "OpenAI Codex" }
                div { class: "muted",
                    "{x.auth_label} · {t(lang, \"tokensLabel\")} {x.total_tokens} / {x.context_window}"
                }
            }
            QuotaBlockCard { title: t(lang, "codexGroup").to_string(), group: x.quota, lang }
        }
    }
}

/// Renders the `usage` tab inside `#inspector-content`.
#[component]
pub fn UsageTabPane(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let mut usage_res = use_signal(|| None::<Result<UsageResponse, u16>>);
    let mut manual_seq = use_signal(|| 0u64);

    use_effect(move || {
        let sk = state.active_session_key.read().clone();
        let _ = *state.inspector_refresh_seq.read();
        let _ = *manual_seq.read();
        usage_res.set(None);
        spawn(async move {
            let url = format!(
                "/dashboard/api/usage?session_key={}&all=1",
                encode_uri_component(&sk)
            );
            let val = match api_fetch(&url, "GET", "", None).await {
                Ok(res) if res.ok() => Some(Ok(res.json::<UsageResponse>().unwrap_or_default())),
                Ok(res) => Some(Err(res.status)),
                Err(_) => Some(Err(0)),
            };
            if let Ok(mut w) = usage_res.try_write() {
                *w = val;
            }
        });
    });

    let Some(loaded) = usage_res.read().clone() else {
        return rsx! {
            div { class: "inspector-loading", role: "status", "aria-live": "polite",
                span { class: "loading-spinner", "aria-hidden": "true" }
                span { "{t(lang, \"loadingUsage\")}" }
            }
        };
    };

    let d = match loaded {
        Ok(val) => val,
        Err(code) => {
            let st_str = code.to_string();
            return rsx! {
                div { class: "alert alert-danger",
                    "{t_vars(lang, \"usageLoadError\", &[(\"status\", &st_str)])}"
                }
            };
        }
    };

    rsx! {
        div { class: "card",
            div { class: "card-row",
                h3 {
                    id: "usage-tab-heading",
                    style: "margin:0;font-size:14px;font-weight:650;",
                    "{t(lang, \"usageTitle\")}"
                }
                button {
                    id: "btn-refresh-usage",
                    class: "btn btn-sm",
                    r#type: "button",
                    onclick: move |_| {
                        let next = manual_seq.peek().wrapping_add(1);
                        manual_seq.set(next);
                    },
                    "{t(lang, \"refresh\")}"
                }
            }
        }
        UsageProviderCards { d, lang }
    }
}
