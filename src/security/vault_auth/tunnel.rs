//! # Warm `:8743` Proxy Registration & Standalone Quick Tunnel Fallback (`tunnel.rs`)
//!
//! ## Overview
//! Exposes the local `127.0.0.1` HITL auth server externally by either registering on the
//! running worker's warm `:8743` Cloudflare Quick Tunnel (`0ms` reuse) or spawning a standalone
//! `cloudflared` tunnel, polling edge `HTTP 200` readiness before emitting the URL.
//!
//! ## Search Tags
//! #quick-tunnel, #edge-readiness, #warm-tunnel-fallback, #cloudflared

use super::proxy::{
    load_tunnel_endpoint, RegisterAuthRouteReq, TunnelEndpointInfo, UnregisterAuthRouteReq,
    HITL_PING_MAGIC,
};
use crate::cli::common::kill_process_group;
use crate::messenger::telegram::review_tunnel::{
    is_loopback_url, read_cloudflared_url_until_registered,
};
use crate::messenger::telegram::review_tunnel_dns::{probe_url_exact_body, wait_for_url_exact_body};
use crate::security::vault::current_unix_secs;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

const IPC_HEADER: &str = "x-tuner-ipc-secret";
const WARM_REGISTER_TIMEOUT: Duration = Duration::from_secs(35);
const MAX_STANDALONE_ATTEMPTS: usize = 2;

/// Child process handles for a standalone `cloudflared` tunnel.
pub struct StandaloneTunnelHandle {
    /// `cloudflared` child handle.
    pub child: Child,
    /// `cloudflared` OS PID (process group leader).
    pub pid: Option<u32>,
    /// Parent-death reaper child.
    pub watchdog: Option<Child>,
}

/// Active external exposure handle for a running HITL auth session.
pub enum ActiveTunnel {
    /// Registered route on the running worker's `:8743` server.
    WarmProxy {
        /// Worker loopback IPC info.
        endpoint: TunnelEndpointInfo,
        /// Registered one-time token.
        token: String,
    },
    /// Dedicated standalone `cloudflared` child process.
    Standalone(Box<StandaloneTunnelHandle>),
    /// Local loopback URL only (`--no-tunnel`).
    LoopbackOnly,
}

enum WarmProxyOutcome {
    PublicHttps(String),
    HttpFallback(String),
    Unavailable,
}

pub(crate) async fn verify_auth_ping(auth_url: &str, max_wait: Duration) -> bool {
    verify_auth_ping_inner(auth_url, max_wait, true).await
}

async fn verify_auth_ping_inner(auth_url: &str, max_wait: Duration, fast_first: bool) -> bool {
    let ping_url = format!("{}/ping", auth_url.trim_end_matches('/'));
    if fast_first && probe_url_exact_body(&ping_url, HITL_PING_MAGIC, Duration::from_secs(3)).await {
        return true;
    }
    wait_for_url_exact_body(&ping_url, HITL_PING_MAGIC, max_wait).await
}

async fn kill_cf_child(child: &mut Child, pid: Option<u32>) {
    if let Some(p) = pid {
        kill_process_group(p);
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

async fn try_standalone_or_fallback(
    local_port: u16,
    token: &str,
    warm_fallback: Option<(TunnelEndpointInfo, String)>,
) -> Result<(String, ActiveTunnel), String> {
    match spawn_standalone_tunnel(local_port, token).await {
        Ok(res) => {
            if let Some((ep, _)) = warm_fallback {
                unregister_warm_proxy(&ep, token).await;
            }
            Ok(res)
        }
        Err(err) => {
            if let Some((ep, fb_url)) = warm_fallback {
                eprintln!(
                    "⚠️ [tuner] Standalone Quick Tunnel unavailable ({err}); using fallback {fb_url}"
                );
                let active = ActiveTunnel::WarmProxy { endpoint: ep, token: token.to_string() };
                return Ok((fb_url, active));
            }
            Err(err)
        }
    }
}

/// Resolves or spawns a verified public URL for `127.0.0.1:<local_port>/auth/<token>`.
pub async fn establish_auth_tunnel(
    vault_dir: &Path,
    local_port: u16,
    token: &str,
    ttl_secs: u64,
    no_tunnel: bool,
) -> Result<(String, ActiveTunnel), String> {
    let loopback_url = format!("http://127.0.0.1:{local_port}/auth/{token}");
    let mut warm_fallback: Option<(TunnelEndpointInfo, String)> = None;

    if let Some(ep) = load_tunnel_endpoint(vault_dir) {
        match try_register_warm_proxy(&ep, local_port, token, ttl_secs, no_tunnel).await {
            WarmProxyOutcome::PublicHttps(pub_url) => {
                if no_tunnel || verify_auth_ping(&pub_url, Duration::from_secs(12)).await {
                    let active = ActiveTunnel::WarmProxy { endpoint: ep, token: token.to_string() };
                    return Ok((pub_url, active));
                }
                eprintln!("⚠️ [tuner] Warm proxy auth URL failed /ping ({pub_url}); falling back...");
                unregister_warm_proxy(&ep, token).await;
            }
            WarmProxyOutcome::HttpFallback(fb_url) => {
                // Warm `:8743` already tried Quick Tunnel when `no_tunnel == false`; accept a
                // reachable non-loopback fallback (Tailscale/LAN) immediately without redundant delay.
                if no_tunnel || !is_loopback_url(&fb_url) || find_cloudflared().is_err() {
                    let active = ActiveTunnel::WarmProxy { endpoint: ep, token: token.to_string() };
                    return Ok((fb_url, active));
                }
                warm_fallback = Some((ep, fb_url));
            }
            WarmProxyOutcome::Unavailable => {}
        }
    }
    if no_tunnel {
        return Ok((loopback_url, ActiveTunnel::LoopbackOnly));
    }
    try_standalone_or_fallback(local_port, token, warm_fallback).await
}

async fn try_register_warm_proxy(
    ep: &TunnelEndpointInfo,
    local_port: u16,
    token: &str,
    ttl_secs: u64,
    skip_quick_tunnel: bool,
) -> WarmProxyOutcome {
    let Ok(client) = reqwest::Client::builder().timeout(WARM_REGISTER_TIMEOUT).build() else {
        return WarmProxyOutcome::Unavailable;
    };
    let req = RegisterAuthRouteReq {
        token: token.to_string(),
        local_port,
        expires_at_secs: current_unix_secs().saturating_add(ttl_secs),
        skip_quick_tunnel,
    };
    let url = format!("http://127.0.0.1:{}/internal/auth/register", ep.ipc_port);
    let Ok(resp) = client.post(url).header(IPC_HEADER, &ep.ipc_secret).json(&req).send().await else {
        return WarmProxyOutcome::Unavailable;
    };
    if !resp.status().is_success() {
        return WarmProxyOutcome::Unavailable;
    }
    let Ok(body) = resp.json::<Value>().await else {
        return WarmProxyOutcome::Unavailable;
    };
    let Some(pub_u) = body.get("public_url").and_then(Value::as_str).map(str::trim) else {
        return WarmProxyOutcome::Unavailable;
    };
    if pub_u.starts_with("https://") {
        WarmProxyOutcome::PublicHttps(pub_u.to_string())
    } else if pub_u.starts_with("http://") {
        WarmProxyOutcome::HttpFallback(pub_u.to_string())
    } else {
        unregister_warm_proxy(ep, token).await;
        WarmProxyOutcome::Unavailable
    }
}

async fn unregister_warm_proxy(ep: &TunnelEndpointInfo, token: &str) {
    let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(2)).build() else {
        return;
    };
    let url = format!("http://127.0.0.1:{}/internal/auth/unregister", ep.ipc_port);
    let req = UnregisterAuthRouteReq { token: token.to_string() };
    let _ = client.post(url).header(IPC_HEADER, &ep.ipc_secret).json(&req).send().await;
}

fn find_cloudflared() -> Result<PathBuf, String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    crate::setup::doctor::find_cloudflared_bin(&home).ok_or_else(|| {
        "cloudflared binary not found. Run `tuner --doctor --fix` first.".to_string()
    })
}

async fn read_cloudflared_base(stderr: tokio::process::ChildStderr) -> Option<String> {
    let mut reader = BufReader::new(stderr);
    let found_url = read_cloudflared_url_until_registered(&mut reader).await;
    if found_url.is_some() {
        tokio::spawn(async move {
            let mut discard = String::new();
            while reader.read_line(&mut discard).await.unwrap_or(0) > 0 {
                discard.clear();
            }
        });
    }
    found_url
}

async fn spawn_single_standalone_tunnel(
    bin: &Path,
    local_port: u16,
    token: &str,
) -> Result<(String, ActiveTunnel), String> {
    let mut child = Command::new(bin)
        .args([
            "tunnel",
            "--no-autoupdate",
            "--url",
            &format!("http://127.0.0.1:{local_port}"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Failed to spawn cloudflared: {e}"))?;
    let pid = child.id();
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Failed to read cloudflared stderr".to_string())?;

    let Some(base) = read_cloudflared_base(stderr).await else {
        kill_cf_child(&mut child, pid).await;
        return Err("Timed out waiting for Cloudflare Quick Tunnel URL".to_string());
    };

    let full_url = format!("{base}/auth/{token}");
    if !verify_auth_ping_inner(&full_url, Duration::from_secs(15), false).await {
        eprintln!("⚠️ [tuner] Standalone Quick Tunnel failed /ping ({base}); discarding ghost tunnel.");
        kill_cf_child(&mut child, pid).await;
        return Err(format!("Cloudflare Quick Tunnel failed /ping check ({base})"));
    }

    let watchdog = pid.and_then(spawn_cf_watchdog);
    Ok((
        full_url,
        ActiveTunnel::Standalone(Box::new(StandaloneTunnelHandle {
            child,
            pid,
            watchdog,
        })),
    ))
}

async fn spawn_standalone_tunnel(
    local_port: u16,
    token: &str,
) -> Result<(String, ActiveTunnel), String> {
    let bin = find_cloudflared()?;
    let mut last_err = "Failed to establish Cloudflare Quick Tunnel".to_string();
    for _ in 0..MAX_STANDALONE_ATTEMPTS {
        match spawn_single_standalone_tunnel(&bin, local_port, token).await {
            Ok(v) => return Ok(v),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

fn spawn_cf_watchdog(cf_pgid: u32) -> Option<Child> {
    let ppid = std::process::id();
    let script = format!(
        "while kill -0 {ppid} 2>/dev/null; do sleep 1; done; \
         kill -TERM -{cf_pgid} 2>/dev/null || true; sleep 1; \
         kill -KILL -{cf_pgid} 2>/dev/null || true"
    );
    Command::new("sh")
        .args(["-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()
}

impl ActiveTunnel {
    /// Unregisters the `:8743` route or terminates the standalone `cloudflared` tunnel.
    pub async fn teardown(&mut self) {
        match self {
            Self::WarmProxy { endpoint, token } => {
                unregister_warm_proxy(endpoint, token).await;
            }
            Self::Standalone(handle) => {
                if let Some(mut wd) = handle.watchdog.take() {
                    let _ = wd.kill().await;
                    let _ = wd.wait().await;
                }
                kill_cf_child(&mut handle.child, handle.pid).await;
            }
            Self::LoopbackOnly => {}
        }
    }
}
