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

async fn body_bytes(resp: axum::response::Response) -> Vec<u8> {
    resp.into_body().collect().await.unwrap().to_bytes().to_vec()
}

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = body_bytes(resp).await;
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

fn multipart_file_body(boundary: &str, filename: &str, content_type: &str, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[tokio::test]
async fn global_search_finds_active_entities_and_excludes_planned_or_archived() {
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool.clone(),
        test_config(PathBuf::from("./data-unused")),
        50,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;

    // Active panel + breaker + accessory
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
                            "name": "Basement Bulldog",
                            "panel_role": "main_service",
                            "bus_type": "main_breaker",
                            "breaker_style": "pushmatic",
                            "column_layout": "odd_even",
                            "phase_layout": "split_columns",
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
                            "label": "Kitchen Fridge Circuit",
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

    let _acc = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/panels/{panel_id}/accessories"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "accessory_type": "surge_protector",
                        "name": "Kitchen Fridge Surge Guard"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // Floor + room + fixture
    let floor = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/floors")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(json!({"name": "1st Floor"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let floor_id = floor["id"].as_str().unwrap().to_string();

    let _room = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/rooms"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Kitchen",
                        "x": 0.0,
                        "y": 0.0,
                        "width": 300.0,
                        "height": 300.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    let _fx = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/fixtures"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Fridge Receptacle",
                        "fixture_type": "outlet",
                        "breaker_id": breaker_id,
                        "x": 100.0,
                        "y": 100.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // Insert planned & archived panels + breakers that also contain "Fridge" -> must NOT show up in /api/search
    sqlx::query(
        r#"
        INSERT INTO panels (id, name, status, bus_type, breaker_style, column_layout, phase_layout, total_slots, created_at, updated_at)
        VALUES ('p-plan', 'Planned Fridge Panel', 'planned', 'main_breaker', 'toggle', 'odd_even', 'alternating_rows', 40, 't', 't'),
               ('p-arch', 'Archived Fridge Panel', 'archived', 'main_breaker', 'toggle', 'odd_even', 'alternating_rows', 20, 't', 't')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        r#"
        INSERT INTO breakers (id, panel_id, bus_section, label, created_at, updated_at)
        VALUES ('b-plan', 'p-plan', 'main', 'Draft Fridge', 't', 't'),
               ('b-arch', 'p-arch', 'main', 'Old Fridge', 't', 't')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let search_res = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/search?q=fridge")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    assert_eq!(search_res["panels"].as_array().unwrap().len(), 0);
    assert_eq!(search_res["breakers"].as_array().unwrap().len(), 1);
    assert_eq!(
        search_res["breakers"][0]["label"],
        "Kitchen Fridge Circuit"
    );
    assert_eq!(search_res["accessories"].as_array().unwrap().len(), 1);
    assert_eq!(search_res["fixtures"].as_array().unwrap().len(), 1);

    let room_search = body_json(
        app.oneshot(
            Request::builder()
                .uri("/api/search?q=kitchen")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(room_search["rooms"].as_array().unwrap().len(), 1);
    assert_eq!(room_search["rooms"][0]["name"], "Kitchen");
}

#[tokio::test]
async fn zip_backup_export_and_atomic_import_roundtrip_and_rollback() {
    let temp1 = std::env::temp_dir().join(format!("hbp-bk-src-{}", uuid::Uuid::new_v4()));
    let temp2 = std::env::temp_dir().join(format!("hbp-bk-dst-{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir_all(temp1.join("uploads")).await.unwrap();
    tokio::fs::create_dir_all(temp2.join("uploads")).await.unwrap();

    // Source instance
    let pool1 = db::init_memory_pool().await.unwrap();
    let app1 = build_router(AppState::with_rate_limit(
        pool1,
        test_config(temp1.clone()),
        50,
        Duration::from_secs(60),
    ));
    let cookie1 = setup_authed_cookie(&app1).await;

    let panel = body_json(
        app1.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/panels")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie1)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Src Panel",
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

    let png_bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
    let boundary = "----BackupTestBoundary";
    let photo_body = multipart_file_body(boundary, "panel.png", "image/png", &png_bytes);
    let photo_resp = body_json(
        app1.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{panel_id}/photo"))
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .header(header::COOKIE, &cookie1)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(photo_body))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let photo_filename = photo_resp["photo_path"].as_str().unwrap().to_string();

    let floor = body_json(
        app1.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/floors")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie1)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(json!({"name": "Basement"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let floor_id = floor["id"].as_str().unwrap().to_string();

    let _room = app1
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/rooms"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie1)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "L-Basement",
                        "x": 0.0,
                        "y": 0.0,
                        "width": 200.0,
                        "height": 200.0,
                        "points": [
                            {"x": 0.0, "y": 0.0},
                            {"x": 200.0, "y": 0.0},
                            {"x": 200.0, "y": 100.0},
                            {"x": 100.0, "y": 100.0},
                            {"x": 100.0, "y": 200.0},
                            {"x": 0.0, "y": 200.0}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // GFCI + downstream outlet
    let gfci = body_json(
        app1.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor_id}/fixtures"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie1)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Wall GFCI",
                            "fixture_type": "gfci_outlet",
                            "x": 50.0,
                            "y": 50.0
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

    let _downstream = app1
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/floors/{floor_id}/fixtures"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie1)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "name": "Sump Outlet",
                        "fixture_type": "outlet",
                        "protected_by_fixture_id": gfci_id,
                        "x": 50.0,
                        "y": 150.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // Export .zip
    let export_resp = app1
        .oneshot(
            Request::builder()
                .uri("/api/backup/export?format=zip")
                .header(header::COOKIE, &cookie1)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(export_resp.status(), StatusCode::OK);
    let zip_bytes = body_bytes(export_resp).await;

    // Destination instance
    let pool2 = db::init_memory_pool().await.unwrap();
    let app2 = build_router(AppState::with_rate_limit(
        pool2,
        test_config(temp2.clone()),
        50,
        Duration::from_secs(60),
    ));
    let cookie2 = setup_authed_cookie(&app2).await;

    // Import .zip into fresh instance
    let import_body = multipart_file_body(boundary, "backup.zip", "application/zip", &zip_bytes);
    let import_resp = app2
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::COOKIE, &cookie2)
                .header("x-requested-with", "fetch")
                .body(Body::from(import_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(import_resp.status(), StatusCode::OK);
    let import_json = body_json(import_resp).await;
    assert_eq!(import_json["counts"]["panels"], 1);
    assert_eq!(import_json["counts"]["floors"], 1);
    assert_eq!(import_json["counts"]["rooms"], 1);
    assert_eq!(import_json["counts"]["fixtures"], 2);
    assert_eq!(import_json["counts"]["uploads_restored"], 1);

    // Verify restored image is served via /api/uploads/{filename}
    let img_resp = app2
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/uploads/{photo_filename}"))
                .header(header::COOKIE, &cookie2)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(img_resp.status(), StatusCode::OK);
    assert_eq!(body_bytes(img_resp).await, png_bytes);

    // Verify invalid schema_version fails (400) and rolls back cleanly leaving Src Panel intact
    let mut bad_zip_cur = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut bad_zip_cur);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zw.start_file("backup.json", opts).unwrap();
        zw.write_all(
            json!({
                "schema_version": 999,
                "exported_at": "t",
                "panels": [],
                "breakers": [],
                "breaker_slots": [],
                "panel_accessories": [],
                "floors": [],
                "rooms": [],
                "fixtures": []
            })
            .to_string()
            .as_bytes(),
        )
        .unwrap();
        zw.finish().unwrap();
    }
    let bad_import_body = multipart_file_body(
        boundary,
        "bad.zip",
        "application/zip",
        &bad_zip_cur.into_inner(),
    );
    let bad_import = app2
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::COOKIE, &cookie2)
                .header("x-requested-with", "fetch")
                .body(Body::from(bad_import_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_import.status(), StatusCode::BAD_REQUEST);

    // Confirm original panel is still intact after failed import
    let panels_after = body_json(
        app2.oneshot(
            Request::builder()
                .uri("/api/panels")
                .header(header::COOKIE, &cookie2)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(panels_after.as_array().unwrap().len(), 1);
    assert_eq!(panels_after[0]["name"], "Src Panel");

    let _ = tokio::fs::remove_dir_all(&temp1).await;
    let _ = tokio::fs::remove_dir_all(&temp2).await;
}
