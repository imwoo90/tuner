//! # Auto-Reconnecting Dashboard WebSocket Client (`api/ws.rs`)
//!
//! ## Overview
//! Connects to `/dashboard/api/ws?csrf=...`, tracks `#ws-status` (`online` / `offline`),
//! deserializes `tuner_proto::WebEvent` frames, and automatically reconnects with exponential backoff.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #websocket, #auto-reconnect, #web-event, #realtime-sync

use crate::state::AppState;
use crate::state::ws_dispatch::handle_ws_event;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::{ReadableExt, WritableExt};
use gloo_timers::future::TimeoutFuture;
use std::cell::Cell;
use std::rc::Rc;
use tuner_proto::WebEvent;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

fn build_ws_url(csrf: &str) -> Option<String> {
    let win = web_sys::window()?;
    let loc = win.location();
    let proto = loc.protocol().ok()?;
    let host = loc.host().ok()?;
    let ws_proto = if proto == "https:" { "wss:" } else { "ws:" };
    Some(format!(
        "{ws_proto}//{host}/dashboard/api/ws?csrf={}",
        encode_uri_component(csrf)
    ))
}

async fn run_single_ws_session(mut state: AppState, ws_url: &str) -> bool {
    let Ok(ws) = web_sys::WebSocket::new(ws_url) else {
        return false;
    };
    let closed_flag = Rc::new(Cell::new(false));
    let opened_once = Rc::new(Cell::new(false));

    let mut st_open = state;
    let opened_c = Rc::clone(&opened_once);
    let on_open = Closure::<dyn FnMut()>::new(move || {
        opened_c.set(true);
        st_open.ws_online.set(true);
    });
    ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));

    let st_msg = state;
    let on_msg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |ev: web_sys::MessageEvent| {
        if let Some(raw_txt) = ev.data().as_string()
            && let Ok(parsed) = serde_json::from_str::<WebEvent>(&raw_txt)
        {
            handle_ws_event(st_msg, parsed);
        }
    });
    ws.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));

    let mut st_close = state;
    let closed_c1 = Rc::clone(&closed_flag);
    let on_close = Closure::<dyn FnMut(web_sys::CloseEvent)>::new(move |_| {
        st_close.ws_online.set(false);
        closed_c1.set(true);
    });
    ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));

    let closed_c2 = Rc::clone(&closed_flag);
    let on_err = Closure::<dyn FnMut(web_sys::ErrorEvent)>::new(move |_| {
        closed_c2.set(true);
    });
    ws.set_onerror(Some(on_err.as_ref().unchecked_ref()));

    while !closed_flag.get() {
        TimeoutFuture::new(250).await;
    }

    ws.set_onopen(None);
    ws.set_onmessage(None);
    ws.set_onclose(None);
    ws.set_onerror(None);
    let _ = ws.close();
    state.ws_online.set(false);
    opened_once.get()
}

/// Spawns a persistent background task maintaining the `/dashboard/api/ws` connection.
pub fn spawn_ws_client(state: AppState) {
    wasm_bindgen_futures::spawn_local(async move {
        let mut retry_ms: u32 = 1_000;
        loop {
            let csrf = state.csrf_token.peek().clone();
            let Some(ws_url) = build_ws_url(&csrf) else {
                return;
            };
            if run_single_ws_session(state, &ws_url).await {
                retry_ms = 1_000;
            }
            TimeoutFuture::new(retry_ms).await;
            retry_ms = (retry_ms.saturating_mul(2)).min(15_000);
        }
    });
}
