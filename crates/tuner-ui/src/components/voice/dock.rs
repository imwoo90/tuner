//! # Voice Thumb-Zone Control Dock & Quick Text Drawer (`components/voice/dock.rs`)
//!
//! ## Overview
//! Renders `.voice-dock-shell` containing `#voice-text-drawer` (`#voice-quick-input`,
//! `#btn-voice-send-text`) and `.voice-dock` (`#btn-voice-mute` with walkie-talkie PTT hold/latch
//! + normal mute toggle, `#btn-voice-kbd`, and `#btn-voice-hangup`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-dock, #voice-quick-input, #ptt-button, #voice-hangup

use crate::components::voice::bridge::{
    bridge_flush_playback, bridge_is_playing, bridge_set_capture_state,
};
use crate::components::voice::ws_client::stop_voice_call;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::utils::dom::{focus_by_id, now_epoch_ms};
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

fn apply_ptt_talking(mut state: AppState, next: bool) {
    if !*state.voice_open.peek() || *state.voice.mic_mode.peek() != "ptt" {
        return;
    }
    if *state.voice.ptt_talking.peek() == next {
        return;
    }
    state.voice.ptt_talking.set(next);
    bridge_set_capture_state(*state.voice.muted.peek(), "ptt", next);
    if next && bridge_is_playing() {
        bridge_flush_playback();
        state.voice.close_open_turns();
    }
    if !bridge_is_playing() {
        let (k, m) = state.voice.idle_state_pair();
        state.voice.set_status(k, m);
    }
}

#[component]
fn VoiceQuickTextDrawer(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let mut quick_text = use_signal(String::new);
    let visible = *state.voice_open.read() && *state.voice.kbd_open.read();
    let drawer_cls = if visible { "voice-text-drawer" } else { "voice-text-drawer hidden" };

    let mut submit_quick = move || {
        let txt = quick_text.peek().clone();
        if state.voice.send_quick_text(&txt) {
            quick_text.set(String::new());
        }
    };

    rsx! {
        div { id: "voice-text-drawer", class: "{drawer_cls}",
            input {
                id: "voice-quick-input",
                class: "voice-quick-input",
                r#type: "text",
                placeholder: "{t(lang, \"voiceQuickInputPh\")}",
                value: "{quick_text}",
                oninput: move |e| quick_text.set(e.value()),
                onkeydown: move |ev| {
                    if ev.key() == Key::Enter {
                        ev.prevent_default();
                        submit_quick();
                    }
                },
            }
            button {
                id: "btn-voice-send-text",
                class: "btn btn-primary btn-sm",
                r#type: "button",
                onclick: move |_| submit_quick(),
                "{t(lang, \"voiceSendTextBtn\")}"
            }
        }
    }
}

#[component]
fn VoiceMutePttButton(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let mut ptt_down_ms = use_signal(|| 0.0_f64);
    let muted = *state.voice.muted.read();
    let ptt_talking = *state.voice.ptt_talking.read();
    let is_ptt = state.voice.mic_mode.read().as_str() == "ptt";

    let mut mute_cls = String::from("voice-dock-btn");
    if is_ptt {
        mute_cls.push_str(if ptt_talking { " ptt-talking" } else { " ptt-ready" });
    } else if muted {
        mute_cls.push_str(" muted");
    }
    let mute_title = if is_ptt {
        t(lang, "voiceModePttDesc")
    } else if muted {
        t(lang, "voiceUnmuteTitle")
    } else {
        t(lang, "voiceMuteTitle")
    };
    let (mute_icon, mute_lbl) = if is_ptt {
        if ptt_talking {
            ("🟢", t(lang, "voicePttTalkingBtn"))
        } else {
            ("🎙️", t(lang, "voicePttHoldBtn"))
        }
    } else if muted {
        ("🔇", t(lang, "voiceMicMutedBtn"))
    } else {
        ("🎤", t(lang, "voiceMicOnBtn"))
    };

    let mut release_ptt = move || {
        let down = *ptt_down_ms.peek();
        if !*state.voice_open.peek() || *state.voice.mic_mode.peek() != "ptt" || down <= 0.0 {
            return;
        }
        let held = now_epoch_ms() - down;
        ptt_down_ms.set(0.0);
        if held >= 260.0 {
            apply_ptt_talking(state, false);
        }
    };

    rsx! {
        button {
            id: "btn-voice-mute",
            class: "{mute_cls}",
            r#type: "button",
            title: "{mute_title}",
            onpointerdown: move |ev| {
                if *state.voice_open.peek() && *state.voice.mic_mode.peek() == "ptt" {
                    ev.prevent_default();
                    if *state.voice.ptt_talking.peek() {
                        ptt_down_ms.set(0.0);
                        apply_ptt_talking(state, false);
                    } else {
                        ptt_down_ms.set(now_epoch_ms());
                        apply_ptt_talking(state, true);
                    }
                }
            },
            onpointerup: move |_| release_ptt(),
            onpointercancel: move |_| release_ptt(),
            onclick: move |_| {
                if !*state.voice_open.peek() || *state.voice.mic_mode.peek() == "ptt" {
                    return;
                }
                let next_muted = !*state.voice.muted.peek();
                state.voice.muted.set(next_muted);
                let mm = state.voice.mic_mode.peek().clone();
                bridge_set_capture_state(next_muted, &mm, false);
                if !bridge_is_playing() {
                    let (k, m) = state.voice.idle_state_pair();
                    state.voice.set_status(k, m);
                }
            },
            span { id: "voice-mute-icon", class: "voice-dock-icon", "{mute_icon}" }
            span { id: "voice-mute-label", "{mute_lbl}" }
        }
    }
}

/// Renders `.voice-dock-shell` at the bottom of `#voice-bar`.
#[component]
pub fn VoiceDockControls(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let kbd_active = *state.voice_open.read() && *state.voice.kbd_open.read();
    let kbd_cls = if kbd_active { "voice-dock-btn active" } else { "voice-dock-btn" };

    rsx! {
        div { class: "voice-dock-shell",
            VoiceQuickTextDrawer { lang }
            div { class: "voice-dock",
                VoiceMutePttButton { lang }
                button {
                    id: "btn-voice-kbd",
                    class: "{kbd_cls}",
                    r#type: "button",
                    title: "{t(lang, \"voiceKbdTitle\")}",
                    onclick: move |_| {
                        if !*state.voice_open.peek() {
                            return;
                        }
                        let next = !*state.voice.kbd_open.peek();
                        state.voice.kbd_open.set(next);
                        if next {
                            state.voice.cfg_open.set(false);
                            wasm_bindgen_futures::spawn_local(async move {
                                TimeoutFuture::new(20).await;
                                focus_by_id("voice-quick-input");
                            });
                        }
                    },
                    span { class: "voice-dock-icon", "⌨️" }
                    span { "{t(lang, \"voiceKbdBtn\")}" }
                }
                button {
                    id: "btn-voice-hangup",
                    class: "voice-dock-btn voice-dock-hangup",
                    r#type: "button",
                    onclick: move |_| stop_voice_call(state),
                    span { class: "voice-dock-icon", "📞" }
                    span { "{t(lang, \"voiceHangupBtn\")}" }
                }
            }
        }
    }
}
