//! # WebAudio & AudioWorklet JS Bridge Wrappers (`components/voice/bridge.rs`)
//!
//! ## Overview
//! Thin Rust `wasm_bindgen` / `js_sys::Reflect` wrappers invoking `window.__tunerAudioBridge`
//! defined in `public/assets/voice_audio_bridge.js` for 48 kHz AudioWorklet capture, 24 kHz PCM
//! gapless playback, loudness leveling, and acoustic echo barge-in gating.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #voice-audio-bridge, #webaudio-ffi, #pcm-playback, #audioworklet

use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

fn bridge_obj() -> Option<JsValue> {
    let win = web_sys::window()?;
    let val = js_sys::Reflect::get(&win, &JsValue::from_str("__tunerAudioBridge")).ok()?;
    (!val.is_undefined() && !val.is_null()).then_some(val)
}

fn bridge_fn(obj: &JsValue, method: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(obj, &JsValue::from_str(method))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()
}

/// Synchronously unlocks `AudioContext` and initiates `getUserMedia` inside a user gesture.
pub fn bridge_unlock_and_request_mic(gain: f64) {
    let Some(obj) = bridge_obj() else { return };
    if let Some(f) = bridge_fn(&obj, "unlockGestureAndRequestMic") {
        let _ = f.call1(&obj, &JsValue::from_f64(gain));
    }
}

/// Synchronously updates mute, ambient shield mode, and PTT state in the AudioWorklet bridge.
pub fn bridge_set_capture_state(muted: bool, mic_mode: &str, ptt_talking: bool) {
    let Some(obj) = bridge_obj() else { return };
    if let Some(f) = bridge_fn(&obj, "setCaptureState") {
        let _ = f.call3(
            &obj,
            &JsValue::from_bool(muted),
            &JsValue::from_str(mic_mode),
            &JsValue::from_bool(ptt_talking),
        );
    }
}

/// Updates speaker playback `GainNode` multiplier (`0.60..=1.70`).
pub fn bridge_set_gain(gain: f64) {
    let Some(obj) = bridge_obj() else { return };
    if let Some(f) = bridge_fn(&obj, "setGain") {
        let _ = f.call1(&obj, &JsValue::from_f64(gain));
    }
}

/// Flushes any queued or playing assistant speech immediately (0ms barge-in).
pub fn bridge_flush_playback() {
    let Some(obj) = bridge_obj() else { return };
    if let Some(f) = bridge_fn(&obj, "flushPlayback") {
        let _ = f.call0(&obj);
    }
}

/// Returns `true` when at least one `AudioBufferSourceNode` is currently playing.
pub fn bridge_is_playing() -> bool {
    let Some(obj) = bridge_obj() else {
        return false;
    };
    let Some(f) = bridge_fn(&obj, "isPlaying") else {
        return false;
    };
    f.call0(&obj).ok().and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Stops all WebAudio nodes, microphone tracks, and Screen WakeLock.
pub fn bridge_stop_hardware() {
    let Some(obj) = bridge_obj() else { return };
    if let Some(f) = bridge_fn(&obj, "stopHardware") {
        let _ = f.call0(&obj);
    }
}

/// Starts 16 kHz PCM16 AudioWorklet capture, forwarding base64 frames to `on_frame`.
pub fn bridge_start_capture(
    on_frame: impl FnMut(String) + 'static,
    on_warn_key: impl FnMut(String) + 'static,
) {
    let Some(obj) = bridge_obj() else { return };
    let Some(f) = bridge_fn(&obj, "startCapture") else { return };
    let cb_frame = Closure::<dyn FnMut(String)>::new(on_frame);
    let cb_warn = Closure::<dyn FnMut(String)>::new(on_warn_key);
    let _ = f.call2(&obj, cb_frame.as_ref(), cb_warn.as_ref());
    cb_frame.forget();
    cb_warn.forget();
}

/// Enqueues a base64-encoded 24 kHz Int16 PCM chunk for gapless loudness-leveled playback.
pub fn bridge_enqueue_pcm24(
    b64_data: &str,
    on_start: impl FnMut() + 'static,
    on_drain: impl FnMut() + 'static,
) {
    let Some(obj) = bridge_obj() else { return };
    let Some(f) = bridge_fn(&obj, "enqueuePcm24") else { return };
    let cb_start = Closure::<dyn FnMut()>::new(on_start);
    let cb_drain = Closure::<dyn FnMut()>::new(on_drain);
    let _ = f.call3(
        &obj,
        &JsValue::from_str(b64_data),
        cb_start.as_ref(),
        cb_drain.as_ref(),
    );
    cb_start.forget();
    cb_drain.forget();
}
