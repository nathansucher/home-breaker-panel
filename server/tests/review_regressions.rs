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
async fn multipart_uploads_over_2mb_succeed() {
    let tmp = std::env::temp_dir().join(format!("hbp-reg-2mb-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));
    let cookie = setup_authed_cookie(&app).await;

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
                        "name": "Main Panel",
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
    assert_eq!(panel_resp.status(), StatusCode::CREATED);
    let panel_id = body_json(panel_resp).await["id"].as_str().unwrap().to_string();

    // 2.5 MiB PNG payload (exceeds Axum's 2 MiB DefaultBodyLimit)
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.resize(2_600_000, 0xAB);
    let boundary = "hbp2mb";
    let body = multipart_body(boundary, "big.png", "image/png", &png);

    let resp = app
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
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn spoofed_xff_does_not_bypass_rate_limit_and_change_password_is_limited() {
    let pool = db::init_memory_pool().await.unwrap();
    let state = AppState::with_rate_limit(
        pool,
        test_config(PathBuf::from("./data-unused")),
        2,
        Duration::from_secs(60),
    );
    let app = build_router(state);
    let cookie = setup_authed_cookie(&app).await;

    // 3 logins with different spoofed X-Forwarded-For headers should still hit 429 on attempt 3
    for i in 1..=3 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .header("x-forwarded-for", format!("10.0.0.{i}"))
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

    // change_password is also rate-limited
    for i in 1..=3 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/password")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "current_password": "wrong-password",
                            "new_password": "new-password-456"
                        })
                        .to_string(),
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
async fn backup_import_rejects_oversized_zip_entry_and_mismatched_slot_panel() {
    let tmp = std::env::temp_dir().join(format!("hbp-reg-bak-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));
    let cookie = setup_authed_cookie(&app).await;

    // 1. Oversized backup.json inside a highly-compressible ZIP (>10 MB uncompressed)
    let mut zip_buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut zip_buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("backup.json", opts).unwrap();
        let big = vec![b' '; 11 * 1024 * 1024];
        zip.write_all(&big).unwrap();
        zip.finish().unwrap();
    }
    let boundary = "hbpzip";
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
                    "bomb.zip",
                    "application/zip",
                    zip_buf.get_ref(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 2. JSON backup with breaker_slots.panel_id != breakers.panel_id
    let bad_json = json!({
        "schema_version": 1,
        "exported_at": "2026-01-01T00:00:00Z",
        "panels": [
            {
                "id": "p1", "name": "P1", "location": "", "status": "active",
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
                "panel_role": "subpanel", "bus_type": "main_lug",
                "breaker_style": "toggle", "column_layout": "odd_even",
                "phase_layout": "alternating_rows", "plug_on_neutral": 0,
                "total_slots": 20, "split_upper_slots": null, "main_amperage": 100,
                "voltage": "120/240V", "manufacturer": "", "model_number": "",
                "photo_path": null, "notes": "", "sort_order": 1,
                "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
            }
        ],
        "breakers": [
            {
                "id": "b1", "panel_id": "p1", "bus_section": "main",
                "handle_tie_group": null, "poles": 1, "amperage": 20,
                "circuit_voltage": "120V", "wire_gauge": "12 AWG",
                "conductor_material": "copper", "is_grounded": "yes",
                "is_generator_backed": 0, "protection_type": "standard",
                "device_role": "branch", "target_panel_id": null,
                "label": "Kitchen", "category": "general", "color": "#64748b",
                "is_on": 1, "notes": "",
                "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
            }
        ],
        "breaker_slots": [
            { "breaker_id": "b1", "panel_id": "p2", "slot_number": 1, "half_slot": "A" },
            { "breaker_id": "b1", "panel_id": "p2", "slot_number": 1, "half_slot": "B" }
        ],
        "panel_accessories": [],
        "floors": [],
        "rooms": [],
        "fixtures": []
    });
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
                    "bad.json",
                    "application/json",
                    bad_json.to_string().as_bytes(),
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn upgrade_guards_prevent_target_delete_cancelled_reopen_archived_photo_and_dirty_revert() {
    let tmp = std::env::temp_dir().join(format!("hbp-reg-upg-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));
    let cookie = setup_authed_cookie(&app).await;

    // Create active source panel + 1 breaker + 1 floor
    let p_old = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/panels")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Old Main",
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
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let src_b = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{p_old}/breakers"))
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 1,
                            "amperage": 20,
                            "label": "Living Room",
                            "slots": [
                                { "slot_number": 1, "half_slot": "A" },
                                { "slot_number": 1, "half_slot": "B" }
                            ]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let floor_id = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/floors")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(json!({ "name": "Main Floor" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Create two sibling upgrades U1 and U2
    let mk_upgrade = |name: &str| {
        json!({
            "name": name,
            "source_panel_id": p_old,
            "target_panel": {
                "name": format!("{name} Target"),
                "bus_type": "main_breaker",
                "breaker_style": "toggle",
                "column_layout": "odd_even",
                "phase_layout": "alternating_rows",
                "total_slots": 40
            }
        })
    };

    let u1_json = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/upgrades")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(mk_upgrade("U1").to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let u1_id = u1_json["id"].as_str().unwrap().to_string();
    let u1_target_panel = u1_json["target_panel"]["id"].as_str().unwrap().to_string();

    let u2_id = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/upgrades")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(mk_upgrade("U2").to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Add target breaker on U1's planned panel
    let tgt_b = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{u1_target_panel}/breakers"))
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 1,
                            "amperage": 20,
                            "label": "Living Room New",
                            "slots": [
                                { "slot_number": 1, "half_slot": "A" },
                                { "slot_number": 1, "half_slot": "B" }
                            ]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Duplicate mapping returns 400 (not 500)
    let dup_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{u1_id}/mappings"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "mappings": [
                            { "source_breaker_id": src_b, "target_breaker_id": tgt_b, "action": "move" },
                            { "source_breaker_id": src_b, "target_breaker_id": tgt_b, "action": "move" }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dup_resp.status(), StatusCode::BAD_REQUEST);

    // Unknown fixture_id in fixture-overrides returns 400 (not 500)
    let bad_ov = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{u1_id}/fixture-overrides"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "overrides": [{ "fixture_id": "nonexistent", "target_breaker_id": tgt_b }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_ov.status(), StatusCode::BAD_REQUEST);

    // Valid mapping + cutover U1
    let map_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{u1_id}/mappings"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "mappings": [
                            { "source_breaker_id": src_b, "target_breaker_id": tgt_b, "action": "move" }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(map_resp.status(), StatusCode::OK);

    let cut_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{u1_id}/cutover"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cut_resp.status(), StatusCode::OK);

    // Deleting promoted target panel is blocked with 409 Conflict
    let del_tgt = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/panels/{u1_target_panel}"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_tgt.status(), StatusCode::CONFLICT);

    // Re-opening cancelled sibling U2 is rejected with 400
    let reopen_u2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{u2_id}"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "name": "U2", "status": "draft" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reopen_u2.status(), StatusCode::BAD_REQUEST);

    // Archived source panel rejects photo upload/delete with 400
    let archived_photo_del = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/panels/{p_old}/photo"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(archived_photo_del.status(), StatusCode::BAD_REQUEST);

    // Link a new fixture to the promoted panel after cutover -> revert blocked with 409
    let new_fx = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/fixtures"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Post-Cutover Outlet",
                        "fixture_type": "outlet",
                        "breaker_id": tgt_b,
                        "x": 100.0,
                        "y": 100.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(new_fx.status(), StatusCode::CREATED);

    let rev_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{u1_id}/revert"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rev_resp.status(), StatusCode::CONFLICT);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn revert_cutover_restores_ready_status() {
    let tmp = std::env::temp_dir().join(format!("hbp-reg-ready-rev-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));
    let cookie = setup_authed_cookie(&app).await;

    let p_old = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/panels")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Source Panel",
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
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let src_b = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{p_old}/breakers"))
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 1,
                            "amperage": 20,
                            "label": "Kitchen",
                            "slots": [
                                { "slot_number": 1, "half_slot": "A" },
                                { "slot_number": 1, "half_slot": "B" }
                            ]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let upg = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/upgrades")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Ready Revert Plan",
                            "source_panel_id": p_old,
                            "target_panel": {
                                "name": "Target Panel",
                                "bus_type": "main_breaker",
                                "breaker_style": "toggle",
                                "column_layout": "odd_even",
                                "phase_layout": "alternating_rows",
                                "total_slots": 40
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let upg_id = upg["id"].as_str().unwrap().to_string();
    let tgt_panel = upg["target_panel"]["id"].as_str().unwrap().to_string();

    let tgt_b = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{tgt_panel}/breakers"))
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 1,
                            "amperage": 20,
                            "label": "Kitchen",
                            "slots": [
                                { "slot_number": 1, "half_slot": "A" },
                                { "slot_number": 1, "half_slot": "B" }
                            ]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let map_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{upg_id}/mappings"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "mappings": [
                            {
                                "source_breaker_id": src_b,
                                "target_breaker_id": tgt_b,
                                "action": "move",
                                "cutover_notes": ""
                            }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(map_resp.status(), StatusCode::OK);

    let ready_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{upg_id}"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Ready Revert Plan",
                        "status": "ready"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ready_resp.status(), StatusCode::OK);
    assert_eq!(body_json(ready_resp).await["status"], "ready");

    let cutover_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{upg_id}/cutover"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cutover_resp.status(), StatusCode::OK);
    assert_eq!(body_json(cutover_resp).await["status"], "completed");

    let revert_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{upg_id}/revert"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revert_resp.status(), StatusCode::OK);
    assert_eq!(body_json(revert_resp).await["status"], "ready");

    let _ = std::fs::remove_dir_all(&tmp);
}
