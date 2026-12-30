//! # DoH-Backed Cloudflare Quick Tunnel DNS & Readiness Prober (`review_tunnel_dns.rs`)
//!
//! ## Overview
//! Prevents local `systemd-resolved` and ISP DNS `NXDOMAIN` negative-cache poisoning (60s SOA TTL)
//! by verifying brand-new `*.trycloudflare.com` A-record publication against Cloudflare `1.1.1.1`
//! DNS-over-HTTPS first, then pinning end-to-end HTTPS `/health` or `/auth/<token>/ping` probes
//! to the resolved IPv4 edge address while preserving full TLS SNI verification.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #doh-dns, #negative-cache-guard, #trycloudflare-readiness, #tunnel-probe

use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

const CF_DOH_ENDPOINT: &str = "https://cloudflare-dns.com/dns-query";
const GOOGLE_DOH_ENDPOINT: &str = "https://dns.google/resolve";
const DOH_INITIAL_SETTLE: Duration = Duration::from_millis(2500);
const DOH_SECOND_STAGE_WAIT: Duration = Duration::from_millis(3500);
const DOH_POLL_INTERVAL: Duration = Duration::from_millis(600);
const DOH_POST_PUBLISH_SETTLE: Duration = Duration::from_millis(500);
const DOH_FALLBACK_SETTLE: Duration = Duration::from_secs(2);

/// Outcome of querying Cloudflare `1.1.1.1` DNS-over-HTTPS for an `A` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DohLookup {
    /// Authoritative/edge DNS published one or more IPv4 addresses (`Status == 0`).
    Resolved(Vec<Ipv4Addr>),
    /// Domain does not exist yet or was reclaimed (`NXDOMAIN` / empty `A` answer).
    NotFound,
    /// DoH endpoint itself could not be reached or parsed; fall back to system DNS.
    Unavailable,
}

/// Returns `true` when `host` is a Cloudflare Quick Tunnel subdomain (`*.trycloudflare.com`).
pub(crate) fn is_trycloudflare_host(host: &str) -> bool {
    let low = host.trim().to_ascii_lowercase();
    low.ends_with(".trycloudflare.com") && low.len() > ".trycloudflare.com".len()
}

/// Parses a Cloudflare `application/dns-json` response into a [`DohLookup`].
pub(crate) fn parse_doh_ipv4_response(body: &str) -> DohLookup {
    let Ok(val) = serde_json::from_str::<Value>(body) else {
        return DohLookup::Unavailable;
    };
    let Some(status) = val.get("Status").and_then(Value::as_u64) else {
        return DohLookup::Unavailable;
    };
    if status != 0 {
        return DohLookup::NotFound;
    }
    let ips: Vec<Ipv4Addr> = val
        .get("Answer")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|a| a.get("type").and_then(Value::as_u64) == Some(1))
                .filter_map(|a| a.get("data").and_then(Value::as_str))
                .filter_map(|s| s.trim().parse::<Ipv4Addr>().ok())
                .collect()
        })
        .unwrap_or_default();
    if ips.is_empty() {
        DohLookup::NotFound
    } else {
        DohLookup::Resolved(ips)
    }
}

/// Queries a JSON DoH endpoint (`cloudflare-dns.com` or `dns.google`) for `host`'s IPv4 `A` records.
pub(crate) async fn query_doh_endpoint(
    endpoint: &str,
    host: &str,
    timeout: Duration,
) -> DohLookup {
    let Ok(client) = reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return DohLookup::Unavailable;
    };
    let Ok(mut url) = url::Url::parse(endpoint) else {
        return DohLookup::Unavailable;
    };
    url.query_pairs_mut()
        .append_pair("name", host)
        .append_pair("type", "A");
    match client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/dns-json")
        .send()
        .await
    {
        Ok(resp) if resp.status() == reqwest::StatusCode::OK => match resp.text().await {
            Ok(txt) => parse_doh_ipv4_response(&txt),
            Err(_) => DohLookup::Unavailable,
        },
        _ => DohLookup::Unavailable,
    }
}

/// Queries Cloudflare `1.1.1.1` DoH for `host`'s IPv4 `A` records without touching system DNS.
pub(crate) async fn query_doh_ipv4(host: &str, timeout: Duration) -> DohLookup {
    query_doh_endpoint(CF_DOH_ENDPOINT, host, timeout).await
}

fn build_probe_client(
    url_str: &str,
    timeout: Duration,
    pinned_ips: Option<&[Ipv4Addr]>,
) -> Option<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none());
    if let Some(ips) = pinned_ips.filter(|v| !v.is_empty())
        && let Ok(parsed) = url::Url::parse(url_str)
        && let Some(host) = parsed.host_str()
        && let Some(port) = parsed.port_or_known_default()
    {
        let addrs: Vec<SocketAddr> = ips
            .iter()
            .map(|ip| SocketAddr::new(IpAddr::V4(*ip), port))
            .collect();
        builder = builder.resolve_to_addrs(host, &addrs);
    }
    builder.build().ok()
}

async fn send_exact_body_probe(
    url: &str,
    expected_body: &str,
    timeout: Duration,
    pinned_ips: Option<&[Ipv4Addr]>,
) -> bool {
    let Some(client) = build_probe_client(url, timeout, pinned_ips) else {
        return false;
    };
    match client.get(url).send().await {
        Ok(resp) if resp.status() == reqwest::StatusCode::OK => resp
            .text()
            .await
            .map(|body| body.trim() == expected_body)
            .unwrap_or(false),
        _ => false,
    }
}

/// Performs a single live reachability check against `url`, asserting `HTTP 200 OK` and exact
/// trimmed `expected_body`. For `*.trycloudflare.com` hosts, checks `1.1.1.1` DoH first to avoid
/// stale positive caches or negative `NXDOMAIN` poisoning on the host resolver.
pub(crate) async fn probe_url_exact_body(
    url: &str,
    expected_body: &str,
    timeout: Duration,
) -> bool {
    let host_opt = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .filter(|h| is_trycloudflare_host(h));

    let pinned = if let Some(host) = host_opt {
        match query_doh_ipv4(&host, timeout.min(Duration::from_secs(3))).await {
            DohLookup::Resolved(ips) => Some(ips),
            DohLookup::NotFound => return false,
            DohLookup::Unavailable => None,
        }
    } else {
        None
    };
    send_exact_body_probe(url, expected_body, timeout, pinned.as_deref()).await
}

/// Uses staggered independent DoH resolvers (`cloudflare-dns.com`, then `dns.google`) after an
/// initial settle delay so neither local `systemd-resolved`/ISP DNS nor a single recursive cache
/// gets poisoned by premature `NXDOMAIN` (60s SOA TTL) responses.
async fn await_trycloudflare_dns_ips(host: &str, max_dns_wait: Duration) -> DohLookup {
    let start = Instant::now();
    tokio::time::sleep(DOH_INITIAL_SETTLE.min(max_dns_wait)).await;
    match query_doh_endpoint(CF_DOH_ENDPOINT, host, Duration::from_millis(2500)).await {
        DohLookup::Resolved(ips) => return DohLookup::Resolved(ips),
        DohLookup::Unavailable => return DohLookup::Unavailable,
        DohLookup::NotFound => {}
    }
    if start.elapsed() >= max_dns_wait {
        return DohLookup::NotFound;
    }
    let rem = max_dns_wait.saturating_sub(start.elapsed());
    tokio::time::sleep(DOH_SECOND_STAGE_WAIT.min(rem)).await;
    query_doh_endpoint(GOOGLE_DOH_ENDPOINT, host, Duration::from_millis(2500)).await
}

/// Waits for `*.trycloudflare.com` DNS publication on `1.1.1.1` (skipping DoH for non-tunnel URLs)
/// and verifies end-to-end `HTTP 200 OK` with exact trimmed `expected_body` within `max_wait`.
pub(crate) async fn wait_for_url_exact_body(
    url: &str,
    expected_body: &str,
    max_wait: Duration,
) -> bool {
    let start = Instant::now();
    let host_opt = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .filter(|h| is_trycloudflare_host(h));

    let pinned = if let Some(host) = host_opt {
        let dns_budget = max_wait.saturating_mul(2) / 3;
        match await_trycloudflare_dns_ips(&host, dns_budget.max(Duration::from_secs(4))).await {
            DohLookup::Resolved(ips) => {
                tokio::time::sleep(DOH_POST_PUBLISH_SETTLE).await;
                Some(ips)
            }
            DohLookup::NotFound => return false,
            DohLookup::Unavailable => {
                tokio::time::sleep(DOH_FALLBACK_SETTLE).await;
                None
            }
        }
    } else {
        None
    };

    while start.elapsed() < max_wait {
        let rem = max_wait.saturating_sub(start.elapsed());
        let probe_timeout = rem.min(Duration::from_secs(3)).max(Duration::from_millis(500));
        if send_exact_body_probe(url, expected_body, probe_timeout, pinned.as_deref()).await {
            return true;
        }
        if start.elapsed() >= max_wait {
            break;
        }
        tokio::time::sleep(DOH_POLL_INTERVAL).await;
    }
    false
}
