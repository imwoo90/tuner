//! # Left Navigation Sidebar (`components/sidebar.rs`)
//!
//! ## Overview
//! Renders `aside#sidebar` combining `<SidebarTopSection />`, date-grouped `#session-list`
//! (`pinned`, `today`, `yesterday`, `prev7`, `prev30`, `older`), `.archive-mode-banner`, and
//! `.sidebar-footer` (`#btn-toggle-archived`, `#btn-prune-sessions`, `#btn-lang`, `#btn-theme`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #sidebar, #session-list, #archive-drawer, #date-buckets

use crate::components::sidebar_row::SessionRowItem;
use crate::components::sidebar_top::SidebarTopSection;
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::prune_old_sessions;
use crate::state::chat_actions::{switch_ui_lang, toggle_theme};
use dioxus::prelude::*;
use tuner_proto::dto::SessionSummaryDto;

const BUCKET_ORDER: &[(&str, &str)] = &[
    ("pinned", "grpPinned"),
    ("today", "grpToday"),
    ("yesterday", "grpYesterday"),
    ("prev7", "grpPrev7"),
    ("prev30", "grpPrev30"),
    ("older", "grpOlder"),
];

fn local_today_start_ms() -> f64 {
    let now = js_sys::Date::new_0();
    js_sys::Date::new_with_year_month_day(
        now.get_full_year(),
        now.get_month() as i32,
        now.get_date() as i32,
    )
    .get_time()
}

fn bucket_session(s: &SessionSummaryDto, today_start_ms: f64) -> &'static str {
    if s.pinned {
        return "pinned";
    }
    let ts = js_sys::Date::parse(&s.last_active);
    if !ts.is_finite() {
        return "older";
    }
    let day_ms = 86_400_000.0;
    if ts >= today_start_ms {
        "today"
    } else if ts >= today_start_ms - day_ms {
        "yesterday"
    } else if ts >= today_start_ms - 7.0 * day_ms {
        "prev7"
    } else if ts >= today_start_ms - 30.0 * day_ms {
        "prev30"
    } else {
        "older"
    }
}

fn matches_profile(s: &SessionSummaryDto, prof_filter: &str) -> bool {
    prof_filter == "all" || s.owner_bot_id == prof_filter || s.participants.iter().any(|p| p == prof_filter)
}

fn is_effectively_archived(s: &SessionSummaryDto) -> bool {
    s.archived && !s.pinned && !s.busy && !s.needs_owner_attention
}

fn filter_sidebar_sessions(
    all: Vec<SessionSummaryDto>,
    active_tr: &str,
    prof_filter: &str,
    show_arch: bool,
    query: &str,
) -> Vec<SessionSummaryDto> {
    all.into_iter()
        .filter(|s| {
            if s.transport != active_tr || !matches_profile(s, prof_filter) {
                return false;
            }
            if query.is_empty() && show_arch != is_effectively_archived(s) {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {}",
                s.topic_name.as_deref().unwrap_or(""),
                s.session_key,
                s.provider,
                s.model
            )
            .to_lowercase();
            hay.contains(query)
        })
        .collect()
}

#[component]
fn SidebarFooterBar(lang: Lang, show_arch: bool, arch_cnt: usize) -> Element {
    let mut state = use_context::<AppState>();
    let is_dark = *state.is_dark.read();
    let theme_icon = if is_dark { "☀" } else { "☾" };
    let theme_title = if is_dark { t(lang, "switchToLight") } else { t(lang, "switchToDark") };
    let arch_cnt_str = arch_cnt.to_string();
    let arch_btn_txt = if show_arch {
        t(lang, "backToActiveTopics").to_string()
    } else {
        t_vars(lang, "archiveDrawerBtn", &[("count", &arch_cnt_str)])
    };
    let arch_btn_cls = if show_arch {
        "ghost-btn sidebar-archive-btn active"
    } else {
        "ghost-btn sidebar-archive-btn"
    };
    let prune_txt = state.prune_toast.read().clone().unwrap_or_else(|| t(lang, "pruneBtn").into());

    rsx! {
        div { class: "sidebar-footer",
            button {
                id: "btn-toggle-archived",
                class: "{arch_btn_cls}",
                r#type: "button",
                title: "{arch_btn_txt}",
                onclick: move |_| {
                    let cur = *state.show_archived.peek();
                    state.show_archived.set(!cur);
                },
                "{arch_btn_txt}"
            }
            button {
                id: "btn-prune-sessions",
                class: "ghost-btn sidebar-prune-btn",
                r#type: "button",
                title: "{t(lang, \"pruneBtnTitle\")}",
                onclick: move |_| {
                    wasm_bindgen_futures::spawn_local(async move {
                        prune_old_sessions(state).await;
                    });
                },
                "{prune_txt}"
            }
            div { class: "sidebar-footer-prefs",
                button {
                    id: "btn-lang",
                    class: "ghost-btn lang-btn",
                    r#type: "button",
                    title: "{t(lang, \"langToggleTitle\")}",
                    onclick: move |_| switch_ui_lang(state, None),
                    "{lang.badge()}"
                }
                button {
                    id: "btn-theme",
                    class: "ghost-icon-btn",
                    r#type: "button",
                    "aria-label": "Theme",
                    title: "{theme_title}",
                    onclick: move |_| toggle_theme(state),
                    "{theme_icon}"
                }
            }
        }
    }
}

#[component]
fn ArchiveModeBanner(lang: Lang, is_tg: bool, arch_cnt: usize) -> Element {
    let mut state = use_context::<AppState>();
    let tr_lbl = if is_tg { t(lang, "segTg") } else { t(lang, "segWeb") };
    let cnt_str = arch_cnt.to_string();
    let txt = t_vars(lang, "archiveBannerTitle", &[("transport", tr_lbl), ("count", &cnt_str)]);

    rsx! {
        div { class: "archive-mode-banner",
            span { class: "archive-banner-label", "{txt}" }
            button {
                class: "ghost-btn archive-banner-back",
                r#type: "button",
                onclick: move |_| state.show_archived.set(false),
                "{t(lang, \"backToActiveTopics\")}"
            }
        }
    }
}

/// Renders the left `#sidebar` navigation drawer.
#[component]
pub fn Sidebar() -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let active_tr = state.transport_tab.read().clone();
    let is_tg = active_tr == "tg";
    let tg_connected = *state.telegram_connected.read();
    let show_arch = *state.show_archived.read();
    let query = state.search_query.read().trim().to_lowercase();
    let prof_filter = state.active_profile.read().clone();
    let all_sessions = state.sessions.read().clone();

    let web_cnt = all_sessions.iter().filter(|s| s.transport == "web" && matches_profile(s, &prof_filter) && is_effectively_archived(s) == show_arch).count();
    let tg_cnt = all_sessions.iter().filter(|s| s.transport == "tg" && matches_profile(s, &prof_filter) && is_effectively_archived(s) == show_arch).count();
    let arch_cnt = all_sessions.iter().filter(|s| s.transport == active_tr && matches_profile(s, &prof_filter) && is_effectively_archived(s)).count();

    let filtered = filter_sidebar_sessions(all_sessions, &active_tr, &prof_filter, show_arch, &query);
    let today_ms = local_today_start_ms();
    let sb_cls = if *state.sidebar_open.read() { "sidebar open" } else { "sidebar" };
    let empty_msg = if !query.is_empty() {
        t(lang, "noMatchingSessions")
    } else if show_arch {
        if is_tg { t(lang, "emptyArchivedTg") } else { t(lang, "emptyArchivedWeb") }
    } else if is_tg {
        t(lang, "emptyNoTgSessions")
    } else {
        t(lang, "emptyNoWebSessions")
    };

    rsx! {
        aside { id: "sidebar", class: "{sb_cls}", "aria-label": "Chats",
            SidebarTopSection { web_cnt, tg_cnt }
            div { id: "session-list", class: "session-list",
                if show_arch {
                    ArchiveModeBanner { lang, is_tg, arch_cnt }
                }
                if is_tg && !show_arch {
                    div { class: "sidebar-hint",
                        if tg_connected { "{t(lang, \"tgTabHint\")}" } else { "{t(lang, \"tgDisconnectedHint\")}" }
                    }
                }
                if filtered.is_empty() {
                    div { class: "muted sidebar-empty-note", style: "padding:12px 10px;", "{empty_msg}" }
                } else {
                    for &(b_key, i18n_key) in BUCKET_ORDER {
                        {
                            let group: Vec<SessionSummaryDto> = filtered.iter().filter(|s| bucket_session(s, today_ms) == b_key).cloned().collect();
                            if group.is_empty() {
                                rsx! {}
                            } else {
                                let hdr_txt = if b_key == "pinned" { format!("📌 {}", t(lang, i18n_key)) } else { t(lang, i18n_key).to_string() };
                                rsx! {
                                    div { key: "grp-{b_key}", class: "session-group-label", "data-bucket": "{b_key}", "{hdr_txt}" }
                                    for item in group {
                                        SessionRowItem { key: "{item.session_key}", session: item }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            SidebarFooterBar { lang, show_arch, arch_cnt }
        }
    }
}
