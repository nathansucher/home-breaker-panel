use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use home_breaker_panel::auth::seed_initial_user_if_configured;
use home_breaker_panel::config::{Config, CookieSecureMode};
use home_breaker_panel::{build_router, db, AppState};

fn test_config(data_dir: PathBuf) -> Config {
    Config {
        host: "127.0.0.1".to_string(),
        port: 8080,
        data_dir,
        static_dir: PathBuf::from("./static-test-unused"),
        cookie_secure: CookieSecureMode::Auto,
        trust_proxy: false,
        app_username: None,
        app_password: None,
    }
}

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn setup_authed_cookie(app: &axum::Router) -> String {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "admin", "password": "strong-password-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    resp.headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

fn multipart_body(boundary: &str, filename: &str, content_type: &str, bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[tokio::test]
async fn global_security_headers_api_404_and_health_version_privacy() {
    let tmp = std::env::temp_dir().join(format!("hbp-sec-hdr-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));

    // 1. Unauthenticated /api/health omits version and includes security headers + no-store
    let health_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);
    let headers = health_resp.headers().clone();
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(headers.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(headers.get("referrer-policy").unwrap(), "no-referrer");
    assert!(headers.get("content-security-policy").is_some());
    assert_eq!(headers.get("cache-control").unwrap(), "no-store");
    let health_body = body_json(health_resp).await;
    assert_eq!(health_body["status"], "ok");
    assert!(health_body.get("version").is_none());

    // 2. Unauthenticated /api/auth/status omits version; authenticated includes version
    let unauthed_status = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(unauthed_status["version"].is_null());

    let cookie = setup_authed_cookie(&app).await;
    let authed_status = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/status")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(authed_status["authenticated"], true);
    assert!(authed_status["version"].as_str().is_some());

    // 3. Unknown /api/* returns JSON 404 (not 200 index.html)
    let not_found = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/does-not-exist")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(not_found.status(), StatusCode::NOT_FOUND);

    // 4. Upload serving keeps stricter sandbox CSP & private Cache-Control
    let panel_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/panels")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Main",
                        "bus_type": "main_breaker",
                        "breaker_style": "toggle",
                        "column_layout": "odd_even",
                        "phase_layout": "alternating_rows",
                        "total_slots": 20
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let panel_id = body_json(panel_resp).await["id"].as_str().unwrap().to_string();
    let png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x01];
    let boundary = "secimg";
    let up_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/photo"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(multipart_body(
                    boundary,
                    "p.png",
                    "image/png",
                    &png,
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(up_resp.status(), StatusCode::OK);
    let photo_path = body_json(up_resp).await["photo_path"]
        .as_str()
        .unwrap()
        .to_string();

    let img_resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/uploads/{photo_path}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(img_resp.status(), StatusCode::OK);
    assert_eq!(
        img_resp.headers().get("content-security-policy").unwrap(),
        "default-src 'none'; sandbox"
    );
    assert_eq!(
        img_resp.headers().get("cache-control").unwrap(),
        "private, max-age=3600"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn auth_body_limit_max_password_and_proxy_header_gates() {
    let pool = db::init_memory_pool().await.unwrap();
    let mut cfg = test_config(PathBuf::from("./data-unused"));
    cfg.trust_proxy = false;
    let app = build_router(AppState::with_rate_limit(
        pool.clone(),
        cfg,
        10,
        Duration::from_secs(60),
    ));

    // 1. Oversized login body (>16 KB) is rejected with 413 Payload Too Large
    let big_payload = format!("{{\"username\":\"admin\",\"password\":\"{}\"}}", "a".repeat(20_000));
    let resp_413 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(big_payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_413.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // 2. Setup password > 1024 bytes is rejected with 400
    let resp_pw = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "admin", "password": "x".repeat(1025) }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_pw.status(), StatusCode::BAD_REQUEST);

    // 3. When TRUST_PROXY=false, X-Forwarded-Proto: https does NOT add Secure flag,
    //    and X-Forwarded-Host does NOT satisfy CSRF origin check.
    let csrf_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::HOST, "internal:8080")
                .header("x-forwarded-host", "evil.example")
                .header(header::ORIGIN, "https://evil.example")
                .body(Body::from(
                    json!({ "username": "admin", "password": "strong-password-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(csrf_resp.status(), StatusCode::FORBIDDEN);

    let setup_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .header("x-forwarded-proto", "https")
                .body(Body::from(
                    json!({ "username": "admin", "password": "strong-password-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(setup_resp.status(), StatusCode::OK);
    let set_cookie = setup_resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(!set_cookie.contains("; Secure"));

    // 4. When TRUST_PROXY=true, rightmost X-Forwarded-For IP is used so spoofing leftmost cannot bypass rate limit
    let mut proxy_cfg = test_config(PathBuf::from("./data-unused"));
    proxy_cfg.trust_proxy = true;
    let proxy_app = build_router(AppState::with_rate_limit(
        pool,
        proxy_cfg,
        2,
        Duration::from_secs(60),
    ));

    for i in 1..=3 {
        let resp = proxy_app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .header("x-forwarded-for", format!("198.51.100.{i}, 203.0.113.9"))
                    .body(Body::from(
                        json!({ "username": "admin", "password": "wrong-password" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        if i <= 2 {
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
        } else {
            assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
        }
    }
}

#[tokio::test]
async fn partial_env_seeding_fails_and_search_escapes_wildcards() {
    let pool = db::init_memory_pool().await.unwrap();
    let mut cfg = test_config(PathBuf::from("./data-unused"));
    cfg.app_username = Some("admin".to_string());
    cfg.app_password = None;
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
    assert!(seed_initial_user_if_configured(&pool, &cfg, sem).await.is_err());

    let app = build_router(AppState::new(pool, test_config(PathBuf::from("./data-unused"))));
    let cookie = setup_authed_cookie(&app).await;

    // Create a panel named "Main Panel" and one named "100% Copper"
    for name in ["Main Panel", "100% Copper"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/panels")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": name,
                            "bus_type": "main_breaker",
                            "breaker_style": "toggle",
                            "column_layout": "odd_even",
                            "phase_layout": "alternating_rows",
                            "total_slots": 20
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
    }

    // Searching for literal "%" should match ONLY "100% Copper", not "Main Panel"
    let search_resp = body_json(
        app.oneshot(
            Request::builder()
                .uri("/api/search?q=%25")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    let hits = search_resp["panels"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["name"], "100% Copper");
}

#[tokio::test]
async fn backup_and_geometry_hardening_rejects_invalid_inputs() {
    let tmp = std::env::temp_dir().join(format!("hbp-sec-bak-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));
    let cookie = setup_authed_cookie(&app).await;

    // 1. Reject raw JSON backup > 10 MB
    let oversized_json = format!(
        "{{\"schema_version\":1,\"exported_at\":\"t\",\"panels\":[],\"breakers\":[],\"breaker_slots\":[],\"panel_accessories\":[],\"floors\":[],\"rooms\":[],\"fixtures\":[],\"pad\":\"{}\"}}",
        "a".repeat(10 * 1024 * 1024 + 100)
    );
    let boundary = "secbak";
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(multipart_body(
                    boundary,
                    "big.json",
                    "application/json",
                    oversized_json.as_bytes(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 2. Reject ZIP upload whose filename extension (.html) does not match PNG magic bytes
    let mut zip_cur = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut zip_cur);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zw.start_file("backup.json", opts).unwrap();
        zw.write_all(
            json!({
                "schema_version": 1,
                "exported_at": "t",
                "panels": [], "breakers": [], "breaker_slots": [],
                "panel_accessories": [], "floors": [], "rooms": [], "fixtures": []
            })
            .to_string()
            .as_bytes(),
        )
        .unwrap();
        zw.start_file("uploads/evil.html", opts).unwrap();
        zw.write_all(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
            .unwrap();
        zw.finish().unwrap();
    }
    let bad_ext_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(multipart_body(
                    boundary,
                    "bad-ext.zip",
                    "application/zip",
                    zip_cur.get_ref(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_ext_resp.status(), StatusCode::BAD_REQUEST);

    // 2b. Reject JSON backup with unsanitized photo_path and tampered pre_cutover_snapshot_json
    let bad_photo_json = json!({
        "schema_version": 1,
        "exported_at": "2026-01-01T00:00:00Z",
        "panels": [{
            "id": "p1", "name": "P1", "location": "", "status": "active",
            "panel_role": "main_service", "bus_type": "main_breaker",
            "breaker_style": "toggle", "column_layout": "odd_even",
            "phase_layout": "alternating_rows", "plug_on_neutral": 0,
            "total_slots": 20, "split_upper_slots": null, "main_amperage": 200,
            "voltage": "120/240V", "manufacturer": "", "model_number": "",
            "photo_path": "../secret.png", "notes": "", "sort_order": 0,
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
        }],
        "breakers": [], "breaker_slots": [], "panel_accessories": [],
        "floors": [], "rooms": [], "fixtures": []
    });
    let bad_photo_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(multipart_body(
                    boundary,
                    "bad-photo.json",
                    "application/json",
                    bad_photo_json.to_string().as_bytes(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_photo_resp.status(), StatusCode::BAD_REQUEST);

    let bad_snapshot_json = json!({
        "schema_version": 1,
        "exported_at": "2026-01-01T00:00:00Z",
        "panels": [
            {
                "id": "p1", "name": "P1", "location": "", "status": "archived",
                "panel_role": "main_service", "bus_type": "main_breaker",
                "breaker_style": "toggle", "column_layout": "odd_even",
                "phase_layout": "alternating_rows", "plug_on_neutral": 0,
                "total_slots": 20, "split_upper_slots": null, "main_amperage": 200,
                "voltage": "120/240V", "manufacturer": "", "model_number": "",
                "photo_path": null, "notes": "", "sort_order": 0,
                "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
            },
            {
                "id": "p2", "name": "P2", "location": "", "status": "active",
                "panel_role": "main_service", "bus_type": "main_breaker",
                "breaker_style": "toggle", "column_layout": "odd_even",
                "phase_layout": "alternating_rows", "plug_on_neutral": 0,
                "total_slots": 20, "split_upper_slots": null, "main_amperage": 200,
                "voltage": "120/240V", "manufacturer": "", "model_number": "",
                "photo_path": null, "notes": "", "sort_order": 1,
                "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
            }
        ],
        "breakers": [], "breaker_slots": [], "panel_accessories": [],
        "floors": [], "rooms": [], "fixtures": [],
        "panel_upgrades": [{
            "id": "u1", "name": "U1", "source_panel_id": "p1", "target_panel_id": "p2",
            "status": "completed", "target_date": null, "electrician_notes": "",
            "checklist_json": "{}",
            "pre_cutover_snapshot_json": "{\"source_panel_id\":\"wrong-panel\",\"source_panel_prev_status\":\"active\",\"target_panel_id\":\"p2\",\"target_panel_prev_status\":\"planned\",\"fixture_breakers\":[],\"panel_location_pins\":[],\"upstream_feeder_breakers\":[],\"cleared_source_feeder_targets\":[],\"added_target_subpanel_targets\":[],\"cancelled_sibling_upgrade_ids\":[]}",
            "completed_at": "2026-01-01T00:00:00Z",
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
        }]
    });
    let bad_snap_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(multipart_body(
                    boundary,
                    "bad-snap.json",
                    "application/json",
                    bad_snapshot_json.to_string().as_bytes(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_snap_resp.status(), StatusCode::BAD_REQUEST);

    // 3. Reject room with non-hex SVG paint URL color and extreme f64 overflow polygon
    let floor_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/floors")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(json!({ "name": "Floor 1" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let floor_id = body_json(floor_resp).await["id"].as_str().unwrap().to_string();

    let bad_color_room = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/rooms"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Bad Color",
                        "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0,
                        "color": "url(https://evil.example/x#p)"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_color_room.status(), StatusCode::BAD_REQUEST);

    let overflow_room = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/rooms"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Overflow",
                        "x": 0.0, "y": 0.0, "width": 10.0, "height": 10.0,
                        "points": [
                            {"x": -1e308, "y": 0.0},
                            {"x": 1e308, "y": 0.0},
                            {"x": 0.0, "y": 100.0}
                        ],
                        "color": "#334155"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(overflow_room.status(), StatusCode::BAD_REQUEST);

    let _ = std::fs::remove_dir_all(&tmp);
}
