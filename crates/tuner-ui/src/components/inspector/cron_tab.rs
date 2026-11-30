//! # Profile-Scoped Scheduled Cron Jobs Tab (`components/inspector/cron_tab.rs`)
//!
//! ## Overview
//! Fetches `GET /dashboard/api/cron?profile=...` scoped to the active profile, renders
//! `#cron-tab-heading`, enable/pause toggles (`POST /dashboard/api/cron/:id/toggle`), and
//! immediate execution (`POST /dashboard/api/cron/:id/run`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #cron-tab, #scheduled-jobs, #inspector-cron

use crate::api::CronListResponse;
use crate::api::http::{api_fetch, api_mutate_json};
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use std::collections::HashSet;
use tuner_proto::dto::CronJobDto;

#[component]
fn CronJobCard(
    job: CronJobDto,
    lang: Lang,
    mut manual_seq: Signal<u64>,
    mut triggered_ids: Signal<HashSet<String>>,
) -> Element {
    let state = use_context::<AppState>();
    let jid = job.id.clone();
    let jid_toggle = jid.clone();
    let jid_run = jid.clone();
    let is_triggered = triggered_ids.read().contains(&jid);
    let badge_cls = if job.enabled { "pill pill-ok" } else { "pill" };
    let badge_txt = if job.enabled { t(lang, "cronEnabled") } else { t(lang, "cronPaused") };
    let tz = if job.timezone.is_empty() { "UTC" } else { &job.timezone };
    let next_txt = job.next_run.as_deref().unwrap_or("-");
    let last_txt = job
        .last_run_status
        .as_deref()
        .unwrap_or_else(|| t(lang, "cronNever"));
    let toggle_lbl = if job.enabled { t(lang, "cronPauseBtn") } else { t(lang, "cronEnableBtn") };
    let run_lbl = if is_triggered { t(lang, "cronTriggeredBtn") } else { t(lang, "cronRunNowBtn") };

    rsx! {
        div { class: "card",
            div { class: "card-row",
                strong { "{job.title}" }
                span { class: "{badge_cls}", "{badge_txt}" }
            }
            div { class: "muted mono", "{job.schedule} ({tz})" }
            div { class: "muted",
                "{t(lang, \"cronNext\")}: {next_txt} · {t(lang, \"cronLast\")}: {last_txt}"
            }
            div { class: "card-row",
                button {
                    class: "btn btn-sm cron-toggle-btn",
                    "data-id": "{jid}",
                    r#type: "button",
                    onclick: move |_| {
                        let csrf = state.csrf_token.peek().clone();
                        let target_id = jid_toggle.clone();
                        spawn(async move {
                            let url = format!("/dashboard/api/cron/{}/toggle", encode_uri_component(&target_id));
                            let _ = api_fetch(&url, "POST", &csrf, None).await;
                            if let Ok(mut w) = manual_seq.clone().try_write() {
                                *w = w.wrapping_add(1);
                            }
                        });
                    },
                    "{toggle_lbl}"
                }
                button {
                    class: "btn btn-primary btn-sm cron-run-btn",
                    "data-id": "{jid}",
                    r#type: "button",
                    disabled: is_triggered,
                    onclick: move |_| {
                        let csrf = state.csrf_token.peek().clone();
                        let sk = state.active_session_key.peek().clone();
                        let target_id = jid_run.clone();
                        triggered_ids.write().insert(target_id.clone());
                        spawn(async move {
                            let url = format!("/dashboard/api/cron/{}/run", encode_uri_component(&target_id));
                            let body = serde_json::json!({
                                "session_key": (!sk.is_empty()).then_some(sk),
                            });
                            let _ = api_mutate_json(&url, "POST", &csrf, &body).await;
                        });
                    },
                    "{run_lbl}"
                }
            }
        }
    }
}

/// Renders the `cron` tab inside `#inspector-content`.
#[component]
pub fn CronTabPane(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let mut cron_res = use_signal(|| None::<Result<CronListResponse, u16>>);
    let mut manual_seq = use_signal(|| 0u64);
    let mut triggered_ids = use_signal(HashSet::<String>::new);

    use_effect(move || {
        let prof = state.inspector_profile_id();
        let _ = *state.inspector_refresh_seq.read();
        let _ = *manual_seq.read();
        spawn(async move {
            let url = format!("/dashboard/api/cron?profile={}", encode_uri_component(&prof));
            match api_fetch(&url, "GET", "", None).await {
                Ok(res) if res.ok() => {
                    if let Ok(mut w) = triggered_ids.try_write() {
                        w.clear();
                    }
                    if let Ok(mut w) = cron_res.try_write() {
                        *w = Some(Ok(res.json::<CronListResponse>().unwrap_or_default()));
                    }
                }
                Ok(res) => {
                    if let Ok(mut w) = cron_res.try_write() {
                        *w = Some(Err(res.status));
                    }
                }
                Err(_) => {
                    if let Ok(mut w) = cron_res.try_write() {
                        *w = Some(Err(0));
                    }
                }
            }
        });
    });

    let Some(loaded) = cron_res.read().clone() else {
        return rsx! {
            div { class: "inspector-loading", role: "status", "aria-live": "polite",
                span { class: "loading-spinner", "aria-hidden": "true" }
                span { "{t(lang, \"loadingCron\")}" }
            }
        };
    };

    let data = match loaded {
        Ok(d) => d,
        Err(code) => {
            let st_str = code.to_string();
            return rsx! {
                div { class: "alert alert-danger",
                    "{t_vars(lang, \"cronLoadError\", &[(\"status\", &st_str)])}"
                }
            };
        }
    };

    let cnt_str = data.jobs.len().to_string();
    let heading_txt = t_vars(lang, "cronTitle", &[("count", &cnt_str)]);

    rsx! {
        div { class: "card",
            div { class: "card-row",
                h3 {
                    id: "cron-tab-heading",
                    style: "margin:0;font-size:14px;font-weight:650;",
                    "{heading_txt}"
                }
                button {
                    id: "btn-refresh-cron",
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
        if data.jobs.is_empty() {
            div { class: "card",
                div { class: "muted", "{t(lang, \"cronEmpty\")}" }
            }
        } else {
            for j in data.jobs {
                CronJobCard {
                    key: "cron-{j.id}",
                    job: j,
                    lang,
                    manual_seq,
                    triggered_ids,
                }
            }
        }
    }
}
