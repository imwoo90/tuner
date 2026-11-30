//! # English Voice Desk Dictionary (`i18n/en_voice.rs`)
//!
//! ## Overview
//! English translations for the full-pane `gemini-3.8-live` Voice Desk Stage and audio settings.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #i18n-en, #voice-strings, #voice-desk

use crate::i18n::scan_table;

const VOICE_EN: &[(&str, &str)] = &[
    ("voiceBtn", "Voice"),
    ("voiceBtnTitle", "Real-time Front-Desk Voice Secretary (gemini-3.8-live)"),
    ("voiceStageTitle", "Woo-Tuner Voice Desk"),
    ("voiceConnecting", "Connecting…"),
    ("voiceReconnecting", "Reconnecting…"),
    ("voiceConnectingHint", "Connecting to Voice Desk Secretary (gemini-3.8-live)…"),
    ("voiceListening", "Listening"),
    ("voiceSpeaking", "Speaking"),
    ("voiceThinking", "Working"),
    ("voiceMuted", "Muted"),
    ("voiceReadyHint", "Speak naturally — ask for multi-topic briefings or delegate tasks."),
    ("voiceQuickInputPh", "Type silently to voice desk..."),
    ("voiceSendTextBtn", "Send"),
    ("voiceMicOnBtn", "Mic"),
    ("voiceMicMutedBtn", "Muted"),
    ("voiceKbdBtn", "Type"),
    ("voiceKbdTitle", "Type silently during call"),
    ("voiceMuteTitle", "Mute microphone"),
    ("voiceUnmuteTitle", "Unmute microphone"),
    ("voiceHangupBtn", "End"),
    ("voiceYouLabel", "You"),
    ("voiceBotLabel", "Woo-Tuner"),
    ("voiceDeckHeader", "Live Sub-Topic Activity"),
    ("voicePeekBtn", "Peek"),
    ("voiceStopBtn", "Stop"),
    ("voiceDoneBadge", "Done"),
    ("voiceRunningBadge", "Running"),
    ("voiceAskingBadge", "Question"),
    ("voicePeekJumpBtn", "Open in Dashboard"),
    ("voicePeekEmpty", "No messages in this topic yet."),
    ("voiceMicDeniedWarn", "Microphone access is blocked or unavailable. Please allow microphone access in your browser."),
    ("voiceInsecureOriginWarn", "Microphone requires HTTPS (use the Tunnel link) or localhost. You can still type via [Type] below."),
    ("voiceCfgBtnTitle", "Volume & Ambient Voice Shield Settings"),
    ("voiceVolSectionLabel", "Speaker Volume (1-Tap)"),
    ("voiceVolLow", "🔈 Soft"),
    ("voiceVolMid", "🔉 Normal"),
    ("voiceVolHigh", "🔊 Loud"),
    ("voiceVolMax", "📢 Boost"),
    ("voiceLangSectionLabel", "Spoken Language"),
    ("voiceLangKo", "🇰🇷 한국어"),
    ("voiceLangEn", "🇺🇸 English"),
    ("voiceLangAuto", "🌐 Auto (Multi)"),
    ("voiceNoiseSectionLabel", "Background Voice Shield"),
    ("voiceModeNear", "🎯 Near-Field"),
    ("voiceModeStrict", "🛡️ Strict"),
    ("voiceModePtt", "🎙️ Push-to-Talk"),
    ("voiceModeShortNear", "Near"),
    ("voiceModeShortStrict", "Strict"),
    ("voiceModeShortPtt", "PTT"),
    ("voiceModeNearDesc", "Disables distant-voice AGC boost and recognizes only foreground speech near your device."),
    ("voiceModeStrictDesc", "For cafés & offices — picks up only clear close-range speech right next to the mic."),
    ("voiceModePttDesc", "Blocks 100% of background voices. Mic opens only while holding or tapping [Talk] below."),
    ("voicePttHoldBtn", "Talk"),
    ("voicePttTalkingBtn", "Talking"),
    ("voicePttReadyBadge", "Standby (PTT)"),
    ("voicePttReadyHint", "Hold or tap [🎙️ Talk] below to speak — 100% immune to background chatter."),
];

/// Looks up a Voice Desk English string by `key`.
pub fn lookup(key: &str) -> Option<&'static str> {
    scan_table(VOICE_EN, key)
}
