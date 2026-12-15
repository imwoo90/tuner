//! # Dashboard Quick Tunnel State & Detached Launcher (`cli_dash_tunnel.rs`)
//!
//! ## Overview
//! Persists and discovers live Cloudflare Quick Tunnel endpoints (`dashboard_tunnel.json`, `0600`)
//! and spawns detached `cloudflared tunnel --url http://127.0.0.1:<port>` daemons for
//! `tuner --dashboard --tunnel`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #dashboard-tunnel, #cloudflared-cli, #quick-tunnel, #vault-tunnel-state

use crate::messenger::telegram::review_server::parse_tunnel_url;
use crate::security::vault_auth::proxy::set_mode_0600;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

const TUNNEL_STATE_FILE: &str = "dashboard_tunnel.json";

#[derive(Serialize, Deserialize)]
struct TunnelStateFile {
    pid: u32,
    url: String,
}

/// Persists or clears the active Quick Tunnel URL (`0600`) with an explicit owner `pid`.
pub fn publish_dashboard_tunnel_url_for_pid(vault_dir: &Path, pid: u32, url: Option<&str>) {
    let dst = vault_dir.join(TUNNEL_STATE_FILE);
    match url {
        Some(u) if !u.trim().is_empty() && pid > 0 => {
            let _ = std::fs::create_dir_all(vault_dir);
            let tmp = vault_dir.join(".dashboard_tunnel.json.tmp");
            let payload = TunnelStateFile {
                pid,
                url: u.trim().to_string(),
            };
            if let Ok(raw) = serde_json::to_string(&payload)
                && std::fs::write(&tmp, raw).is_ok()
            {
                set_mode_0600(&tmp);
                let _ = std::fs::rename(&tmp, &dst);
                set_mode_0600(&dst);
            }
        }
        _ => {
            let _ = std::fs::remove_file(&dst);
        }
    }
}

/// Loads an active Quick Tunnel URL from `dashboard_tunnel.json` if its owner PID is alive.
pub fn load_dashboard_tunnel_url(vault_dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(vault_dir.join(TUNNEL_STATE_FILE)).ok()?;
    let st: TunnelStateFile = serde_json::from_str(&raw).ok()?;
    if st.pid == 0 || st.url.is_empty() {
        return None;
    }
    #[cfg(target_os = "linux")]
    if !Path::new(&format!("/proc/{}", st.pid)).exists() {
        return None;
    }
    Some(st.url)
}

fn spawn_detached_cloudflared(log_path: &Path, port: u16) -> Result<std::process::Child, String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let cf_bin = crate::setup::doctor::find_cloudflared_bin(&home).ok_or_else(|| {
        "cloudflared binary not found. Run `tuner --doctor --fix` first.".to_string()
    })?;
    let log_file = std::fs::File::create(log_path)
        .map_err(|e| format!("Failed to create cloudflared log: {e}"))?;
    set_mode_0600(log_path);
    let err_file = log_file
        .try_clone()
        .map_err(|e| format!("Failed to clone log fd: {e}"))?;

    let mut cmd = std::process::Command::new(cf_bin);
    cmd.args(["tunnel", "--url", &format!("http://127.0.0.1:{port}")])
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(err_file));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                nix::libc::setsid();
                Ok(())
            });
        }
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to spawn cloudflared: {e}"))
}

async fn wait_detached_tunnel_url(
    child: &mut std::process::Child,
    log_path: &Path,
) -> Result<String, String> {
    let start = Instant::now();
    let mut found_url: Option<String> = None;
    let mut url_found_at: Option<Instant> = None;
    while start.elapsed() < Duration::from_secs(15) {
        if url_found_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(5)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Ok(raw) = std::fs::read_to_string(log_path) {
            if found_url.is_none()
                && let Some(url) = raw.lines().find_map(parse_tunnel_url)
            {
                found_url = Some(url);
                url_found_at = Some(Instant::now());
            }
            if found_url.is_some() && raw.contains("Registered tunnel connection") {
                break;
            }
        }
        if let Ok(Some(st)) = child.try_wait() {
            return Err(format!("cloudflared exited early with status {st}"));
        }
    }
    found_url.ok_or_else(|| "Timed out waiting for Cloudflare Quick Tunnel URL".to_string())
}

/// Ensures a live, `/health`-verified detached `cloudflared` Quick Tunnel is running for `127.0.0.1:<port>`.
pub async fn ensure_detached_cli_tunnel(vault_dir: &Path, port: u16) -> Result<String, String> {
    if let Some(existing) = load_dashboard_tunnel_url(vault_dir) {
        if crate::messenger::telegram::review_tunnel::probe_tunnel_health(
            &existing,
            Duration::from_secs(3),
        )
        .await
        {
            return Ok(existing);
        }
        publish_dashboard_tunnel_url_for_pid(vault_dir, 0, None);
    }
    let _ = std::fs::create_dir_all(vault_dir);
    let log_path = vault_dir.join("cloudflared_dash.log");
    let mut child = spawn_detached_cloudflared(&log_path, port)?;
    let cf_pid = child.id();

    match wait_detached_tunnel_url(&mut child, &log_path).await {
        Ok(url) if crate::messenger::telegram::review_tunnel::wait_for_tunnel_ready(&url).await => {
            publish_dashboard_tunnel_url_for_pid(vault_dir, cf_pid, Some(&url));
            Ok(url)
        }
        Ok(url) => {
            let _ = child.kill();
            Err(format!("Cloudflare Quick Tunnel failed /health check ({url})"))
        }
        Err(e) => {
            let _ = child.kill();
            Err(e)
        }
    }
}
