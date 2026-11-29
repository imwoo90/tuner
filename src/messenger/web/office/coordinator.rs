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

use super::{registry_for, WebAppCtx};
use crate::messenger::web::events::WebEvent;
use chrono::Utc;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
pub use super::state_view::{build_office_state_json, DeskStatusView, TopicSeatView};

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
