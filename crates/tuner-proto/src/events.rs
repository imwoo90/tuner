//! # Real-Time Dashboard WebSocket Events (`tuner-proto/events.rs`)
//!
//! ## Overview
//! Defines the tagged `WebEvent` wire enum serialized over `/dashboard/api/ws` between
//! the `tuner` daemon and connected Web Dashboard clients, supporting both `Serialize`
//! and `Deserialize` with deterministic `snake_case` `type` discriminants.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #web-event, #ws-protocol, #streaming-delta, #office-events

use crate::dto::AskQuestionData;
use serde::{Deserialize, Serialize};

/// Real-time event variants pushed over `/dashboard/api/ws`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::WebEvent;
    use crate::dto::AskQuestionData;

    #[test]
    fn web_event_json_roundtrip_preserves_wire_format() {
        let samples = vec![
            WebEvent::SessionUpdated {
                session_key: "web:0:1".into(),
                provider: "antigravity".into(),
                model: "gemini-4-hydrogen".into(),
                effort: Some("high".into()),
                topic_name: Some("Alpha".into()),
                pinned: true,
                archived: false,
                busy: true,
                asking: false,
            },
            WebEvent::AskQuestion {
                session_key: "web:0:2".into(),
                session_id: "sid-2".into(),
                provider: "claude".into(),
                questions: vec![AskQuestionData {
                    question: "Target?".into(),
                    options: vec!["Dev".into(), "Prod".into()],
                    is_multi_select: false,
                }],
                current_index: 0,
                answers: vec![],
            },
            WebEvent::TurnResult {
                session_key: "tg:123:4".into(),
                session_id: Some("sid-4".into()),
                text: "Done".into(),
                is_error: false,
                files: vec!["out.md".into()],
                timestamp: "2026-11-30T00:00:00Z".into(),
            },
            WebEvent::OfficeUpdated,
        ];
        for ev in samples {
            let json = serde_json::to_string(&ev).unwrap();
            let decoded: WebEvent = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, ev);
        }
        let unit_json = serde_json::to_value(WebEvent::OfficeUpdated).unwrap();
        assert_eq!(unit_json["type"], "office_updated");
    }
}
