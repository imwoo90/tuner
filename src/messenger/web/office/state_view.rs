//! # Live Multi-Profile Situation Snapshot Builder (`office/state_view.rs`)
//!
//! ## Overview
//! Serializes the live multi-profile execution state (`desks`, per-topic `TopicSeatView` with
//! active `provider`/`model`, inter-profile `links`, and `rooms`) for `/dashboard/api/office/state`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-state-view, #profile-telemetry, #active-topics

use super::bots::OfficeBotSpec;
use super::coordinator::RECENT_LINK_TTL_MS;
use super::rooms::{list_all_room_metas, RoomMeta};
use super::{registry_for, WebAppCtx};
use crate::messenger::web::api_sessions::check_busy_and_asking;
use crate::session::data::SessionData;
use chrono::Utc;
use serde::Serialize;
use std::collections::HashMap;

/// Active or attention-awaiting topic entry running under a Profile.
#[derive(Clone, Debug, Serialize)]
pub struct TopicSeatView {
    /// Composite session key (`web:0:<tid>` or `tg:<cid>:<tid>`).
    pub session_key: String,
    /// Human-readable topic title.
    pub title: String,
    /// Originating transport (`web` or `tg`).
    pub transport: String,
    /// Effective CLI provider selected for this topic (`antigravity`, `claude`, `codex`).
    pub provider: String,
    /// Effective canonical model selected for this topic.
    pub model: String,
    /// True when this room is an internal cross-profile huddle (`bot_only`).
    pub bot_only: bool,
    /// Live activity snippet for this topic.
    pub preview: String,
    /// True when this topic awaits owner `AskQuestion` or `@owner` review.
    pub needs_attention: bool,
}

/// Serialized live Profile status for `/dashboard/api/office/state`.
#[derive(Clone, Debug, Serialize)]
pub struct DeskStatusView {
    /// Profile / Bot specification.
    pub bot: OfficeBotSpec,
    /// True when at least one topic is active or awaiting attention in this Profile.
    pub seated: bool,
    /// Number of concurrent active/attention topics in this Profile.
    pub active_count: usize,
    /// Session keys currently active in this Profile.
    pub active_session_keys: Vec<String>,
    /// Active / attention-awaiting topics with their per-topic engine & model metadata.
    pub seats: Vec<TopicSeatView>,
    /// True when at least one topic in this Profile awaits owner attention or `AskQuestion`.
    pub needs_attention: bool,
    /// Session keys requiring owner attention (`[!]`).
    pub attention_keys: Vec<String>,
    /// Latest live activity snippet across active topics.
    pub latest_preview: Option<String>,
}

struct SessionLookupEntry {
    title: String,
    transport: String,
    provider: String,
    model: String,
    def_busy: bool,
    def_asking: bool,
}

async fn collect_session_lookup(
    ctx: &WebAppCtx,
    metas: &HashMap<String, RoomMeta>,
) -> HashMap<String, SessionLookupEntry> {
    let all = ctx.sessions.list_all().await.unwrap_or_default();
    let mut map = HashMap::with_capacity(all.len());
    for s in &all {
        let sk = s.session_key().storage_key();
        let is_def = metas.get(&sk).map(|m| m.owner_bot_id.as_str()).unwrap_or("default") == "default";
        let (busy, asking) = if is_def { check_busy_and_asking(ctx, s).await } else { (false, false) };
        let (provider, model, _) = SessionData::resolve_effective_target(Some(s), &ctx.config);
        let title = s.topic_name.clone().unwrap_or_else(|| sk.clone());
        map.insert(
            sk,
            SessionLookupEntry {
                title,
                transport: s.transport.clone(),
                provider,
                model,
                def_busy: busy,
                def_asking: asking,
            },
        );
    }
    map
}

fn build_seats_for_profile(
    bot: &OfficeBotSpec,
    active_keys: &[String],
    active_map: &HashMap<String, String>,
    metas: &HashMap<String, RoomMeta>,
    sess_map: &HashMap<String, SessionLookupEntry>,
    attn_keys: &[String],
) -> Vec<TopicSeatView> {
    active_keys
        .iter()
        .map(|sk| {
            let info = sess_map.get(sk);
            let bot_only = metas.get(sk).is_some_and(|m| m.bot_only);
            TopicSeatView {
                session_key: sk.clone(),
                title: info.map(|i| i.title.clone()).unwrap_or_else(|| sk.clone()),
                transport: info.map(|i| i.transport.clone()).unwrap_or_else(|| "web".to_string()),
                provider: info.map(|i| i.provider.clone()).unwrap_or_else(|| bot.provider.clone()),
                model: info.map(|i| i.model.clone()).unwrap_or_else(|| bot.model.clone()),
                bot_only,
                preview: active_map.get(sk).cloned().unwrap_or_default(),
                needs_attention: attn_keys.contains(sk),
            }
        })
        .collect()
}

fn build_desk_view(
    bot: OfficeBotSpec,
    desk_runs: &HashMap<String, HashMap<String, String>>,
    metas: &HashMap<String, RoomMeta>,
    sess_map: &HashMap<String, SessionLookupEntry>,
) -> DeskStatusView {
    let mut active_map = desk_runs.get(&bot.id).cloned().unwrap_or_default();
    let mut attn_keys: Vec<String> = metas
        .values()
        .filter(|m| m.needs_owner_attention && (m.owner_bot_id == bot.id || m.participants.contains(&bot.id)))
        .map(|m| m.session_key.clone())
        .collect();
    if bot.id == "default" {
        for (sk, info) in sess_map {
            if info.def_busy {
                active_map.entry(sk.clone()).or_insert_with(|| info.title.clone());
            }
            if info.def_asking && !attn_keys.contains(sk) {
                attn_keys.push(sk.clone());
            }
        }
    }
    for ak in &attn_keys {
        active_map.entry(ak.clone()).or_insert_with(|| {
            sess_map.get(ak).map(|i| i.title.clone()).unwrap_or_else(|| ak.clone())
        });
    }
    let mut active_keys: Vec<String> = active_map.keys().cloned().collect();
    active_keys.sort();
    let seats = build_seats_for_profile(&bot, &active_keys, &active_map, metas, sess_map, &attn_keys);
    let latest_preview = seats.first().map(|s| s.preview.clone());
    DeskStatusView {
        seated: !seats.is_empty(),
        active_count: seats.len(),
        active_session_keys: active_keys,
        seats,
        needs_attention: !attn_keys.is_empty(),
        attention_keys: attn_keys,
        latest_preview,
        bot,
    }
}

/// Computes the full live Multi-Profile Office snapshot (`desks`, `links`, `rooms`).
pub async fn build_office_state_json(ctx: &WebAppCtx) -> serde_json::Value {
    let reg = registry_for(ctx);
    let bots = reg.bots.read().await.clone();
    let metas = list_all_room_metas(&ctx.tuner_home);
    let sess_map = collect_session_lookup(ctx, &metas).await;
    let now_ms = Utc::now().timestamp_millis();
    let (desk_runs, links) = {
        let mut live = reg.live.lock().await;
        live.links.retain(|l| l.in_flight || now_ms - l.updated_at_ms < RECENT_LINK_TTL_MS);
        (live.desk_runs.clone(), live.links.clone())
    };
    let desks: Vec<DeskStatusView> = bots
        .into_iter()
        .map(|b| build_desk_view(b, &desk_runs, &metas, &sess_map))
        .collect();
    serde_json::json!({ "desks": desks, "links": links, "rooms": metas })
}
