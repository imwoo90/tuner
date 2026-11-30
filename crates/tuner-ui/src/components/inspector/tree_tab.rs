//! # Subagent, Swarm & Warm Pool Tree Tab (`components/inspector/tree_tab.rs`)
//!
//! ## Overview
//! Fetches `GET /dashboard/api/subagents?session_key=...` and renders `#btn-refresh-tree`,
//! `"Warm Pools"` counters, per-session CLI PIDs, and recursive subagent/swarm/task nodes.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #tree-tab, #warm-pools, #subagents-inspector, #swarm-tree

use crate::api::http::api_fetch;
use crate::api::{AgentTreeNodeDto, SessionPidsDto, SubagentsResponse, WarmPoolCountsDto};
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;

#[component]
fn WarmPoolsHeaderCard(
    wp: WarmPoolCountsDto,
    pids: Option<SessionPidsDto>,
    lang: Lang,
    mut manual_seq: Signal<u64>,
) -> Element {
    rsx! {
        div { class: "card",
            div { class: "card-row",
                strong { "{t(lang, \"warmPoolsTitle\")}" }
                button {
                    id: "btn-refresh-tree",
                    class: "btn btn-sm",
                    r#type: "button",
                    onclick: move |_| {
                        let next = manual_seq.peek().wrapping_add(1);
                        manual_seq.set(next);
                    },
                    "{t(lang, \"refresh\")}"
                }
            }
            div { class: "card-row",
                span { class: "pill", "agy {wp.agy}" }
                span { class: "pill", "claude {wp.claude}" }
                span { class: "pill", "codex {wp.codex}" }
            }
            if let Some(sp) = pids {
                {
                    let agy_s = sp.agy.map(|p| p.to_string()).unwrap_or_else(|| "-".into());
                    let cl_s = sp.claude.map(|p| p.to_string()).unwrap_or_else(|| "-".into());
                    let cx_s = sp.codex.map(|p| p.to_string()).unwrap_or_else(|| "-".into());
                    rsx! {
                        details { class: "cot-block",
                            summary { "{t(lang, \"pidDetails\")}" }
                            div { class: "cot-body mono", "agy: {agy_s} · claude: {cl_s} · codex: {cx_s}" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TreeNodeCard(node: AgentTreeNodeDto, lang: Lang) -> Element {
    let short_id: String = node.conversation_id.chars().take(8).collect();
    let title_txt = if node.is_root {
        t(lang, "rootSession").to_string()
    } else {
        node.label.clone().unwrap_or_else(|| t(lang, "childSession").to_string())
    };

    rsx! {
        div { class: "card",
            div { class: "card-row",
                strong {
                    "{title_txt} "
                    span { class: "muted mono", "#{short_id}" }
                }
            }
            if let Some(ls) = &node.latest_step {
                {
                    let st_cls = if ls.status == "RUNNING" {
                        "pill pill-ok"
                    } else if ls.status == "ERROR" {
                        "pill pill-warn"
                    } else {
                        "pill"
                    };
                    let badge = if !ls.status.is_empty() {
                        ls.status.as_str()
                    } else if !ls.r#type.is_empty() {
                        ls.r#type.as_str()
                    } else {
                        "-"
                    };
                    let idx_txt = ls.step_index.map(|i| format!("#{i} ")).unwrap_or_default();
                    let tools_txt = if ls.tools.is_empty() {
                        String::new()
                    } else {
                        format!(" · 🛠 {}", ls.tools.join(", "))
                    };
                    rsx! {
                        div { class: "muted mono", style: "margin-top:4px;",
                            span { class: "{st_cls}", "{badge}" }
                            " {idx_txt}{ls.r#type}{tools_txt}"
                        }
                    }
                }
            }
            for (idx, sub) in node.subagents.iter().enumerate() {
                {
                    let role_txt = if sub.role.is_empty() { t(lang, "subagentFallback") } else { sub.role.as_str() };
                    rsx! {
                        div { key: "sub-{idx}-{sub.conversation_id}", class: "muted",
                            "↳ "
                            strong { "{role_txt}" }
                            " "
                            span { class: "pill", "{sub.state}" }
                        }
                    }
                }
            }
            for (idx, m) in node.swarm_members.iter().enumerate() {
                {
                    let mdl = if m.model.is_empty() { "-" } else { m.model.as_str() };
                    let mst = if m.state.is_empty() { "-" } else { m.state.as_str() };
                    rsx! {
                        div { key: "swm-{idx}-{m.name}", class: "muted",
                            "🐝 "
                            strong { "{m.name}" }
                            " ({mdl}) · {mst}"
                        }
                    }
                }
            }
            for tk in &node.tasks {
                details { key: "tsk-{tk.task_id}", class: "cot-block",
                    summary { "{t(lang, \"bgTaskPrefix\")}: {tk.task_id}" }
                    pre { class: "code-pre", "{tk.tail}" }
                }
            }
        }
    }
}

/// Renders the `tree` (`Agents`) tab inside `#inspector-content`.
#[component]
pub fn TreeTabPane(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let mut tree_res = use_signal(|| None::<Result<SubagentsResponse, u16>>);
    let manual_seq = use_signal(|| 0u64);

    use_effect(move || {
        let sk = state.active_session_key.read().clone();
        let _ = *state.inspector_refresh_seq.read();
        let _ = *manual_seq.read();
        spawn(async move {
            let url = format!("/dashboard/api/subagents?session_key={}", encode_uri_component(&sk));
            let val = match api_fetch(&url, "GET", "", None).await {
                Ok(res) if res.ok() => Some(Ok(res.json::<SubagentsResponse>().unwrap_or_default())),
                Ok(res) => Some(Err(res.status)),
                Err(_) => Some(Err(0)),
            };
            if let Ok(mut w) = tree_res.try_write() {
                *w = val;
            }
        });
    });

    let Some(loaded) = tree_res.read().clone() else {
        return rsx! {
            div { class: "inspector-loading", role: "status", "aria-live": "polite",
                span { class: "loading-spinner", "aria-hidden": "true" }
                span { "{t(lang, \"loadingTree\")}" }
            }
        };
    };

    let data = match loaded {
        Ok(d) => d,
        Err(code) => {
            let st_str = code.to_string();
            return rsx! {
                div { class: "alert alert-danger",
                    "{t_vars(lang, \"treeLoadError\", &[(\"status\", &st_str)])}"
                }
            };
        }
    };

    let total_subs: usize = data
        .nodes
        .iter()
        .map(|n| n.subagents.len() + n.swarm_members.len())
        .sum();
    let is_idle_single = data.nodes.is_empty()
        || (data.nodes.len() == 1 && total_subs == 0 && data.nodes[0].tasks.is_empty());

    rsx! {
        WarmPoolsHeaderCard { wp: data.warm_pools, pids: data.session_pids, lang, manual_seq }
        if is_idle_single {
            div { class: "card",
                div { class: "muted", "{t(lang, \"noActiveSubagents\")}" }
            }
        } else {
            for (idx, n) in data.nodes.into_iter().enumerate() {
                TreeNodeCard { key: "tnode-{idx}-{n.conversation_id}", node: n, lang }
            }
        }
    }
}
