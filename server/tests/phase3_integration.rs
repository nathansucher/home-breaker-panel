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
async fn floors_rooms_polygon_translation_gfci_chains_and_active_isolation() {
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool.clone(),
        test_config(PathBuf::from("./data-unused")),
        50,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;

    // 1. Create active panel & breaker + insert a planned panel directly in SQLite to test isolation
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
                            "name": "Main Panel",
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

    let breaker = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{panel_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 1,
                            "amperage": 20,
                            "label": "Kitchen Outlets",
                            "slots": [
                                {"slot_number": 1, "half_slot": "A"},
                                {"slot_number": 1, "half_slot": "B"}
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
    let breaker_id = breaker["id"].as_str().unwrap().to_string();

    // Insert planned panel + breaker directly to verify live fixtures cannot link to planned breakers
    sqlx::query(
        r#"
        INSERT INTO panels (id, name, status, bus_type, breaker_style, column_layout, phase_layout, total_slots, created_at, updated_at)
        VALUES ('planned-p', 'Future 200A', 'planned', 'main_breaker', 'toggle', 'odd_even', 'alternating_rows', 40, 't', 't')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO breakers (id, panel_id, bus_section, label, created_at, updated_at) VALUES ('planned-b', 'planned-p', 'main', 'Draft', 't', 't')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 2. Create two floors out of order and check sorting by level_order
    let f_first = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/floors")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(json!({"name": "1st Floor", "level_order": 1}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let floor1_id = f_first["id"].as_str().unwrap().to_string();

    let _f_base = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/floors")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(json!({"name": "Basement", "level_order": 0}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let floors_list = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/floors")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(floors_list[0]["name"], "Basement");
    assert_eq!(floors_list[1]["name"], "1st Floor");

    // 3. Create L-shaped polygon room: (100,100) -> (300,100) -> (300,200) -> (200,200) -> (200,300) -> (100,300)
    // Note: point (250, 250) is inside bounding box [100..300]x[100..300] but OUTSIDE the L-polygon!
    // Point (150, 250) is INSIDE the L-polygon!
    let l_room = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor1_id}/rooms"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "L-Kitchen",
                            "x": 100.0,
                            "y": 100.0,
                            "width": 200.0,
                            "height": 200.0,
                            "points": [
                                {"x": 100.0, "y": 100.0},
                                {"x": 300.0, "y": 100.0},
                                {"x": 300.0, "y": 200.0},
                                {"x": 200.0, "y": 200.0},
                                {"x": 200.0, "y": 300.0},
                                {"x": 100.0, "y": 300.0}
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
    let room_id = l_room["id"].as_str().unwrap().to_string();

    // Place GFCI outlet inside L-Kitchen at (150, 250) -> auto-resolves room_id
    let gfci = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor1_id}/fixtures"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Counter GFCI",
                            "fixture_type": "gfci_outlet",
                            "breaker_id": breaker_id,
                            "x": 150.0,
                            "y": 250.0
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let gfci_id = gfci["id"].as_str().unwrap().to_string();
    assert_eq!(gfci["room_id"], room_id);
    assert_eq!(gfci["room_name"], "L-Kitchen");

    // Place outlet outside L-Kitchen cutout at (250, 250) -> room_id must be NULL!
    let outside_fix = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor1_id}/fixtures"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Dining Outlet",
                            "fixture_type": "outlet",
                            "protected_by_fixture_id": gfci_id,
                            "x": 250.0,
                            "y": 250.0
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let outside_id = outside_fix["id"].as_str().unwrap().to_string();
    assert!(outside_fix["room_id"].is_null());
    assert_eq!(outside_fix["protected_by_fixture_name"], "Counter GFCI");

    // Reject GFCI cycle (gfci -> outside -> gfci) with 400
    let cycle_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/fixtures/{gfci_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Counter GFCI",
                        "fixture_type": "gfci_outlet",
                        "breaker_id": breaker_id,
                        "protected_by_fixture_id": outside_id,
                        "x": 150.0,
                        "y": 250.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cycle_resp.status(), StatusCode::BAD_REQUEST);

    // Reject linking fixture to planned breaker (400)
    let planned_link = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor1_id}/fixtures"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Bad Draft Link",
                        "fixture_type": "outlet",
                        "breaker_id": "planned-b",
                        "x": 250.0,
                        "y": 250.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(planned_link.status(), StatusCode::BAD_REQUEST);

    // Place panel_location pin linked to active Main Panel
    let panel_pin = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor1_id}/fixtures"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Main Panel Box",
                        "fixture_type": "panel_location",
                        "linked_panel_id": panel_id,
                        "x": 50.0,
                        "y": 50.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(panel_pin.status(), StatusCode::CREATED);
    let panel_pin_json = body_json(panel_pin).await;
    assert_eq!(panel_pin_json["linked_panel_name"], "Main Panel");

    // Translate L-Kitchen by (+40, +60) with translate_fixtures: true -> Counter GFCI moves to (190, 310)
    let move_room_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/rooms/{room_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "L-Kitchen",
                        "x": 140.0,
                        "y": 160.0,
                        "width": 200.0,
                        "height": 200.0,
                        "points": [
                            {"x": 140.0, "y": 160.0},
                            {"x": 340.0, "y": 160.0},
                            {"x": 340.0, "y": 260.0},
                            {"x": 240.0, "y": 260.0},
                            {"x": 240.0, "y": 360.0},
                            {"x": 140.0, "y": 360.0}
                        ],
                        "translate_fixtures": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(move_room_resp.status(), StatusCode::OK);

    let floor_detail = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/floors/{floor1_id}"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let moved_gfci = floor_detail["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == gfci_id)
        .unwrap();
    assert_eq!(moved_gfci["x"], 190.0);
    assert_eq!(moved_gfci["y"], 310.0);

    // Check unassigned_fixture_count on 1st Floor (Dining Outlet is unassigned; panel_location also has breaker_id NULL)
    let floors_after = body_json(
        app.oneshot(
            Request::builder()
                .uri("/api/floors")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(floors_after[1]["fixture_count"], 3);
    assert_eq!(floors_after[1]["unassigned_fixture_count"], 2);
}

#[tokio::test]
async fn floor_background_upload_validates_magic_bytes_and_cleans_orphans() {
    let temp_dir = std::env::temp_dir().join(format!("hbp-floor-bg-{}", uuid::Uuid::new_v4()));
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

    let floor = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/floors")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(json!({"name": "Basement"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let floor_id = floor["id"].as_str().unwrap().to_string();

    // Reject SVG masquerading as PNG
    let boundary = "----FloorBoundary";
    let svg_body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"plan.png\"\r\nContent-Type: image/png\r\n\r\n<svg></svg>\r\n--{boundary}--\r\n"
    );
    let bad = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/background"))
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
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // Accept real PNG magic bytes
    let mut png_bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    let mut multipart = Vec::new();
    multipart.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"floor.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    multipart.append(&mut png_bytes);
    multipart.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/background"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(multipart))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    let updated = body_json(ok).await;
    let bg_name = updated["background_image"].as_str().unwrap().to_string();
    assert!(uploads_dir.join(&bg_name).exists());

    // Delete floor -> cleans up orphaned background image
    let del = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/floors/{floor_id}"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del.status(), StatusCode::OK);
    assert!(!uploads_dir.join(&bg_name).exists());

    let _ = tokio::fs::remove_dir_all(&temp_dir).await;
}
