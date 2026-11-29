//! # Virtual Office Live Part Seat Telemetry & `@Mention` Wave Barrier (`office/coordinator.rs`)
//!
//! ## Overview
//! Tracks real-time active topic seats per Part (`TopicSeatView`), inter-part communication links,
//! and parallel multi-mention wave barriers (`Fan-out` -> wait for all mentioned siblings in
//! wave -> `Fan-in` next wave) so multi-part discussions converge deterministically.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-coordinator, #wave-barrier, #part-seats, #comm-links

use super::bots::OfficeBotSpec;
use super::rooms::{list_all_room_metas, RoomMeta};
use super::{registry_for, WebAppCtx};
use crate::messenger::web::api_sessions::check_busy_and_asking;
use crate::messenger::web::events::WebEvent;
use chrono::Utc;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(crate) const RECENT_LINK_TTL_MS: i64 = 12_000;

/// Real-time communication link connecting `from_actor` to `to_bot` on the Virtual Office floor.
#[derive(Clone, Debug, Serialize)]
pub struct ActiveCommLink {
    /// Room storage key where the interaction is happening.
    pub session_key: String,
    /// Optional human-readable room title.
    pub topic_name: Option<String>,
    /// Originating actor (`"owner"` or caller `bot_id`).
    pub from_actor: String,
    /// Target `bot_id` currently working or addressed.
    pub to_bot: String,
    /// Short preview of the handoff or active work.
    pub preview: String,
    /// True while `to_bot` is actively executing this turn; false during short post-turn glow.
    pub in_flight: bool,
    /// Epoch milliseconds of most recent update.
    pub updated_at_ms: i64,
}

/// Active parallel `@mention` wave for a single room.
#[derive(Clone, Debug, Default)]
pub struct PendingWave {
    /// Parts currently executing in the active parallel wave.
    pub in_flight: HashSet<String>,
    /// Next-wave `(caller_bot_id, target_bot_id)` pairs queued until `in_flight` drains to zero.
    pub deferred_next: Vec<(String, String)>,
    /// True while transitioning between wave `N` completion and wave `N + 1` registration.
    pub handing_off: bool,
}

/// In-memory live state across all Virtual Office Parts and rooms.
#[derive(Default)]
pub struct OfficeLiveState {
    /// Active `(session_key -> preview)` runs per `bot_id`.
    pub desk_runs: HashMap<String, HashMap<String, String>>,
    /// Active and recently completed inter-part communication links.
    pub links: Vec<ActiveCommLink>,
    /// Per-room parallel `@mention` barrier state.
    pub waves: HashMap<String, PendingWave>,
}

/// Individual seated worker representing one active or attention-awaiting topic inside a Part zone.
#[derive(Clone, Debug, Serialize)]
pub struct TopicSeatView {
    /// Composite session key (`web:0:<tid>` or `tg:<cid>:<tid>`).
    pub session_key: String,
    /// Human-readable topic title.
    pub title: String,
    /// Originating transport (`web` or `tg`).
    pub transport: String,
    /// Live activity snippet for this topic seat.
    pub preview: String,
    /// True when this topic awaits owner `AskQuestion` or `@owner` review.
    pub needs_attention: bool,
}

/// Serialized live Part zone status for `/dashboard/api/office/state`.
#[derive(Clone, Debug, Serialize)]
pub struct DeskStatusView {
    /// Part specification.
    pub bot: OfficeBotSpec,
    /// True when at least one topic seat is active in this Part (`active_count > 0`).
    pub seated: bool,
    /// Number of concurrent topic seats currently occupied in this Part.
    pub active_count: usize,
    /// Session keys currently active in this Part.
    pub active_session_keys: Vec<String>,
    /// Concrete per-topic seated worker entries rendered inside this Part zone.
    pub seats: Vec<TopicSeatView>,
    /// True when at least one topic in this Part awaits owner attention or `AskQuestion`.
    pub needs_attention: bool,
    /// Session keys requiring owner attention (`[!]`).
    pub attention_keys: Vec<String>,
    /// Latest live activity snippet across seats.
    pub latest_preview: Option<String>,
}

fn clamp_preview(raw: &str) -> String {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let chars: Vec<char> = line.chars().collect();
    if chars.len() > 54 {
        format!("{}...", chars[..51].iter().collect::<String>())
    } else {
        line.to_string()
    }
}

/// Registers a parallel wave of `targets` in `sk` and marks their Part seats + comm links active.
pub async fn register_wave_start(
    ctx: &Arc<WebAppCtx>,
    sk: &str,
    topic_name: Option<String>,
    caller: &str,
    targets: &[String],
    preview_src: &str,
) {
    let reg = registry_for(ctx);
    let now_ms = Utc::now().timestamp_millis();
    let preview = clamp_preview(preview_src);
    {
        let mut live = reg.live.lock().await;
        live.links.retain(|l| l.in_flight || now_ms - l.updated_at_ms < RECENT_LINK_TTL_MS);
        {
            let wave = live.waves.entry(sk.to_string()).or_default();
            wave.handing_off = false;
            for tgt in targets {
                wave.in_flight.insert(tgt.clone());
            }
        }
        for tgt in targets {
            live.desk_runs.entry(tgt.clone()).or_default().insert(sk.to_string(), preview.clone());
            live.links.retain(|l| !(l.session_key == sk && l.to_bot == *tgt));
            live.links.push(ActiveCommLink {
                session_key: sk.to_string(),
                topic_name: topic_name.clone(),
                from_actor: caller.to_string(),
                to_bot: tgt.clone(),
                preview: preview.clone(),
                in_flight: true,
                updated_at_ms: now_ms,
            });
        }
    }
    emit_office_updated(ctx).await;
}

/// Updates the live preview snippet on `bot_id`'s topic seat during streaming.
pub async fn update_desk_preview(ctx: &Arc<WebAppCtx>, sk: &str, bot_id: &str, delta: &str) {
    let snippet = clamp_preview(delta);
    if snippet.is_empty() {
        return;
    }
    let reg = registry_for(ctx);
    let mut live = reg.live.lock().await;
    if let Some(runs) = live.desk_runs.get_mut(bot_id)
        && runs.contains_key(sk)
    {
        runs.insert(sk.to_string(), snippet);
    }
}

/// Finishes `bot_id`'s turn in `sk`, queuing `followup_mentions` until all wave siblings finish.
pub async fn complete_wave_member(
    ctx: &Arc<WebAppCtx>,
    sk: &str,
    bot_id: &str,
    followup_mentions: &[String],
    reply_preview: &str,
) -> Option<Vec<(String, String)>> {
    let reg = registry_for(ctx);
    let now_ms = Utc::now().timestamp_millis();
    let snippet = clamp_preview(reply_preview);
    let (mut ready_next, mut settled) = (None, false);
    {
        let mut live = reg.live.lock().await;
        if let Some(runs) = live.desk_runs.get_mut(bot_id) {
            runs.remove(sk);
            if runs.is_empty() {
                live.desk_runs.remove(bot_id);
            }
        }
        for link in &mut live.links {
            if link.session_key == sk && link.to_bot == bot_id {
                link.in_flight = false;
                link.updated_at_ms = now_ms;
                if !snippet.is_empty() {
                    link.preview = snippet.clone();
                }
            }
        }
        if let Some(wave) = live.waves.get_mut(sk) {
            wave.in_flight.remove(bot_id);
            for tgt in followup_mentions {
                if tgt != bot_id && !wave.deferred_next.iter().any(|(_, t)| t == tgt) {
                    wave.deferred_next.push((bot_id.to_string(), tgt.clone()));
                }
            }
            if wave.in_flight.is_empty() {
                let drained = std::mem::take(&mut wave.deferred_next);
                if drained.is_empty() {
                    live.waves.remove(sk);
                    settled = true;
                } else {
                    wave.handing_off = true;
                    ready_next = Some(drained);
                }
            }
        } else {
            settled = true;
        }
    }
    if settled {
        reg.settle_notify.notify_waiters();
    }
    emit_office_updated(ctx).await;
    ready_next
}

/// Returns `true` when `sk` has zero in-flight, deferred, handing-off, or async-seated turns.
pub async fn is_room_settled(ctx: &WebAppCtx, sk: &str) -> bool {
    let reg = registry_for(ctx);
    let live = reg.live.lock().await;
    let wave_idle = live
        .waves
        .get(sk)
        .is_none_or(|w| w.in_flight.is_empty() && w.deferred_next.is_empty() && !w.handing_off);
    wave_idle && !live.desk_runs.values().any(|r| r.contains_key(sk))
}

/// Broadcasts `WebEvent::OfficeUpdated` to connected dashboard clients.
pub async fn emit_office_updated(ctx: &Arc<WebAppCtx>) {
    ctx.events.publish(WebEvent::OfficeUpdated).await;
}

struct SessionLookupEntry {
    title: String,
    transport: String,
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
        let title = s.topic_name.clone().unwrap_or_else(|| sk.clone());
        map.insert(
            sk,
            SessionLookupEntry {
                title,
                transport: s.transport.clone(),
                def_busy: busy,
                def_asking: asking,
            },
        );
    }
    map
}

fn build_seats_for_part(
    active_keys: &[String],
    active_map: &HashMap<String, String>,
    sess_map: &HashMap<String, SessionLookupEntry>,
    attn_keys: &[String],
) -> Vec<TopicSeatView> {
    active_keys
        .iter()
        .map(|sk| {
            let info = sess_map.get(sk);
            TopicSeatView {
                session_key: sk.clone(),
                title: info.map(|i| i.title.clone()).unwrap_or_else(|| sk.clone()),
                transport: info.map(|i| i.transport.clone()).unwrap_or_else(|| "web".to_string()),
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
    let seats = build_seats_for_part(&active_keys, &active_map, sess_map, &attn_keys);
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

/// Computes the full live Virtual Office state snapshot (`desks`, `links`, `rooms`).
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
