//! # Cloudflare Quick Tunnel Health Prober & Self-Healing Manager (`review_tunnel.rs`)
//!
//! ## Overview
//! Orchestrates `cloudflared` Quick Tunnel spawning, waits for edge connection registration,
//! verifies real end-to-end `/health` (`200 OK`, body `OK`) reachability before publishing or
//! reusing URLs, automatically terminates and rotates ghost (`NXDOMAIN`/`530`) tunnel processes,
//! and provides Tailscale / LAN IPv4 fallback URLs when Cloudflare Quick Tunnels are degraded.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #review-tunnel, #cloudflare-health, #tunnel-self-heal, #tailscale-fallback

use crate::messenger::telegram::commands_remote_hub::{check_tailscale_status, ServiceStatus};
use crate::messenger::web::cli_dash::publish_global_tunnel_url;
use std::collections::HashMap;
use std::net::{IpAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::sync::{oneshot, Mutex};

type TunnelSlot = Arc<Mutex<Option<String>>>;

const TUNNEL_VERIFY_TTL: Duration = Duration::from_secs(20);
const OUTAGE_COOLDOWN: Duration = Duration::from_secs(60);
const MAX_TUNNEL_SPAWN_ATTEMPTS: usize = 2;

struct TunnelMeta {
    kill_tx: Option<oneshot::Sender<()>>,
    last_verified: Instant,
}

static ACTIVE_TUNNELS: OnceLock<Mutex<HashMap<String, TunnelMeta>>> = OnceLock::new();
static LAST_OUTAGE_AT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn active_tunnels() -> &'static Mutex<HashMap<String, TunnelMeta>> {
    ACTIVE_TUNNELS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_outage_slot() -> &'static Mutex<Option<Instant>> {
    LAST_OUTAGE_AT.get_or_init(|| Mutex::new(None))
}

fn find_cloudflared_bin() -> Option<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    crate::setup::doctor::find_cloudflared_bin(&home)
}

/// Parses a public `https://<subdomain>.trycloudflare.com` URL from a `cloudflared` log line.
pub(crate) fn parse_tunnel_url(line: &str) -> Option<String> {
    if line.contains("api.trycloudflare.com") {
        return None;
    }
    let pos = line.find("https://")?;
    let sub = &line[pos..];
    let end = sub.find(".trycloudflare.com")?;
    let url = &sub[..end + ".trycloudflare.com".len()];
    let trimmed = url.trim().to_string();
    if trimmed.contains("api.trycloudflare.com") || trimmed == "https://trycloudflare.com" {
        None
    } else {
        Some(trimmed)
    }
}

/// Returns `true` when `url` resolves to a loopback host (`127.0.0.1`, `localhost`, `::1`).
pub(crate) fn is_loopback_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    match parsed.host_str() {
        Some("localhost") | Some("127.0.0.1") | Some("::1") | Some("[::1]") => true,
        Some(host) => host
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false),
        None => false,
    }
}

/// Probes `GET <base_url>/health` and returns `true` only on HTTP `200 OK` with `"OK"` body.
pub(crate) async fn probe_tunnel_health(base_url: &str, timeout: Duration) -> bool {
    let health_url = format!("{}/health", base_url.trim_end_matches('/'));
    let Ok(client) = reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return false;
    };
    match client.get(&health_url).send().await {
        Ok(resp) if resp.status() == reqwest::StatusCode::OK => resp
            .text()
            .await
            .map(|body| body.trim() == "OK")
            .unwrap_or(false),
        _ => false,
    }
}

/// Waits briefly for Cloudflare Quick Tunnel DNS propagation, then verifies `/health` (`200 OK`).
pub(crate) async fn wait_for_tunnel_ready(base_url: &str) -> bool {
    tokio::time::sleep(Duration::from_millis(1200)).await;
    for attempt in 0..2 {
        if probe_tunnel_health(base_url, Duration::from_millis(2500)).await {
            return true;
        }
        if attempt == 0 {
            tokio::time::sleep(Duration::from_millis(1200)).await;
        }
    }
    false
}

/// Returns a validated explicit `TUNER_PUBLIC_URL` override if configured in environment.
pub(crate) fn configured_public_url() -> Option<String> {
    let raw = std::env::var("TUNER_PUBLIC_URL").ok()?;
    let trimmed = raw.trim().trim_end_matches('/');
    if (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        && url::Url::parse(trimmed).is_ok()
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn detect_lan_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip.to_string()),
        _ => None,
    }
}

/// Pure priority selector for fallback base URLs when Cloudflare Quick Tunnel is unavailable.
pub(crate) fn select_fallback_base(
    public_url: Option<&str>,
    tailscale_ip: Option<&str>,
    lan_ip: Option<&str>,
    port: u16,
) -> String {
    if let Some(pub_u) = public_url.map(str::trim).filter(|s| !s.is_empty()) {
        return pub_u.trim_end_matches('/').to_string();
    }
    if let Some(ts) = tailscale_ip.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("http://{}:{}", ts, port);
    }
    if let Some(lan) = lan_ip.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("http://{}:{}", lan, port);
    }
    format!("http://127.0.0.1:{}", port)
}

/// Resolves the best reachable fallback base URL (`TUNER_PUBLIC_URL` -> Tailscale -> LAN -> loopback).
pub(crate) fn resolve_fallback_base_url(port: u16) -> String {
    let pub_u = configured_public_url();
    if cfg!(test) {
        return select_fallback_base(pub_u.as_deref(), None, None, port);
    }
    let ts_ip = match check_tailscale_status() {
        (ServiceStatus::Active, Some(ip)) => Some(ip),
        _ => None,
    };
    let lan_ip = detect_lan_ipv4();
    select_fallback_base(pub_u.as_deref(), ts_ip.as_deref(), lan_ip.as_deref(), port)
}

async fn kill_tracked_tunnel(url: &str) {
    let meta = active_tunnels().lock().await.remove(url);
    if let Some(mut m) = meta
        && let Some(tx) = m.kill_tx.take()
    {
        let _ = tx.send(());
    }
}

async fn spawn_tunnel_monitor(mut child: Child, mut reader: BufReader<ChildStderr>, url: String, slot: Option<TunnelSlot>) {
    let (kill_tx, mut kill_rx) = oneshot::channel::<()>();
    active_tunnels().lock().await.insert(url.clone(), TunnelMeta { kill_tx: Some(kill_tx), last_verified: Instant::now() });
    publish_global_tunnel_url(Some(&url));
    tokio::spawn(async move {
        let mut discard = String::new();
        loop {
            tokio::select! {
                _ = &mut kill_rx => { let _ = child.kill().await; break; }
                res = reader.read_line(&mut discard) => {
                    if res.unwrap_or(0) == 0 { break; }
                    discard.clear();
                }
            }
        }
        let _ = child.wait().await;
        active_tunnels().lock().await.remove(&url);
        publish_global_tunnel_url(None);
        if let Some(s) = slot {
            let mut g = s.lock().await;
            if g.as_deref() == Some(url.as_str()) { *g = None; }
        }
    });
}

async fn read_cloudflared_url_until_registered(reader: &mut BufReader<ChildStderr>) -> Option<String> {
    let (mut line, mut found_url, mut url_at, start) = (String::new(), None, None::<Instant>, Instant::now());
    while start.elapsed() < Duration::from_secs(12) {
        if url_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(5)) { break; }
        line.clear();
        let rem = Duration::from_secs(12).saturating_sub(start.elapsed());
        if tokio::time::timeout(rem, reader.read_line(&mut line)).await.ok().and_then(Result::ok).unwrap_or(0) == 0 {
            break;
        }
        if found_url.is_none() && let Some(u) = parse_tunnel_url(&line) {
            (found_url, url_at) = (Some(u), Some(Instant::now()));
        }
        if found_url.is_some() && line.contains("Registered tunnel connection") { break; }
    }
    found_url
}

async fn spawn_single_quick_tunnel(port: u16, slot: Option<TunnelSlot>) -> Option<String> {
    let mut cmd = Command::new(find_cloudflared_bin()?);
    cmd.args(["tunnel", "--url", &format!("http://127.0.0.1:{}", port)])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(target_os = "linux")]
    unsafe {
        cmd.pre_exec(|| {
            nix::libc::prctl(nix::libc::PR_SET_PDEATHSIG, nix::libc::SIGTERM);
            Ok(())
        });
    }
    let mut child = cmd.spawn().ok()?;
    let mut reader = BufReader::new(child.stderr.take()?);
    let Some(url) = read_cloudflared_url_until_registered(&mut reader).await else {
        let _ = child.kill().await;
        return None;
    };
    if !wait_for_tunnel_ready(&url).await {
        eprintln!("⚠️ [tuner] Quick Tunnel failed /health ({}); discarding ghost tunnel.", url);
        let _ = child.kill().await;
        return None;
    }
    spawn_tunnel_monitor(child, reader, url.clone(), slot).await;
    Some(url)
}

async fn spawn_verified_quick_tunnel(port: u16, slot: Option<TunnelSlot>, max_attempts: usize) -> Option<String> {
    for _ in 0..max_attempts.max(1) {
        if let Some(url) = spawn_single_quick_tunnel(port, slot.clone()).await {
            *last_outage_slot().lock().await = None;
            return Some(url);
        }
    }
    *last_outage_slot().lock().await = Some(Instant::now());
    None
}

/// Ensures a live, `/health`-verified Quick Tunnel (or `TUNER_PUBLIC_URL`) is active for `port`.
/// When `force_recheck` is `true` or the verification TTL elapsed, probes `/health` and rotates
/// unhealthy ghost `cloudflared` processes automatically.
pub(crate) async fn ensure_healthy_tunnel(slot: &TunnelSlot, port: u16, force_recheck: bool) -> Option<String> {
    if let Some(pub_u) = configured_public_url() { return Some(pub_u); }
    let mut guard = slot.lock().await;
    if let Some(existing) = guard.clone() {
        let recent = !force_recheck && active_tunnels().lock().await.get(&existing).is_some_and(|m| m.last_verified.elapsed() < TUNNEL_VERIFY_TTL);
        if recent { return Some(existing); }
        if probe_tunnel_health(&existing, Duration::from_secs(3)).await {
            if let Some(m) = active_tunnels().lock().await.get_mut(&existing) { m.last_verified = Instant::now(); }
            return Some(existing);
        }
        eprintln!("⚠️ [tuner] Cached Quick Tunnel unhealthy ({}); rotating...", existing);
        kill_tracked_tunnel(&existing).await;
        *guard = None;
        publish_global_tunnel_url(None);
    }
    let in_cooldown = last_outage_slot().lock().await.is_some_and(|t| t.elapsed() < OUTAGE_COOLDOWN);
    if in_cooldown && !force_recheck { return None; }
    let attempts = if in_cooldown { 1 } else { MAX_TUNNEL_SPAWN_ATTEMPTS };
    let fresh = spawn_verified_quick_tunnel(port, Some(slot.clone()), attempts).await?;
    *guard = Some(fresh.clone());
    Some(fresh)
}
