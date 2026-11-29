//! # Web Dashboard Real-Time Event Broadcast Hub (`events.rs`)
//!
//! ## Overview
//! Distributes live agent streaming deltas, user prompts, interactive question state,
//! turn completions, and cron status updates over a shared broadcast channel.
//!
//! ## Search Tags
//! #web-events, #websocket-broadcast, #live-stream-buffer
//!
//! ## Submodules
//! None (leaf module).

use crate::cli::AskQuestionData;
use crate::session::{data::SessionData, key::SessionKey};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, Mutex};

/// Real-time event variants pushed over `/dashboard/api/ws`.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebEvent {
    /// Topic metadata, provider/model/effort, or busy/asking state changed.
    SessionUpdated {
        /// Storage key.
        session_key: String,
        /// Active provider.
        provider: String,
        /// Active model.
        model: String,
        /// Active effort.
        effort: Option<String>,
        /// Topic title.
        topic_name: Option<String>,
        /// Pinned flag.
        pinned: bool,
        /// Archived flag.
        archived: bool,
        /// Busy flag.
        busy: bool,
        /// Asking flag.
        asking: bool,
    },
    /// User prompt accepted from Telegram or Web UI.
    UserMessage {
        /// Session key.
        session_key: String,
        /// Transport (`tg` or `web`).
        source: String,
        /// Message text.
        text: String,
        /// Timestamp.
        timestamp: String,
    },
    /// Incremental streaming delta.
    StreamDelta {
        /// Session key.
        session_key: String,
        /// Preview markdown.
        text: String,
        /// Session ID.
        session_id: Option<String>,
    },
    /// Interactive `AskQuestion` prompt awaiting answer.
    AskQuestion {
        /// Session key.
        session_key: String,
        /// Session ID.
        session_id: String,
        /// Provider name.
        provider: String,
        /// Questions list.
        questions: Vec<AskQuestionData>,
        /// Active question index.
        current_index: usize,
        /// Collected answers.
        answers: Vec<String>,
    },
    /// Interactive `AskQuestion` resolved.
    AskResolved {
        /// Session key.
        session_key: String,
        /// Session ID.
        session_id: String,
        /// Resolution summary.
        summary: String,
    },
    /// Final turn output persisted in chat history.
    TurnResult {
        /// Session key.
        session_key: String,
        /// Session ID.
        session_id: Option<String>,
        /// Final text.
        text: String,
        /// Error flag.
        is_error: bool,
        /// Preview file paths.
        files: Vec<String>,
        /// Timestamp.
        timestamp: String,
    },
    /// Cron job status changed.
    CronUpdated {
        /// Job ID.
        job_id: String,
        /// Enabled flag.
        enabled: bool,
        /// Latest status.
        last_run_status: Option<String>,
    },
    /// Active HITL browser auth state changed.
    HitlUpdated {
        /// Active flag.
        active: bool,
    },
    /// CLI provider readiness changed.
    ProviderSetupUpdated {
        /// Provider ID.
        provider: String,
    },
    /// Telegram connection state changed.
    TelegramStatusUpdated {
        /// Connected flag.
        connected: bool,
        /// Bot username.
        bot_username: Option<String>,
    },
    /// Multi-bot Virtual Office streaming delta.
    OfficeBotDelta {
        /// Room key.
        session_key: String,
        /// Bot ID.
        bot_id: String,
        /// Bot name.
        bot_name: String,
        /// Bot avatar.
        bot_avatar: String,
        /// Preview text.
        text: String,
    },
    /// Multi-bot Virtual Office turn result.
    OfficeBotResult {
        /// Room key.
        session_key: String,
        /// Bot ID.
        bot_id: String,
        /// Bot name.
        bot_name: String,
        /// Bot avatar.
        bot_avatar: String,
        /// Final text.
        text: String,
        /// Error flag.
        is_error: bool,
        /// Preview files.
        files: Vec<String>,
        /// RFC3339 time.
        timestamp: String,
    },
    /// Virtual Office live state changed.
    OfficeUpdated,
}

struct LiveBuffer {
    text: String,
    last_emit: Instant,
}

/// Broadcast hub and in-flight streaming buffer registry for the Web Dashboard.
pub struct WebEventHub {
    tx: broadcast::Sender<WebEvent>,
    live_buffers: Mutex<HashMap<String, LiveBuffer>>,
    delta_throttle: Mutex<HashMap<String, Instant>>,
}

impl Default for WebEventHub {
    fn default() -> Self {
        Self::new()
    }
}

impl WebEventHub {
    /// Creates a new `WebEventHub` with a 512-message broadcast ring buffer.
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(512);
        Self {
            tx,
            live_buffers: Mutex::new(HashMap::new()),
            delta_throttle: Mutex::new(HashMap::new()),
        }
    }

    /// Subscribes a WebSocket client to live [`WebEvent`] notifications.
    pub fn subscribe(&self) -> broadcast::Receiver<WebEvent> {
        self.tx.subscribe()
    }

    /// Publishes an event, updating live stream buffers before broadcasting.
    pub async fn publish(&self, ev: WebEvent) {
        match &ev {
            WebEvent::StreamDelta { session_key, text, .. } => {
                let mut bufs = self.live_buffers.lock().await;
                bufs.insert(session_key.clone(), LiveBuffer { text: text.clone(), last_emit: Instant::now() });
            }
            WebEvent::TurnResult { session_key, .. }
            | WebEvent::SessionUpdated { session_key, busy: false, .. } => {
                self.live_buffers.lock().await.remove(session_key);
                self.delta_throttle.lock().await.remove(session_key);
            }
            _ => {}
        }
        let _ = self.tx.send(ev);
    }

    /// Publishes `StreamDelta` throttled to at most once per `min_interval_ms` per session.
    pub async fn publish_throttled_delta(
        &self,
        session_key: &str,
        text: &str,
        session_id: Option<String>,
        min_interval_ms: u64,
    ) {
        let now = Instant::now();
        {
            let mut bufs = self.live_buffers.lock().await;
            bufs.insert(session_key.to_string(), LiveBuffer { text: text.to_string(), last_emit: now });
        }
        let should_send = {
            let mut thr = self.delta_throttle.lock().await;
            let ready = thr.get(session_key).is_none_or(|t| t.elapsed() >= Duration::from_millis(min_interval_ms));
            if ready {
                thr.insert(session_key.to_string(), now);
            }
            ready
        };
        if should_send {
            let _ = self.tx.send(WebEvent::StreamDelta {
                session_key: session_key.to_string(),
                text: text.to_string(),
                session_id,
            });
        }
    }

    /// Returns any currently active streaming text buffer for `session_key`.
    pub async fn get_live_stream(&self, session_key: &str) -> Option<String> {
        let mut bufs = self.live_buffers.lock().await;
        bufs.retain(|_, b| b.last_emit.elapsed() < Duration::from_secs(600));
        bufs.get(session_key).map(|b| b.text.clone())
    }
}

/// Emits an event to the global [`super::WebAppCtx`] event hub when initialized.
pub async fn publish_global(ev: WebEvent) {
    if let Some(ctx) = super::global_web_ctx() {
        ctx.events.publish(ev).await;
    }
}

/// Emits a throttled streaming delta to the global event hub when initialized.
pub async fn publish_global_delta(session_key: &str, text: &str, session_id: Option<String>) {
    if let Some(ctx) = super::global_web_ctx() {
        ctx.events.publish_throttled_delta(session_key, text, session_id, 100).await;
    }
}

/// Helper to emit a [`WebEvent::SessionUpdated`] snapshot from a [`SessionData`].
pub async fn emit_session_updated(ctx: &Arc<super::WebAppCtx>, sess: &SessionData, busy: bool, asking: bool) {
    let (prov, model, effort) = SessionData::resolve_effective_target(Some(sess), &ctx.config);
    let sk = sess.session_key().storage_key();
    let archived = super::office::rooms::load_room_meta(&ctx.tuner_home, &sk).is_some_and(|m| m.archived);
    ctx.events
        .publish(WebEvent::SessionUpdated {
            session_key: sk,
            provider: prov,
            model,
            effort,
            topic_name: sess.topic_name.clone(),
            pinned: sess.pinned,
            archived,
            busy,
            asking,
        })
        .await;
    ctx.events.publish(WebEvent::OfficeUpdated).await;
}

/// Helper to emit [`WebEvent::SessionUpdated`] via global context when available.
pub async fn publish_session_snapshot(sess: &SessionData, busy: bool, asking: bool) {
    if let Some(ctx) = super::global_web_ctx() {
        emit_session_updated(&ctx, sess, busy, asking).await;
    }
}

/// Emits a mirrored Telegram user prompt + `busy=true` snapshot to connected Web clients.
pub async fn emit_tg_user_message(sess: &SessionData, text: &str) {
    if let Some(ctx) = super::global_web_ctx() {
        ctx.events
            .publish(WebEvent::UserMessage {
                session_key: sess.session_key().storage_key(),
                source: "tg".to_string(),
                text: text.to_string(),
                timestamp: chrono::Utc::now().to_rfc3339(),
            })
            .await;
        emit_session_updated(&ctx, sess, true, false).await;
    }
}

/// Emits a mirrored Telegram turn completion + safe preview file paths to Web clients.
pub async fn emit_tg_turn_result(
    cid: i64,
    tid: Option<i64>,
    sid: Option<String>,
    text: String,
    is_error: bool,
) {
    let Some(ctx) = super::global_web_ctx() else { return };
    let sk = SessionKey::telegram(cid, tid).storage_key();
    let files = super::api_files::filter_safe_preview_paths(&ctx, &text);
    ctx.events
        .publish(WebEvent::TurnResult {
            session_key: sk,
            session_id: sid,
            text,
            is_error,
            files,
            timestamp: chrono::Utc::now().to_rfc3339(),
        })
        .await;
    if let Ok(Some(sess)) = ctx.sessions.get_active(&SessionKey::telegram(cid, tid)).await {
        let (_, asking) = super::api_sessions::check_busy_and_asking(&ctx, &sess).await;
        emit_session_updated(&ctx, &sess, asking, asking).await;
    }
}

/// Emits a mirrored Telegram `AskQuestion` card state to Web clients.
pub async fn emit_tg_ask_question(
    sess: &SessionData,
    sid: &str,
    prov: &str,
    state: &crate::cli::antigravity::session::AskState,
) {
    publish_global(WebEvent::AskQuestion {
        session_key: sess.session_key().storage_key(),
        session_id: sid.to_string(),
        provider: prov.to_string(),
        questions: state.questions.clone(),
        current_index: state.current_index,
        answers: state.answers.clone(),
    })
    .await;
    publish_session_snapshot(sess, true, true).await;
}

/// Emits a mirrored Telegram `AskQuestion` resolution event to Web clients.
pub async fn emit_tg_ask_resolved(cid: i64, tid: Option<i64>, sid: &str, summary: &str) {
    publish_global(WebEvent::AskResolved {
        session_key: SessionKey::telegram(cid, tid).storage_key(),
        session_id: sid.to_string(),
        summary: summary.to_string(),
    })
    .await;
}

/// Spawns non-blocking `CronUpdated` event broadcast for cron state changes.
pub fn spawn_cron_updated(job_id: &str, enabled: bool, last_run_status: Option<String>) {
    let jid = job_id.to_string();
    if tokio::runtime::Handle::try_current().is_ok() {
        tokio::spawn(async move {
            publish_global(WebEvent::CronUpdated { job_id: jid, enabled, last_run_status }).await;
        });
    }
}
