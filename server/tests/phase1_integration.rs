use std::path::PathBuf;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::Row;
use tower::ServiceExt;

use home_breaker_panel::auth::seed_initial_user_if_configured;
use home_breaker_panel::config::{Config, CookieSecureMode};
use home_breaker_panel::{build_router, db, AppState};

fn test_config() -> Config {
    Config {
        host: "127.0.0.1".to_string(),
        port: 8080,
        data_dir: PathBuf::from("./data-test-unused"),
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

fn extract_cookie_pair(resp: &axum::response::Response) -> String {
    let raw = resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("expected Set-Cookie header")
        .to_str()
        .unwrap();
    raw.split(';').next().unwrap().to_string()
}

#[tokio::test]
async fn schema_creates_all_12_tables_and_enforces_constraints() {
    let pool = db::init_memory_pool().await.unwrap();

    // Verify foreign_keys = ON
    let fk_row = sqlx::query("PRAGMA foreign_keys").fetch_one(&pool).await.unwrap();
    let fk_enabled: i64 = fk_row.get(0);
    assert_eq!(fk_enabled, 1);

    // Verify all 12 tables exist
    let expected_tables = [
        "auth_user",
        "auth_sessions",
        "panels",
        "breakers",
        "breaker_slots",
        "panel_accessories",
        "floors",
        "rooms",
        "fixtures",
        "panel_upgrades",
        "upgrade_circuit_mappings",
        "upgrade_fixture_overrides",
    ];
    for table in expected_tables {
        let row = sqlx::query("SELECT name FROM sqlite_master WHERE type='table' AND name = ?")
            .bind(table)
            .fetch_optional(&pool)
            .await
            .unwrap();
        assert!(row.is_some(), "missing table {table}");
    }

    // auth_user single-row CHECK (id = 1)
    let bad_user = sqlx::query(
        "INSERT INTO auth_user (id, username, password_hash, created_at, updated_at) VALUES (2, 'u', 'h', 't', 't')",
    )
    .execute(&pool)
    .await;
    assert!(bad_user.is_err());

    // panels split_bus CHECK (reject sequential layout on split_bus)
    let bad_split_panel = sqlx::query(
        r#"
        INSERT INTO panels (id, name, bus_type, breaker_style, column_layout, phase_layout, total_slots, split_upper_slots, created_at, updated_at)
        VALUES ('p-bad', 'Old', 'split_bus', 'pushmatic', 'sequential', 'split_columns', 20, 8, 't', 't')
        "#,
    )
    .execute(&pool)
    .await;
    assert!(bad_split_panel.is_err());

    // Valid split_bus panel + breakers + breaker_slots UNIQUE constraint
    sqlx::query(
        r#"
        INSERT INTO panels (id, name, bus_type, breaker_style, column_layout, phase_layout, total_slots, split_upper_slots, created_at, updated_at)
        VALUES ('p1', 'Main Bulldog', 'split_bus', 'pushmatic', 'odd_even', 'split_columns', 20, 8, 't', 't')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO breakers (id, panel_id, bus_section, label, created_at, updated_at) VALUES ('b1', 'p1', 'lower', 'Kitchen', 't', 't')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO breakers (id, panel_id, bus_section, label, created_at, updated_at) VALUES ('b2', 'p1', 'lower', 'Office', 't', 't')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO breaker_slots (breaker_id, panel_id, slot_number, half_slot) VALUES ('b1', 'p1', 9, 'A')",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Colliding slot claim on same panel must fail
    let slot_collision = sqlx::query(
        "INSERT INTO breaker_slots (breaker_id, panel_id, slot_number, half_slot) VALUES ('b2', 'p1', 9, 'A')",
    )
    .execute(&pool)
    .await;
    assert!(slot_collision.is_err());

    // upgrade_circuit_mappings partial unique index for 'retire'
    sqlx::query(
        r#"
        INSERT INTO panels (id, name, status, bus_type, breaker_style, column_layout, phase_layout, total_slots, created_at, updated_at)
        VALUES ('p2', 'New 200A', 'planned', 'main_breaker', 'toggle', 'odd_even', 'alternating_rows', 40, 't', 't')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO panel_upgrades (id, name, source_panel_id, target_panel_id, created_at, updated_at) VALUES ('u1', '200A Swap', 'p1', 'p2', 't', 't')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO upgrade_circuit_mappings (id, upgrade_id, source_breaker_id, target_breaker_id, action, created_at) VALUES ('m1', 'u1', 'b1', NULL, 'retire', 't')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let dup_retire = sqlx::query(
        "INSERT INTO upgrade_circuit_mappings (id, upgrade_id, source_breaker_id, target_breaker_id, action, created_at) VALUES ('m2', 'u1', 'b1', NULL, 'retire', 't')",
    )
    .execute(&pool)
    .await;
    assert!(dup_retire.is_err());

    // fixtures self-protection CHECK
    sqlx::query(
        "INSERT INTO floors (id, name, created_at, updated_at) VALUES ('f1', '1st Floor', 't', 't')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let self_gfci = sqlx::query(
        "INSERT INTO fixtures (id, floor_id, protected_by_fixture_id, name, fixture_type, x, y, created_at, updated_at) VALUES ('fx1', 'f1', 'fx1', 'Bad GFCI', 'gfci_outlet', 10.0, 20.0, 't', 't')",
    )
    .execute(&pool)
    .await;
    assert!(self_gfci.is_err());
}

#[tokio::test]
async fn health_endpoint_is_unauthenticated() {
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config()));

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert_eq!(json["status"], "ok");
}

#[tokio::test]
async fn auth_lifecycle_csrf_and_session_invalidation() {
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool.clone(),
        test_config(),
        20,
        Duration::from_secs(60),
    ));

    // 1. Initial status: uninitialized
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let status = body_json(resp).await;
    assert_eq!(status["initialized"], false);
    assert_eq!(status["authenticated"], false);

    // 2. CSRF rejection without X-Requested-With or Origin
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "username": "nathan", "password": "correct-horse-battery" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // 3. Setup succeeds with X-Requested-With
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "nathan", "password": "correct-horse-battery" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    let cookie1 = extract_cookie_pair(&resp);

    // 4. Duplicate setup rejected with 409 Conflict
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "other", "password": "another-password-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // 5. Status shows authenticated with cookie1
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/status")
                .header(header::COOKIE, &cookie1)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = body_json(resp).await;
    assert_eq!(status["initialized"], true);
    assert_eq!(status["authenticated"], true);
    assert_eq!(status["username"], "nathan");

    // 6. Logout clears session
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/logout")
                .header(header::COOKIE, &cookie1)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/status")
                .header(header::COOKIE, &cookie1)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = body_json(resp).await;
    assert_eq!(status["authenticated"], false);

    // 7. Login with wrong password fails (401)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "nathan", "password": "wrong-password" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 8. Login twice -> create sessionA and sessionB
    let resp_a = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "nathan", "password": "correct-horse-battery" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_a.status(), StatusCode::OK);
    let session_a = extract_cookie_pair(&resp_a);

    let resp_b = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "nathan", "password": "correct-horse-battery", "remember_me": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_b.status(), StatusCode::OK);
    let session_b = extract_cookie_pair(&resp_b);

    // 9. Change password on sessionA -> rotates sessionA cookie, invalidates old sessionA and sessionB
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/password")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &session_a)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "current_password": "correct-horse-battery",
                        "new_password": "brand-new-password-456"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let rotated_session_a = extract_cookie_pair(&resp);
    assert_ne!(rotated_session_a, session_a);

    let old_status_a = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/status")
                    .header(header::COOKIE, &session_a)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(old_status_a["authenticated"], false);

    let status_a = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/status")
                    .header(header::COOKIE, &rotated_session_a)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status_a["authenticated"], true);

    let status_b = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/status")
                    .header(header::COOKIE, &session_b)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status_b["authenticated"], false);

    // 10. Login with new password succeeds
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "nathan", "password": "brand-new-password-456" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn login_rate_limiter_returns_429() {
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool,
        test_config(),
        3,
        Duration::from_secs(60),
    ));

    for _ in 0..3 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .header("x-forwarded-for", "10.0.0.50")
                    .body(Body::from(
                        json!({ "username": "nathan", "password": "wrong-password" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_ne!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    let blocked = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .header("x-forwarded-for", "10.0.0.50")
                .body(Body::from(
                    json!({ "username": "nathan", "password": "wrong-password" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn env_seeding_only_runs_when_auth_user_is_empty() {
    let pool = db::init_memory_pool().await.unwrap();
    let mut cfg = test_config();
    cfg.app_username = Some("admin".to_string());
    cfg.app_password = Some("initial-secret-123".to_string());

    let state = AppState::new(pool.clone(), cfg.clone());
    seed_initial_user_if_configured(&state.pool, &state.config, state.hash_semaphore.clone())
        .await
        .unwrap();

    // Verify login works with initial env password
    let app = build_router(state);
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "admin", "password": "initial-secret-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let cookie = extract_cookie_pair(&resp);

    // Change password via API
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/password")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "current_password": "initial-secret-123",
                        "new_password": "user-updated-secret-999"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Re-running seed on restart must NOT overwrite user-updated password
    let state2 = AppState::new(pool, cfg);
    seed_initial_user_if_configured(&state2.pool, &state2.config, state2.hash_semaphore.clone())
        .await
        .unwrap();

    let app2 = build_router(state2);
    let old_pw_resp = app2
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "admin", "password": "initial-secret-123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(old_pw_resp.status(), StatusCode::UNAUTHORIZED);

    let new_pw_resp = app2
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "username": "admin", "password": "user-updated-secret-999" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(new_pw_resp.status(), StatusCode::OK);
}
