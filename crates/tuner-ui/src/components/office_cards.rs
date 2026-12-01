//! # Live Multi-Profile Office Topic Cards & Navigation (`components/office_cards.rs`)
//!
//! ## Overview
//! Deduplicates active/attention `TopicSeatView` items across Virtual Office desks, renders
//! `.live-topic-card` tiles (`[data-seat-anchor]`, per-topic engine/model badge), and handles
//! 1-click session navigation or `@profile` Draft launch from `#office-stage`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-cards, #live-topic-card, #seat-anchor, #office-navigation

use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::actions::{load_sessions, notify_inspector_refresh, select_session};
use crate::utils::dom::focus_by_id;
use dioxus::prelude::*;
use std::collections::{HashMap, HashSet};
use tuner_proto::office::{DeskStatusView, OfficeBotSpec, OfficeStateSnapshot, TopicSeatView};

/// Computes `(profile_count, unique_active_topics, unique_attention_topics)` from an office snapshot.
pub fn compute_office_counts(snap: &OfficeStateSnapshot) -> (usize, usize, usize) {
    let mut seen = HashSet::new();
    let mut attn = HashSet::new();
    for desk in &snap.desks {
        for seat in &desk.seats {
            seen.insert(seat.session_key.as_str());
            if seat.needs_attention {
                attn.insert(seat.session_key.as_str());
            }
        }
    }
    (snap.desks.len(), seen.len(), attn.len())
}

/// Aggregated active or attention-awaiting topic rendered inside `.live-topics-grid`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveTopicEntry {
    /// Underlying seat telemetry.
    pub seat: TopicSeatView,
    /// Primary owning/first desk bot (`[data-seat-anchor="{primary_bot.id}:{session_key}"]`).
    pub primary_bot: OfficeBotSpec,
    /// Participating profiles on this topic.
    pub profiles: Vec<OfficeBotSpec>,
}

/// Collects unique active topics across `desks`, sorting `needs_attention` items first.
pub fn collect_unique_active_topics(desks: &[DeskStatusView]) -> Vec<ActiveTopicEntry> {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, ActiveTopicEntry> = HashMap::new();

    for desk in desks {
        for seat in &desk.seats {
            if let Some(existing) = by_key.get_mut(&seat.session_key) {
                if !existing.profiles.iter().any(|p| p.id == desk.bot.id) {
                    existing.profiles.push(desk.bot.clone());
                }
                if seat.needs_attention {
                    existing.seat.needs_attention = true;
                }
                if existing.seat.preview.is_empty() && !seat.preview.is_empty() {
                    existing.seat.preview = seat.preview.clone();
                }
            } else {
                order.push(seat.session_key.clone());
                by_key.insert(
                    seat.session_key.clone(),
                    ActiveTopicEntry {
                        seat: seat.clone(),
                        primary_bot: desk.bot.clone(),
                        profiles: vec![desk.bot.clone()],
                    },
                );
            }
        }
    }

    let mut out: Vec<ActiveTopicEntry> = order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.seat.needs_attention));
    out
}

/// Closes `#office-stage`, switches to `bot_id`, opens a clean Web Draft, and focuses `#chat-input`.
pub fn start_draft_with_part(mut state: AppState, bot_id: String) {
    state.office_open.set(false);
    state.transport_tab.set("web".to_string());
    state.show_archived.set(false);
    state.active_profile.set(bot_id);
    wasm_bindgen_futures::spawn_local(async move {
        select_session(state, None).await;
        notify_inspector_refresh(state);
        focus_by_id("chat-input");
    });
}

/// Closes `#office-stage` and opens `session_key` inside the main Chat View.
pub fn open_office_session_in_chat(mut state: AppState, session_key: String) {
    state.office_open.set(false);
    wasm_bindgen_futures::spawn_local(async move {
        load_sessions(state).await;
        let target = state
            .sessions
            .peek()
            .iter()
            .find(|s| s.session_key == session_key)
            .cloned();
        if let Some(sess) = target {
            if *state.transport_tab.peek() != sess.transport {
                state.transport_tab.set(sess.transport.clone());
            }
            if sess.archived {
                state.show_archived.set(true);
            }
            let cur_prof = state.active_profile.peek().clone();
            if cur_prof != "all" && sess.owner_bot_id != cur_prof {
                let next_prof = if sess.owner_bot_id.is_empty() {
                    "default".to_string()
                } else {
                    sess.owner_bot_id.clone()
                };
                state.active_profile.set(next_prof);
            }
            select_session(state, Some(sess)).await;
            notify_inspector_refresh(state);
        }
    });
}

fn short_model(model: &str) -> &str {
    model.strip_prefix("antigravity-").unwrap_or(model)
}

/// Renders a single `.live-topic-card` inside `.live-topics-grid`.
#[component]
pub fn LiveTopicCard(entry: ActiveTopicEntry, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let sk = entry.seat.session_key.clone();
    let sk_click = sk.clone();
    let anchor = format!("{}:{}", entry.primary_bot.id, sk);
    let card_cls = if entry.seat.needs_attention {
        "live-topic-card seat-pod working has-attn"
    } else {
        "live-topic-card seat-pod working"
    };
    let (pill_cls, pill_txt) = if entry.seat.needs_attention {
        ("pill pill-warn", format!("❗ {}", t(lang, "officeNeedsOwnerBadge")))
    } else if entry.seat.bot_only {
        ("pill", t(lang, "botOnlyRoomTag").to_string())
    } else {
        ("pill pill-ok", format!("● {}", t(lang, "voiceRunningBadge")))
    };
    let tr_label = if entry.seat.transport == "tg" { "✈️ Telegram" } else { "🌐 Web" };
    let prov = if entry.seat.provider.is_empty() { "antigravity" } else { &entry.seat.provider };
    let engine_label = format!("{prov} · {}", short_model(&entry.seat.model));
    let show_preview = !entry.seat.preview.is_empty() && entry.seat.preview != entry.seat.title;

    rsx! {
        article {
            class: "{card_cls}",
            "data-seat-anchor": "{anchor}",
            "data-session-key": "{sk}",
            onclick: move |_| open_office_session_in_chat(state, sk_click.clone()),
            div { class: "live-topic-top",
                div { class: "live-topic-profs",
                    for (idx, p) in entry.profiles.iter().enumerate() {
                        if idx > 0 {
                            span { class: "muted", "×" }
                        }
                        {
                            let av = if p.avatar.is_empty() { "🗂️" } else { p.avatar.as_str() };
                            rsx! {
                                span { class: "live-topic-prof",
                                    "{av} {p.name} "
                                    span { class: "mono", "@{p.id}" }
                                }
                            }
                        }
                    }
                }
                span { class: "{pill_cls}", "{pill_txt}" }
            }
            div { class: "live-topic-title", "{entry.seat.title}" }
            if show_preview {
                div { class: "live-topic-preview muted", "{entry.seat.preview}" }
            }
            div { class: "live-topic-meta",
                span { "{tr_label}" }
                span { class: "live-topic-engine mono", "{engine_label}" }
            }
        }
    }
}
