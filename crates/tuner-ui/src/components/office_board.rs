//! # Live Multi-Profile Virtual Office Control Board (`components/office_board.rs`)
//!
//! ## Overview
//! Renders `section#office-stage` matching legacy `office.js` (`v0.3.4`): profile roster bar
//! (`[data-part-zone]`, `[data-new-chat-part]`), cross-profile collaboration flow pills
//! (`.office-comm-pill.flow`), zero `<select>` dropdowns, `.office-calm-empty` idle state, and
//! `.live-topics-grid` cards (`<LiveTopicCard />`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-stage, #virtual-office, #office-roster, #collab-flow

use crate::components::office_cards::{
    LiveTopicCard, collect_unique_active_topics, open_office_session_in_chat, start_draft_with_part,
};
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::refresh_office_state;
use crate::utils::dom::{focus_by_id, is_drawer_mobile_viewport};
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use tuner_proto::office::{ActiveCommLink, DeskStatusView};

#[component]
fn OfficeRosterBar(desks: Vec<DeskStatusView>, lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    rsx! {
        section { class: "office-roster-bar",
            div { class: "office-roster-chips",
                for d in desks {
                    {
                        let bid = d.bot.id.clone();
                        let bid_click = bid.clone();
                        let mut cls = String::from("office-profile-pill");
                        if d.seated {
                            cls.push_str(" working");
                        }
                        if d.needs_attention {
                            cls.push_str(" attn");
                        }
                        let avatar = if d.bot.avatar.is_empty() { "🗂️" } else { &d.bot.avatar };
                        let title_txt = t_vars(lang, "officeNewChatPartTitle", &[("name", &d.bot.name)]);
                        let st_txt = if d.needs_attention {
                            format!("❗ {}", d.attention_keys.len().max(1))
                        } else if d.seated {
                            format!("● {}", d.active_count)
                        } else {
                            String::new()
                        };
                        rsx! {
                            button {
                                key: "roster-{bid}",
                                r#type: "button",
                                class: "{cls}",
                                "data-part-zone": "{bid}",
                                "data-new-chat-part": "{bid}",
                                title: "{title_txt}",
                                onclick: move |_| start_draft_with_part(state, bid_click.clone()),
                                span { "{avatar}" }
                                strong { "{d.bot.name}" }
                                span { class: "muted mono", "@{bid}" }
                                if !st_txt.is_empty() {
                                    span { class: "office-profile-cnt", "{st_txt}" }
                                }
                            }
                        }
                    }
                }
                button {
                    id: "btn-office-add-profile",
                    r#type: "button",
                    class: "office-add-part-pill",
                    title: "{t(lang, \"profileSwitcherTitle\")}",
                    onclick: move |ev| {
                        ev.stop_propagation();
                        if is_drawer_mobile_viewport() {
                            state.sidebar_open.set(true);
                            state.inspector_mobile_open.set(false);
                        }
                        state.profile_menu_open.set(true);
                        state.profile_creating.set(true);
                        wasm_bindgen_futures::spawn_local(async move {
                            TimeoutFuture::new(30).await;
                            focus_by_id("inp-new-profile-name");
                        });
                    },
                    "{t(lang, \"officeAddProfilePill\")}"
                }
            }
            div { class: "office-roster-hint muted", "{t(lang, \"officeCollabHint\")}" }
        }
    }
}

#[component]
fn OfficeCollabFlowSection(links: Vec<ActiveCommLink>, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let peer_links: Vec<ActiveCommLink> = links
        .into_iter()
        .filter(|lnk| lnk.from_actor != "owner" && lnk.from_actor != lnk.to_bot)
        .collect();
    if peer_links.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "office-board-section",
            div { class: "office-sec-title", "{t(lang, \"officeCollabSectionTitle\")}" }
            div { class: "office-collab-flow-row",
                for (idx, lnk) in peer_links.into_iter().enumerate() {
                    {
                        let sk = lnk.session_key.clone();
                        let sk_click = sk.clone();
                        let pill_cls = if lnk.in_flight {
                            "office-comm-pill flow live"
                        } else {
                            "office-comm-pill flow"
                        };
                        let title_txt = lnk
                            .topic_name
                            .clone()
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| lnk.preview.clone());
                        rsx! {
                            button {
                                key: "flow-{idx}-{sk}",
                                r#type: "button",
                                class: "{pill_cls}",
                                "data-session-key": "{sk}",
                                onclick: move |_| open_office_session_in_chat(state, sk_click.clone()),
                                span { class: "mono", "@{lnk.from_actor} ↔ @{lnk.to_bot}" }
                                if !title_txt.is_empty() {
                                    span { class: "muted", "· {title_txt}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn OfficeActiveTopicsSection(active_topics: Vec<crate::components::office_cards::ActiveTopicEntry>, lang: Lang) -> Element {
    if active_topics.is_empty() {
        return rsx! {
            div { class: "office-calm-empty",
                div { class: "office-calm-title", "{t(lang, \"officeEmptyBoardTitle\")}" }
                div { class: "muted", "{t(lang, \"officeEmptyBoardSub\")}" }
            }
        };
    }
    let cnt = active_topics.len().to_string();
    let title = t_vars(lang, "officeActiveSectionTitle", &[("count", &cnt)]);
    rsx! {
        section { class: "office-board-section",
            div { class: "office-sec-title", "{title}" }
            div { class: "live-topics-grid",
                for item in active_topics {
                    LiveTopicCard { key: "topic-{item.seat.session_key}", entry: item, lang }
                }
            }
        }
    }
}

/// Renders the `#office-stage` Virtual Office Control Board.
#[component]
pub fn OfficeStage() -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let is_open = *state.office_open.read();
    let snap = state.office_state.read().clone();

    use_effect(move || {
        if *state.office_open.read() {
            wasm_bindgen_futures::spawn_local(async move {
                while *state.office_open.peek() {
                    refresh_office_state(state).await;
                    TimeoutFuture::new(800).await;
                }
            });
        }
    });

    let active_topics = collect_unique_active_topics(&snap.desks);
    let stage_cls = if is_open { "office-stage" } else { "office-stage hidden" };

    rsx! {
        section {
            id: "office-stage",
            class: "{stage_cls}",
            role: "region",
            "aria-label": "Virtual Office Stage",
            div { id: "office-floor-wrap", class: "office-floor-wrap",
                svg { id: "office-comm-svg", class: "office-comm-svg", "aria-hidden": "true" }
                div { id: "office-link-pills", class: "office-link-pills" }
                div { id: "office-desks-grid", class: "office-desks-grid",
                    OfficeRosterBar { desks: snap.desks, lang }
                    OfficeCollabFlowSection { links: snap.links, lang }
                    OfficeActiveTopicsSection { active_topics, lang }
                }
            }
        }
    }
}
