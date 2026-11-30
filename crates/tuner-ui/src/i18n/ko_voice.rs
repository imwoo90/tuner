//! # Korean Voice Desk Dictionary (`i18n/ko_voice.rs`)
//!
//! ## Overview
//! Korean translations for the full-pane `gemini-3.8-live` Voice Desk Stage and audio settings.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #i18n-ko, #voice-strings, #voice-desk

use crate::i18n::scan_table;

const VOICE_KO: &[(&str, &str)] = &[
    ("voiceBtn", "음성 비서"),
    ("voiceBtnTitle", "실시간 양방향 총괄 음성 비서 (gemini-3.8-live)"),
    ("voiceStageTitle", "우튜너 음성 데스크"),
    ("voiceConnecting", "연결 중…"),
    ("voiceReconnecting", "재연결 중…"),
    ("voiceConnectingHint", "총괄 음성 비서(gemini-3.8-live) 연결 중…"),
    ("voiceListening", "듣는 중"),
    ("voiceSpeaking", "응답 중"),
    ("voiceThinking", "처리 중"),
    ("voiceMuted", "음소거"),
    ("voiceReadyHint", "편하게 말씀하세요 — 여러 토픽 현황 브리핑과 작업 지시를 총괄합니다."),
    ("voiceQuickInputPh", "조용히 텍스트로 지시 전달..."),
    ("voiceSendTextBtn", "전달"),
    ("voiceMicOnBtn", "마이크"),
    ("voiceMicMutedBtn", "음소거됨"),
    ("voiceKbdBtn", "텍스트"),
    ("voiceKbdTitle", "텍스트로 조용히 전달하기"),
    ("voiceMuteTitle", "마이크 음소거"),
    ("voiceUnmuteTitle", "마이크 켜기"),
    ("voiceHangupBtn", "종료"),
    ("voiceYouLabel", "나"),
    ("voiceBotLabel", "우튜너"),
    ("voiceDeckHeader", "실시간 하위 토픽 현황"),
    ("voicePeekBtn", "보기"),
    ("voiceStopBtn", "중지"),
    ("voiceDoneBadge", "완료"),
    ("voiceRunningBadge", "실행 중"),
    ("voiceAskingBadge", "질문 대기"),
    ("voicePeekJumpBtn", "대시보드에서 열기"),
    ("voicePeekEmpty", "아직 표시할 메시지가 없습니다."),
    ("voiceMicDeniedWarn", "마이크 권한이 차단되었거나 사용할 수 없습니다. 브라우저 주소창 자물쇠 아이콘에서 마이크를 허용해 주세요."),
    ("voiceInsecureOriginWarn", "브라우저 보안 정책상 마이크는 HTTPS(Tunnel 버튼 링크) 또는 localhost 접속에서만 활성화됩니다. 현재 주소에서는 하단 [텍스트] 버튼으로 지시할 수 있습니다."),
    ("voiceCfgBtnTitle", "음량 및 주변 소음 차단 설정"),
    ("voiceVolSectionLabel", "출력 음량 (원탭 선택)"),
    ("voiceVolLow", "🔈 작게"),
    ("voiceVolMid", "🔉 기본"),
    ("voiceVolHigh", "🔊 크게"),
    ("voiceVolMax", "📢 최대"),
    ("voiceLangSectionLabel", "대화 언어"),
    ("voiceLangKo", "🇰🇷 한국어"),
    ("voiceLangEn", "🇺🇸 English"),
    ("voiceLangAuto", "🌐 자동(다국어)"),
    ("voiceNoiseSectionLabel", "주변 말소리 차단 모드"),
    ("voiceModeNear", "🎯 근거리 집중"),
    ("voiceModeStrict", "🛡️ 강력 차폐"),
    ("voiceModePtt", "🎙️ 무전기(PTT)"),
    ("voiceModeShortNear", "근거리"),
    ("voiceModeShortStrict", "강력차폐"),
    ("voiceModeShortPtt", "무전기"),
    ("voiceModeNearDesc", "멀리서 들리는 TV·주변 대화 증폭을 끄고 가까운 목소리만 자동 인식합니다."),
    ("voiceModeStrictDesc", "카페·사무실 등 시끄러운 곳에서 휴대폰 가까이 또렷하게 말할 때만 인식합니다."),
    ("voiceModePttDesc", "주변 말소리를 100% 차단합니다. 하단 [말하기] 버튼을 누르고 있거나 탭할 때만 마이크가 켜집니다."),
    ("voicePttHoldBtn", "말하기"),
    ("voicePttTalkingBtn", "말하는 중"),
    ("voicePttReadyBadge", "대기 (PTT)"),
    ("voicePttReadyHint", "하단 [🎙️ 말하기] 버튼을 누르고 말씀하세요 — 주변 소음이 100% 차단됩니다."),
];

/// Looks up a Voice Desk Korean string by `key`.
pub fn lookup(key: &str) -> Option<&'static str> {
    scan_table(VOICE_KO, key)
}
