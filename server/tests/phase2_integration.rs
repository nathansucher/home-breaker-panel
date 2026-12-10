use std::path::PathBuf;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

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
                    json!({ "username": "nathan", "password": "test-password-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let raw = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    raw.split(';').next().unwrap().to_string()
}

#[tokio::test]
async fn bulldog_split_bus_breakers_tandems_collisions_and_warnings() {
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool,
        test_config(PathBuf::from("./data-unused")),
        50,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;

    // Create Bulldog Pushmatic split-bus panel
    let create_panel_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/panels")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Main Bulldog",
                        "location": "Basement",
                        "panel_role": "main_service",
                        "bus_type": "split_bus",
                        "breaker_style": "pushmatic",
                        "column_layout": "odd_even",
                        "phase_layout": "split_columns",
                        "total_slots": 20,
                        "split_upper_slots": 8,
                        "main_amperage": 100,
                        "voltage": "120/240V"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_panel_resp.status(), StatusCode::CREATED);
    let panel = body_json(create_panel_resp).await;
    let panel_id = panel["id"].as_str().unwrap().to_string();

    // Add horizontal 2-pole lower_bus_main at slots 1 & 2
    let lower_main_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "upper",
                        "poles": 2,
                        "amperage": 60,
                        "circuit_voltage": "240V",
                        "wire_gauge": "6 AWG",
                        "conductor_material": "copper",
                        "device_role": "lower_bus_main",
                        "label": "Lighting Main",
                        "slots": [
                            {"slot_number": 1, "half_slot": "A"},
                            {"slot_number": 1, "half_slot": "B"},
                            {"slot_number": 2, "half_slot": "A"},
                            {"slot_number": 2, "half_slot": "B"}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lower_main_resp.status(), StatusCode::CREATED);

    // Duplicate lower_bus_main rejected (409)
    let dup_lower_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "upper",
                        "poles": 2,
                        "amperage": 50,
                        "device_role": "lower_bus_main",
                        "label": "Second Main",
                        "slots": [
                            {"slot_number": 3, "half_slot": "A"},
                            {"slot_number": 3, "half_slot": "B"},
                            {"slot_number": 4, "half_slot": "A"},
                            {"slot_number": 4, "half_slot": "B"}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dup_lower_resp.status(), StatusCode::CONFLICT);

    // Same-leg vertical 2-pole at 3 & 5 rejected (400)
    let same_leg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "upper",
                        "poles": 2,
                        "amperage": 30,
                        "label": "Bad Same Leg",
                        "slots": [
                            {"slot_number": 3, "half_slot": "A"},
                            {"slot_number": 3, "half_slot": "B"},
                            {"slot_number": 5, "half_slot": "A"},
                            {"slot_number": 5, "half_slot": "B"}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(same_leg_resp.status(), StatusCode::BAD_REQUEST);

    // Tandem 9A and 9B in lower bus + overfused wire + MWBC same leg
    let t9a = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "lower",
                        "poles": 1,
                        "amperage": 20,
                        "wire_gauge": "14 AWG",
                        "conductor_material": "copper",
                        "handle_tie_group": "hall-mwbc",
                        "label": "Hall Lights",
                        "slots": [{"slot_number": 9, "half_slot": "A"}]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(t9a.status(), StatusCode::CREATED);

    let t9b = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "lower",
                        "poles": 1,
                        "amperage": 15,
                        "handle_tie_group": "hall-mwbc",
                        "label": "Hall Outlets",
                        "slots": [{"slot_number": 9, "half_slot": "B"}]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(t9b.status(), StatusCode::CREATED);

    // Colliding slot 9 full fails with 409 Conflict
    let collision_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "lower",
                        "poles": 1,
                        "amperage": 15,
                        "label": "Collision",
                        "slots": [
                            {"slot_number": 9, "half_slot": "A"},
                            {"slot_number": 9, "half_slot": "B"}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(collision_resp.status(), StatusCode::CONFLICT);

    // Fetch panel detail & check warnings (overfused_conductor + mwbc_same_leg)
    let detail_resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/panels/{panel_id}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(detail_resp.status(), StatusCode::OK);
    let detail = body_json(detail_resp).await;
    let warnings = detail["warnings"].as_array().unwrap();
    assert!(warnings.iter().any(|w| w["code"] == "overfused_conductor"));
    assert!(warnings.iter().any(|w| w["code"] == "mwbc_same_leg"));
}

#[tokio::test]
async fn quad_breaker_subpanel_cycles_resize_and_accessories() {
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool,
        test_config(PathBuf::from("./data-unused")),
        50,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;

    // Create Main 200A panel + Garage Subpanel
    let main_p = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/panels")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Main 200A",
                            "panel_role": "main_service",
                            "bus_type": "main_breaker",
                            "breaker_style": "toggle",
                            "column_layout": "odd_even",
                            "phase_layout": "alternating_rows",
                            "plug_on_neutral": true,
                            "total_slots": 20,
                            "main_amperage": 200
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let main_id = main_p["id"].as_str().unwrap().to_string();

    let sub_p = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/panels")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Garage Sub",
                            "panel_role": "subpanel",
                            "bus_type": "main_lug",
                            "breaker_style": "toggle",
                            "column_layout": "odd_even",
                            "phase_layout": "alternating_rows",
                            "total_slots": 12,
                            "main_amperage": 100
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let sub_id = sub_p["id"].as_str().unwrap().to_string();

    // Quad inner 2-pole at 1B + 3A in Main
    let quad_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{main_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "main",
                        "poles": 2,
                        "amperage": 30,
                        "circuit_voltage": "240V",
                        "label": "Dryer Quad",
                        "slots": [
                            {"slot_number": 1, "half_slot": "B"},
                            {"slot_number": 3, "half_slot": "A"}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(quad_resp.status(), StatusCode::CREATED);

    // Feeder at slot 18 & 20 feeding Garage Sub
    let feeder = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{main_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 2,
                            "amperage": 100,
                            "device_role": "subpanel_feeder",
                            "target_panel_id": sub_id,
                            "label": "Garage Feeder",
                            "slots": [
                                {"slot_number": 18, "half_slot": "A"},
                                {"slot_number": 18, "half_slot": "B"},
                                {"slot_number": 20, "half_slot": "A"},
                                {"slot_number": 20, "half_slot": "B"}
                            ]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let feeder_id = feeder["id"].as_str().unwrap().to_string();

    // Reverse feeder from Garage Sub back to Main must fail (400 cycle)
    let cycle_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{sub_id}/breakers"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "bus_section": "main",
                        "poles": 2,
                        "amperage": 60,
                        "device_role": "subpanel_feeder",
                        "target_panel_id": main_id,
                        "label": "Loop Feeder",
                        "slots": [
                            {"slot_number": 1, "half_slot": "A"},
                            {"slot_number": 1, "half_slot": "B"},
                            {"slot_number": 3, "half_slot": "A"},
                            {"slot_number": 3, "half_slot": "B"}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cycle_resp.status(), StatusCode::BAD_REQUEST);

    // Shrinking Main panel to 12 slots fails (409) because feeder is at 18/20
    let resize_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/panels/{main_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Main 200A",
                        "panel_role": "main_service",
                        "bus_type": "main_breaker",
                        "breaker_style": "toggle",
                        "column_layout": "odd_even",
                        "phase_layout": "alternating_rows",
                        "total_slots": 12,
                        "main_amperage": 200
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resize_resp.status(), StatusCode::CONFLICT);

    // Add External SPD accessory linked to feeder breaker & check linked_accessory_count
    let acc_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{main_id}/accessories"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "breaker_id": feeder_id,
                        "accessory_type": "surge_protector",
                        "name": "Eaton CHSPT2ULTRA",
                        "manufacturer": "Eaton",
                        "model_number": "CHSPT2ULTRA",
                        "health_status": "ok",
                        "last_inspected_date": "2026-12-01"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(acc_resp.status(), StatusCode::CREATED);

    let main_detail = body_json(
        app.oneshot(
            Request::builder()
                .uri(format!("/api/panels/{main_id}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    let feeder_breaker = main_detail["breakers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == feeder_id)
        .unwrap();
    assert_eq!(feeder_breaker["linked_accessory_count"], 1);
}

#[tokio::test]
async fn panel_photo_upload_validates_magic_bytes_headers_and_cleans_orphans() {
    let temp_dir = std::env::temp_dir().join(format!("hbp-upload-test-{}", uuid::Uuid::new_v4()));
    let uploads_dir = temp_dir.join("uploads");
    tokio::fs::create_dir_all(&uploads_dir).await.unwrap();

    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool,
        test_config(temp_dir.clone()),
        50,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;

    let panel = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/panels")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Photo Panel",
                            "panel_role": "main_service",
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
    .await;
    let panel_id = panel["id"].as_str().unwrap().to_string();

    // 1. Spoofed SVG upload rejected (400)
    let boundary = "----TestBoundary123";
    let svg_body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"evil.png\"\r\nContent-Type: image/png\r\n\r\n<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>\r\n--{boundary}--\r\n"
    );
    let bad_upload = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/photo"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(svg_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_upload.status(), StatusCode::BAD_REQUEST);

    // 2. Valid PNG magic bytes upload succeeds
    let mut png_bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    let mut multipart_bytes = Vec::new();
    multipart_bytes.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"panel.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    multipart_bytes.append(&mut png_bytes);
    multipart_bytes.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let ok_upload = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/photo"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(multipart_bytes))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_upload.status(), StatusCode::OK);
    let updated_panel = body_json(ok_upload).await;
    let photo_name = updated_panel["photo_path"].as_str().unwrap().to_string();
    assert!(uploads_dir.join(&photo_name).exists());

    // 3. Unauthenticated upload fetch rejected (401)
    let unauth_get = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/uploads/{photo_name}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_get.status(), StatusCode::UNAUTHORIZED);

    // 4. Authenticated fetch returns nosniff + sandbox CSP headers
    let authed_get = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/uploads/{photo_name}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(authed_get.status(), StatusCode::OK);
    assert_eq!(
        authed_get.headers().get("x-content-type-options").unwrap(),
        "nosniff"
    );
    assert_eq!(
        authed_get.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(),
        "default-src 'none'; sandbox"
    );

    // 5. Path traversal rejected (400)
    let traversal = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/uploads/..passwd")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(traversal.status(), StatusCode::BAD_REQUEST);

    // 6. Deleting photo cleans up orphaned file
    let del_photo = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/panels/{panel_id}/photo"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_photo.status(), StatusCode::OK);
    assert!(!uploads_dir.join(&photo_name).exists());

    let _ = tokio::fs::remove_dir_all(&temp_dir).await;
}
