//! # Unit & Live Loopback Integration Tests for `vault_auth` (`vault_auth_tests.rs`)

use super::vault::{current_unix_secs, VaultEntry, VaultStore};
use super::vault_auth::{
    browser::BrowserRuntime,
    browser_env::{acquire_profile_lock, cmdline_matches_profile, PROFILE_LOCK_FILE},
    cdp::{cdp_call_ws, list_page_targets, CdpController},
    cdp_state::{
        build_missing_cdp_cookies, seed_existing_storage_state, send_graceful_browser_close,
        validate_http_url,
    },
    canonical_storage_slug, parse_vault_auth_args,
    proxy::{
        build_ipc_router, has_active_auth_sessions, load_tunnel_endpoint, publish_tunnel_endpoint,
        RegisterAuthRouteReq, TunnelEndpointInfo, UnregisterAuthRouteReq,
    },
    resolve_auth_target,
    server::{await_session_completion, spawn_local_auth_server, AuthServerState, SessionOutcome},
    DEFAULT_AUTH_TTL_SECS,
};
use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tower::ServiceExt;

#[test]
fn test_vault_auth_options_and_slug_resolution() {
    assert_eq!(canonical_storage_slug("https-jlcpcb.com"), "jlcpcb");
    assert_eq!(canonical_storage_slug("https-www.lcsc.com"), "lcsc");
    assert_eq!(canonical_storage_slug("aliexpress.com"), "aliexpress");
    assert_eq!(canonical_storage_slug("devicemart.co.kr"), "devicemart");
    assert_eq!(canonical_storage_slug("wimzzang@gmail.com"), "google");
    assert_eq!(canonical_storage_slug("holtlab.io@gmail.com"), "holtlab");

    assert!(validate_http_url("file:///etc/passwd").is_err());
    assert!(validate_http_url("javascript:alert(1)").is_err());
    assert!(validate_http_url("https://accounts.google.com/").is_ok());

    let args: Vec<String> = vec![
        "https-jlcpcb.com",
        "--ttl",
        "900",
        "--url",
        "https://passport.jlcpcb.com/login",
        "--no-tunnel",
        "--profile",
        "default",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let parsed = parse_vault_auth_args(&args).unwrap();
    assert_eq!(parsed.site_key, "https-jlcpcb.com");
    assert_eq!(parsed.ttl_secs, 900);
    assert!(parsed.no_tunnel);
    assert_eq!(
        parsed.start_url.as_deref(),
        Some("https://passport.jlcpcb.com/login")
    );

    let bad_args = vec!["aliexpress.com".to_string(), "--url".to_string(), "file:///etc/shadow".to_string()];
    assert!(parse_vault_auth_args(&bad_args).is_err());
}

#[test]
fn test_resolve_auth_target_with_and_without_vault_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let vault_dir = tmp.path().join("vault");
    let store = VaultStore::new(&vault_dir);
    store
        .upsert_entry(VaultEntry {
            site_key: "https-jlcpcb.com".to_string(),
            title: "JLCPCB".to_string(),
            url: "https://jlcpcb.com/order".to_string(),
            username: "wim@example.com".to_string(),
            password: "TopSecretValue!77".to_string(),
            updated_at_secs: 0,
        })
        .unwrap();

    // Lookup by canonical alias ("jlcpcb") still resolves the "https-jlcpcb.com" VaultEntry
    let opts = parse_vault_auth_args(&["jlcpcb".to_string()]).unwrap();
    assert_eq!(opts.ttl_secs, DEFAULT_AUTH_TTL_SECS);
    let target = resolve_auth_target(&vault_dir, &opts).unwrap();
    assert_eq!(target.slug, "jlcpcb");
    assert!(target.context_dir.ends_with("chromium_jlcpcb_ctx"));
    assert!(target.state_path.ends_with("jlcpcb_storage_state.json"));
    assert_eq!(target.start_url, "https://jlcpcb.com/order");
    assert_eq!(target.entry.unwrap().password, "TopSecretValue!77");

    // Passwordless OAuth site ("google") works cleanly even without a VaultEntry
    let g_opts = parse_vault_auth_args(&["google".to_string()]).unwrap();
    let g_target = resolve_auth_target(&vault_dir, &g_opts).unwrap();
    assert_eq!(g_target.slug, "google");
    assert!(g_target.entry.is_none());
    assert_eq!(g_target.start_url, "https://accounts.google.com/");
}

#[tokio::test]
async fn test_warm_tunnel_proxy_ipc_security_and_active_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let vault_dir = tmp.path().join("vault");
    publish_tunnel_endpoint(&vault_dir, 8743).await;

    let ep = load_tunnel_endpoint(&vault_dir).unwrap();
    assert_eq!(ep.port, 8743);
    assert!(ep.ipc_port > 0);
    assert_eq!(ep.pid, std::process::id());
    assert_eq!(ep.ipc_secret.len(), 64);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(vault_dir.join("tunnel_endpoint.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Stale dead-worker PID must be rejected by load_tunnel_endpoint
    let stale_dir = tmp.path().join("stale_vault");
    std::fs::create_dir_all(&stale_dir).unwrap();
    let stale_ep = TunnelEndpointInfo {
        port: 8743,
        ipc_port: ep.ipc_port,
        pid: 999_999_999,
        ipc_secret: ep.ipc_secret.clone(),
    };
    std::fs::write(
        stale_dir.join("tunnel_endpoint.json"),
        serde_json::to_string(&stale_ep).unwrap(),
    )
    .unwrap();
    assert!(load_tunnel_endpoint(&stale_dir).is_none());

    let public_app = crate::telegram::review_server::build_review_router();
    let ipc_app = build_ipc_router();
    let token = hex::encode([0xABu8; 32]);

    // Spawn a genuine local HITL auth server for upstream ping verification
    let cdp = Arc::new(CdpController::new(19998, None, None));
    let auth_state = AuthServerState::new(
        token.clone(),
        "jlcpcb".to_string(),
        current_unix_secs() + 600,
        19998,
        "ws://127.0.0.1:19998/devtools/browser/mock".to_string(),
        tmp.path().join("jlcpcb_storage_state.json"),
        cdp,
    );
    let (genuine_hitl_port, srv_handle) = spawn_local_auth_server(auth_state).await.unwrap();
    let non_hitl_port = spawn_mock_target_site().await;

    let reg_payload = RegisterAuthRouteReq {
        token: token.clone(),
        local_port: genuine_hitl_port,
        expires_at_secs: current_unix_secs() + 600,
        skip_quick_tunnel: true,
    };

    // 0. Public :8743 router MUST NOT expose /internal/auth/register (404 Not Found)
    let res_pub_404 = public_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/internal/auth/register")
                .header("content-type", "application/json")
                .header("x-tuner-ipc-secret", &ep.ipc_secret)
                .body(Body::from(serde_json::to_string(&reg_payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_pub_404.status(), StatusCode::NOT_FOUND);

    // 1. Wrong IPC secret on loopback IPC router -> 403 Forbidden
    let res_forbid = ipc_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/internal/auth/register")
                .header("content-type", "application/json")
                .header("x-tuner-ipc-secret", "wrong-secret")
                .body(Body::from(serde_json::to_string(&reg_payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_forbid.status(), StatusCode::FORBIDDEN);

    // 2. SSRF attempt pointing local_port at a non-HITL service -> 400 Bad Request
    let ssrf_payload = RegisterAuthRouteReq {
        token: token.clone(),
        local_port: non_hitl_port,
        expires_at_secs: current_unix_secs() + 600,
        skip_quick_tunnel: true,
    };
    let res_ssrf = ipc_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/internal/auth/register")
                .header("content-type", "application/json")
                .header("x-tuner-ipc-secret", &ep.ipc_secret)
                .body(Body::from(serde_json::to_string(&ssrf_payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_ssrf.status(), StatusCode::BAD_REQUEST);

    // 3. Genuine HITL server + valid IPC secret -> 200 OK & proxy page works
    let res_ok = ipc_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/internal/auth/register")
                .header("content-type", "application/json")
                .header("x-tuner-ipc-secret", &ep.ipc_secret)
                .body(Body::from(serde_json::to_string(&reg_payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_ok.status(), StatusCode::OK);
    assert!(has_active_auth_sessions().await);

    let res_viewer = public_app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/auth/{token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_viewer.status(), StatusCode::OK);

    // 4. Unregister clears active auth session
    let unreg = UnregisterAuthRouteReq { token };
    let res_unreg = ipc_app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/internal/auth/unregister")
                .header("content-type", "application/json")
                .header("x-tuner-ipc-secret", &ep.ipc_secret)
                .body(Body::from(serde_json::to_string(&unreg).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_unreg.status(), StatusCode::OK);
    assert!(!has_active_auth_sessions().await);
    srv_handle.abort();
}

async fn spawn_mock_target_site() -> u16 {
    let page_html = r#"<!DOCTYPE html><html><body>
        <input id="u" type="text" autofocus />
        <input id="p" type="password" />
        <script>localStorage.setItem('hitl_ls_key', 'hitl_ls_val');</script>
    </body></html>"#;
    let app = Router::new().route(
        "/login",
        get(move || async move {
            (
                [(header::SET_COOKIE, "hitl_session=verified_cookie_123; Path=/")],
                axum::response::Html(page_html),
            )
                .into_response()
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    port
}

async fn drive_mock_ws_viewer(ws_url: &str, secret_pw: &str) {
    let (mut ws, _) = connect_async(ws_url).await.unwrap();
    let mut got_jpeg = false;
    for _ in 0..20 {
        if let Some(Ok(Message::Binary(bytes))) = ws.next().await
            && bytes.len() > 100
            && bytes[0] == 0xFF
            && bytes[1] == 0xD8
        {
            got_jpeg = true;
            break;
        }
    }
    assert!(got_jpeg, "Expected JPEG binary frame from CDP streamer");

    // Forbidden file:// navigation must never crash or expose local files
    ws.send(Message::Text(
        json!({"type": "goto", "url": "file:///etc/passwd"}).to_string(),
    ))
    .await
    .unwrap();

    // Type Vault username, Tab to password, type Vault password, and save!
    for act in [
        json!({"type": "vault_user"}),
        json!({"type": "key", "key": "Tab"}),
        json!({"type": "vault_pass"}),
        json!({"type": "save_and_exit"}),
    ] {
        ws.send(Message::Text(act.to_string())).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    }

    let mut saw_done = false;
    while let Some(Ok(msg)) = ws.next().await {
        if let Message::Text(txt) = msg {
            assert!(
                !txt.contains(secret_pw),
                "Plaintext Vault password leaked over WebSocket: {txt}"
            );
            if txt.contains("\"done\":true") {
                saw_done = true;
                break;
            }
        }
    }
    assert!(saw_done, "Expected save_and_exit completion notice");
}

#[tokio::test]
async fn test_live_xvfb_cdp_vault_typing_storage_state_and_cleanup() {
    let site_port = spawn_mock_target_site().await;
    let tmp = tempfile::tempdir().unwrap();
    let ctx_dir = tmp.path().join("chromium_mock_ctx");
    let state_path = tmp.path().join("mock_storage_state.json");
    let secret_pw = "UltraSecretVaultPw#2026";

    let mut browser = BrowserRuntime::launch(&ctx_dir, "about:blank").await.unwrap();
    assert!(
        acquire_profile_lock(&ctx_dir).is_err(),
        "BrowserRuntime must hold exclusive .vault_profile.lock while active"
    );
    let cdp = Arc::new(CdpController::new(
        browser.cdp_port,
        Some("wim_user".to_string()),
        Some(secret_pw.to_string()),
    ));
    cdp.navigate_initial(&format!("http://127.0.0.1:{site_port}/login"))
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    let token = hex::encode([0xCDu8; 32]);
    let srv_state = AuthServerState::new(
        token.clone(),
        "mock".to_string(),
        current_unix_secs() + 120,
        browser.cdp_port,
        browser.browser_ws_url.clone(),
        state_path.clone(),
        cdp,
    );
    let (auth_port, srv_handle) = spawn_local_auth_server(srv_state.clone()).await.unwrap();

    // Verify viewer HTML never embeds plaintext password
    let html = reqwest::get(format!("http://127.0.0.1:{auth_port}/auth/{token}"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!html.contains(secret_pw));
    assert!(html.contains("\"has_password\":true"));

    let ws_url = format!("ws://127.0.0.1:{auth_port}/auth/{token}/ws");
    let client_task = tokio::spawn(async move {
        drive_mock_ws_viewer(&ws_url, secret_pw).await;
    });

    let outcome = await_session_completion(&srv_state, 20).await;
    client_task.await.unwrap();

    // Verify Vault credentials actually typed into DOM inputs via CDP
    let pages = list_page_targets(browser.cdp_port).await;
    let dom_vals = cdp_call_ws(
        &pages[0].ws_url,
        "Runtime.evaluate",
        json!({"expression": "document.getElementById('u').value + '|' + document.getElementById('p').value", "returnByValue": true}),
    )
    .await
    .unwrap();
    assert_eq!(
        dom_vals["result"]["value"].as_str(),
        Some("wim_user|UltraSecretVaultPw#2026")
    );

    match outcome {
        SessionOutcome::SavedByUser(sum) => assert!(sum.cookie_count >= 1),
        SessionOutcome::Aborted { reason, .. } => panic!("Unexpected abort: {reason}"),
    }

    srv_handle.abort();
    send_graceful_browser_close(&browser.browser_ws_url).await;
    browser.shutdown().await;
    assert!(
        acquire_profile_lock(&ctx_dir).is_ok(),
        "BrowserRuntime::shutdown must release .vault_profile.lock after Chrome exits"
    );

    // Verify exported Playwright storage_state.json schema & 0600 permissions
    let saved_json: Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
    assert!(saved_json["cookies"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["name"] == "hitl_session" && c["value"] == "verified_cookie_123"));
    assert!(saved_json["origins"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["localStorage"][0]["name"] == "hitl_ls_key"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&state_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

async fn spawn_mock_cdp_cookie_ws(
    live_cookies: Vec<Value>,
) -> (String, Arc<tokio::sync::Mutex<Vec<Value>>>) {
    use axum::extract::ws::{Message as AxumWsMsg, WebSocketUpgrade};
    let live = Arc::new(live_cookies);
    let set_calls: Arc<tokio::sync::Mutex<Vec<Value>>> = Arc::new(tokio::sync::Mutex::new(vec![]));
    let calls_ref = set_calls.clone();
    let app = Router::new().route(
        "/cdp",
        get(move |ws: WebSocketUpgrade| {
            let live = live.clone();
            let calls = calls_ref.clone();
            async move {
                ws.on_upgrade(move |mut sock| async move {
                    while let Some(Ok(AxumWsMsg::Text(txt))) = sock.next().await {
                        let req: Value = serde_json::from_str(&txt).unwrap();
                        let id = req["id"].as_u64().unwrap_or(1);
                        let method = req["method"].as_str().unwrap_or("");
                        let result = if method == "Storage.getCookies" {
                            json!({ "cookies": *live })
                        } else if method == "Storage.setCookies" {
                            calls.lock().await.push(req["params"]["cookies"].clone());
                            json!({})
                        } else {
                            json!({})
                        };
                        let resp = json!({ "id": id, "result": result }).to_string();
                        let _ = sock.send(AxumWsMsg::Text(resp)).await;
                    }
                })
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("ws://127.0.0.1:{port}/cdp"), set_calls)
}

#[tokio::test]
async fn test_seed_existing_storage_state_preserves_live_cookies_and_seeds_missing_only() {
    let live = vec![
        json!({"domain": ".google.com", "name": "SID", "path": "/", "value": "LIVE_SID_V2"}),
        json!({"domain": ".google.com", "name": "__Secure-1PSID", "path": "/", "value": "LIVE_1PSID_V2"}),
        json!({"domain": ".google.com", "name": "__Secure-1PSIDTS", "path": "/", "value": "LIVE_TS_V2"}),
        json!({"domain": ".google.com", "name": "OSID", "path": "/", "value": "LIVE_OSID_V2"}),
    ];
    let saved = vec![
        json!({"domain": ".google.com", "name": "SID", "path": "/", "value": "STALE_SID_V1", "expires": 1999999999.0}),
        json!({"domain": ".google.com", "name": "__Secure-1PSID", "path": "/", "value": "STALE_1PSID_V1", "expires": 1999999999.0}),
        json!({"domain": ".google.com", "name": "__Secure-1PSIDTS", "path": "/", "value": "STALE_TS_V1", "expires": 1999999999.0}),
        json!({"domain": ".google.com", "name": "OSID", "path": "/", "value": "STALE_OSID_V1", "expires": 1999999999.0}),
        json!({"domain": ".google.com", "name": "OSID", "path": "/mail", "value": "MAIL_SCOPED_OSID", "expires": -1.0}),
        json!({"domain": ".jlcpcb.com", "name": "JLCPCB_SESSION_ID", "path": "/", "value": "EPHEMERAL_SESS", "expires": -1.0, "httpOnly": true, "secure": true, "sameSite": "Lax"}),
    ];

    let missing = build_missing_cdp_cookies(&saved, &live);
    assert_eq!(missing.len(), 2);
    assert!(missing.iter().all(|c| c["value"] != "STALE_SID_V1"));
    assert!(missing.iter().any(|c| c["name"] == "JLCPCB_SESSION_ID" && c.get("expires").is_none()));
    assert!(missing.iter().any(|c| c["name"] == "OSID" && c["path"] == "/mail"));

    let tmp = tempfile::tempdir().unwrap();
    let state_path = tmp.path().join("google_storage_state.json");
    std::fs::write(&state_path, json!({"cookies": saved, "origins": []}).to_string()).unwrap();

    let (ws_url, set_calls) = spawn_mock_cdp_cookie_ws(live.clone()).await;
    seed_existing_storage_state(&ws_url, &state_path).await;
    let calls = set_calls.lock().await;
    assert_eq!(calls.len(), 1);
    let seeded = calls[0].as_array().unwrap();
    assert_eq!(seeded.len(), 2);
    assert!(seeded.iter().any(|c| c["name"] == "JLCPCB_SESSION_ID"));
    assert!(!seeded.iter().any(|c| c["name"] == "SID" || c["name"] == "__Secure-1PSIDTS"));
    drop(calls);

    // When all saved cookies already exist in Chrome's DB, Storage.setCookies must not be called.
    let all_present_path = tmp.path().join("already_present.json");
    std::fs::write(&all_present_path, json!({"cookies": live, "origins": []}).to_string()).unwrap();
    let (ws_url2, set_calls2) = spawn_mock_cdp_cookie_ws(live).await;
    seed_existing_storage_state(&ws_url2, &all_present_path).await;
    assert!(set_calls2.lock().await.is_empty());
}

#[test]
fn test_cmdline_matches_profile_handles_space_flattened_chrome_and_symlinks() {
    let tmp = tempfile::tempdir().unwrap();
    let real_ctx = tmp.path().join("chromium_google_ctx");
    std::fs::create_dir_all(&real_ctx).unwrap();

    // Linux Google Chrome v149 space-flattened /proc/<pid>/cmdline
    let flattened = format!(
        "/opt/google/chrome/chrome --lang=ko-KR --user-data-dir={} --no-sandbox ",
        real_ctx.display()
    );
    assert!(cmdline_matches_profile(flattened.as_bytes(), &real_ctx));

    // Standard NUL-separated /proc/<pid>/cmdline
    let nul_sep = format!(
        "/usr/bin/chromium\0--disable-infobars\0--user-data-dir={}\0",
        real_ctx.display()
    );
    assert!(cmdline_matches_profile(nul_sep.as_bytes(), &real_ctx));

    // Non-Chrome process mentioning --user-data-dir must NOT match
    let non_chrome = format!("/usr/bin/python3\0vault_browser.py\0--user-data-dir={}\0", real_ctx.display());
    assert!(!cmdline_matches_profile(non_chrome.as_bytes(), &real_ctx));

    // Different sibling directory with shared prefix must NOT match
    let other_ctx = format!(
        "/opt/google/chrome/chrome --user-data-dir={}_other --no-sandbox",
        real_ctx.display()
    );
    assert!(!cmdline_matches_profile(other_ctx.as_bytes(), &real_ctx));

    // Symlink vs canonicalized path parity
    #[cfg(unix)]
    {
        let link_ctx = tmp.path().join("symlink_google_ctx");
        std::os::unix::fs::symlink(&real_ctx, &link_ctx).unwrap();
        assert!(cmdline_matches_profile(flattened.as_bytes(), &link_ctx));
        let via_link = format!("/usr/bin/google-chrome-stable --user-data-dir={}", link_ctx.display());
        assert!(cmdline_matches_profile(via_link.as_bytes(), &real_ctx));
    }
}

#[tokio::test]
async fn test_vault_profile_lock_blocks_concurrent_access_and_releases_on_drop() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx_dir = tmp.path().join("chromium_google_ctx");
    let lock_path = ctx_dir.join(PROFILE_LOCK_FILE);
    let singleton = ctx_dir.join("SingletonLock");

    let guard = acquire_profile_lock(&ctx_dir).unwrap();
    std::fs::write(&singleton, "active-singleton").unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&lock_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let meta = std::fs::read_to_string(&lock_path).unwrap();
    assert!(meta.contains(&format!("pid={}", std::process::id())));

    // Concurrent acquire must fail immediately with holder details
    let err = acquire_profile_lock(&ctx_dir).err().unwrap();
    assert!(err.contains("already locked"), "Unexpected error: {err}");
    assert!(err.contains(&format!("pid={}", std::process::id())));

    // BrowserRuntime::launch must also fail BEFORE deleting SingletonLock
    let launch_err = BrowserRuntime::launch(&ctx_dir, "about:blank").await.err().unwrap();
    assert!(launch_err.contains("already locked"), "Unexpected launch error: {launch_err}");
    assert!(singleton.exists(), "SingletonLock must not be removed while profile lock is held");

    // Releasing guard unlocks immediately for subsequent sessions
    drop(guard);
    let reacquired = acquire_profile_lock(&ctx_dir);
    assert!(reacquired.is_ok(), "Expected lock re-acquisition after Drop");
}

#[tokio::test]
async fn test_establish_auth_tunnel_unregisters_dead_warm_https_and_returns_no_tunnel_fallback() {
    use super::vault_auth::tunnel::{establish_auth_tunnel, ActiveTunnel};
    use axum::routing::post;
    use std::sync::atomic::{AtomicBool, Ordering};

    let tmp = tempfile::tempdir().unwrap();
    let vault_dir = tmp.path().join("vault");
    std::fs::create_dir_all(&vault_dir).unwrap();

    let unregistered = Arc::new(AtomicBool::new(false));
    let unreg_c = unregistered.clone();
    let ipc_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ipc_port = ipc_listener.local_addr().unwrap().port();
    let ipc_srv = tokio::spawn(async move {
        let app = Router::new()
            .route(
                "/internal/auth/register",
                post(|| async {
                    axum::Json(json!({ "public_url": "http://100.111.32.91:8743/auth/tok" }))
                }),
            )
            .route(
                "/internal/auth/unregister",
                post(move || {
                    let u = unreg_c.clone();
                    async move {
                        u.store(true, Ordering::SeqCst);
                        axum::Json(json!({ "removed": true }))
                    }
                }),
            );
        axum::serve(ipc_listener, app).await.ok();
    });

    let ep = TunnelEndpointInfo {
        port: 8743,
        ipc_port,
        pid: std::process::id(),
        ipc_secret: "test-secret".to_string(),
    };
    std::fs::write(
        vault_dir.join("tunnel_endpoint.json"),
        serde_json::to_string(&ep).unwrap(),
    )
    .unwrap();

    // Non-loopback Tailscale/LAN fallback from warm `:8743` is accepted immediately even when no_tunnel=false
    let (url, mut active) = establish_auth_tunnel(&vault_dir, 19999, "tok", 300, false)
        .await
        .unwrap();
    assert_eq!(url, "http://100.111.32.91:8743/auth/tok");
    assert!(matches!(active, ActiveTunnel::WarmProxy { .. }));
    active.teardown().await;
    assert!(unregistered.load(Ordering::SeqCst));
    ipc_srv.abort();

    // Verify verify_auth_ping accepts exact HITL_PING_MAGIC and rejects non-200 / wrong body
    use super::vault_auth::proxy::HITL_PING_MAGIC;
    use super::vault_auth::tunnel::verify_auth_ping;
    let ping_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ping_port = ping_listener.local_addr().unwrap().port();
    let ping_srv = tokio::spawn(async move {
        let app = Router::new()
            .route("/auth/ok/ping", get(|| async { HITL_PING_MAGIC }))
            .route("/auth/bad/ping", get(|| async { (StatusCode::from_u16(530).unwrap(), "error") }));
        axum::serve(ping_listener, app).await.ok();
    });
    assert!(verify_auth_ping(&format!("http://127.0.0.1:{ping_port}/auth/ok"), std::time::Duration::from_secs(2)).await);
    assert!(!verify_auth_ping(&format!("http://127.0.0.1:{ping_port}/auth/bad"), std::time::Duration::from_millis(900)).await);
    ping_srv.abort();
}
