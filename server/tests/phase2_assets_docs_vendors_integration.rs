use std::path::PathBuf;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use home_breaker_panel::config::{Config, CookieSecureMode};
use home_breaker_panel::{build_router, db, AppState};

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
    0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
    0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8,
    0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

const TINY_PDF: &[u8] = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n";

fn temp_data_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("home-ops-p2-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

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

fn multipart_file_body(
    boundary: &str,
    filename: &str,
    content_type: &str,
    data: &[u8],
    extra_fields: &[(&str, &str)],
) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, val) in extra_fields {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n"
            )
            .as_bytes(),
        );
    }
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
async fn phase2_assets_specs_docs_vendors_search_overview_and_backup() {
    let dir = temp_data_dir("main");
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool.clone(),
        test_config(dir.clone()),
        50,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;

    // Verify all 4 new tables exist
    for table in ["assets", "room_specs", "vendors", "documents"] {
        let row = sqlx::query("SELECT name FROM sqlite_master WHERE type='table' AND name = ?")
            .bind(table)
            .fetch_optional(&pool)
            .await
            .unwrap();
        assert!(row.is_some(), "missing table {table}");
    }

    // Create Floor + Room
    let floor = body_json(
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
    .await;
    let floor_id = floor["id"].as_str().unwrap();

    let room = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor_id}/rooms"))
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({ "name": "Utility Room", "x": 0, "y": 0, "width": 120, "height": 120 })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let room_id = room["id"].as_str().unwrap();

    // Create Asset omitting floor_id -> auto-filled from room_id; warranty expiring soon
    let asset = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/assets")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Rheem Water Heater",
                            "category": "plumbing",
                            "status": "active",
                            "manufacturer": "Rheem",
                            "model_number": "XE50T10",
                            "serial_number": "SN-998877",
                            "purchase_price_cents": 145000,
                            "warranty_expires_date": "2027-01-15",
                            "expected_lifespan_years": 12,
                            "room_id": room_id
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(asset["floor_id"], floor_id);
    let asset_id = asset["id"].as_str().unwrap();

    // Upload asset photo
    let b = "P2B";
    let photo_body = multipart_file_body(b, "heater.png", "image/png", TINY_PNG, &[]);
    let photo_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/assets/{asset_id}/photo"))
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
                .header("x-requested-with", "fetch")
                .body(Body::from(photo_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(photo_resp.status(), StatusCode::OK);
    let asset_with_photo = body_json(photo_resp).await;
    assert!(asset_with_photo["photo_path"]
        .as_str()
        .unwrap()
        .starts_with("asset-"));

    // Link a maintenance task to the asset
    let mtask = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/maintenance/tasks")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "title": "Flush Rheem Tank",
                            "category": "plumbing",
                            "schedule_type": "interval",
                            "interval_value": 1,
                            "interval_unit": "years",
                            "asset_id": asset_id
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(mtask["asset_name"], "Rheem Water Heater");

    // Create Room Spec with paint swatch
    let bad_hex = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/room-specs")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "room_id": room_id,
                        "spec_type": "paint",
                        "label": "Walls",
                        "color_hex": "not-a-hex"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_hex.status(), StatusCode::BAD_REQUEST);

    let spec = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/room-specs")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "room_id": room_id,
                            "spec_type": "paint",
                            "label": "Walls",
                            "brand": "Sherwin-Williams",
                            "color_name": "Agreeable Gray",
                            "color_hex": "#d1cbc1",
                            "finish_or_sku": "Eggshell SW 7029"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(spec["room_name"], "Utility Room");

    // Create Vendor
    let vendor = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/vendors")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Acme Plumbing Co",
                            "trade": "plumbing",
                            "phone": "555-0199"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let vendor_id = vendor["id"].as_str().unwrap();

    // Upload PDF Document linked to asset and vendor
    let doc_body = multipart_file_body(
        b,
        "rheem\"manual.pdf",
        "application/pdf",
        TINY_PDF,
        &[
            ("title", "Rheem Owner Manual"),
            ("doc_type", "manual"),
            ("asset_id", asset_id),
            ("vendor_id", vendor_id),
        ],
    );
    let doc_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
                .header("x-requested-with", "fetch")
                .body(Body::from(doc_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(doc_resp.status(), StatusCode::CREATED);
    let doc = body_json(doc_resp).await;
    let doc_id = doc["id"].as_str().unwrap();
    assert_eq!(doc["mime_type"], "application/pdf");
    assert_eq!(doc["asset_name"], "Rheem Water Heater");
    assert_eq!(doc["vendor_name"], "Acme Plumbing Co");

    // Download PDF and verify security headers
    let dl = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/documents/{doc_id}/download?inline=1"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dl.status(), StatusCode::OK);
    assert_eq!(dl.headers().get(header::CONTENT_TYPE).unwrap(), "application/pdf");
    assert_eq!(dl.headers().get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(
        dl.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(),
        "default-src 'none'; frame-ancestors 'none'"
    );
    let disp = dl
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(disp.starts_with("inline;"));
    assert!(!disp.contains("rheem\"manual"));

    // Overview expiring warranties alert
    let ov = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/overview?today=2026-12-23")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(ov["assets"]["active_count"], 1);
    assert_eq!(ov["assets"]["expiring_warranties"].as_array().unwrap().len(), 1);

    // Search hits across all 4 new domains
    for (q, key) in [
        ("xe50t10", "assets"),
        ("agreeable", "room_specs"),
        ("rheem owner", "documents"),
        ("acme plumbing", "vendors"),
    ] {
        let s = body_json(
            app.clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/api/search?q={}", q.replace(' ', "%20")))
                        .header(header::COOKIE, &cookie)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(s[key].as_array().unwrap().len(), 1, "expected 1 hit for {key}");
    }

    // Export ZIP backup & import into fresh instance (including PDF doc + asset photo)
    let zip_bytes = body_bytes(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/backup/export?format=zip")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let restore_dir = temp_data_dir("restore");
    let pool2 = db::init_memory_pool().await.unwrap();
    let app2 = build_router(AppState::with_rate_limit(
        pool2,
        test_config(restore_dir.clone()),
        50,
        Duration::from_secs(60),
    ));
    let cookie2 = setup_authed_cookie(&app2).await;

    let import_body = multipart_file_body(b, "backup.zip", "application/zip", &zip_bytes, &[]);
    let import_resp = app2
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie2)
                .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
                .header("x-requested-with", "fetch")
                .body(Body::from(import_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(import_resp.status(), StatusCode::OK);
    let counts = body_json(import_resp).await;
    assert_eq!(counts["counts"]["assets"], 1);
    assert_eq!(counts["counts"]["room_specs"], 1);
    assert_eq!(counts["counts"]["vendors"], 1);
    assert_eq!(counts["counts"]["documents"], 1);
    assert_eq!(counts["counts"]["uploads_restored"], 2);

    // Deleting the document removes the PDF file on disk
    let restored_file = doc["file_path"].as_str().unwrap();
    assert!(restore_dir.join("uploads").join(restored_file).exists());
    let del_doc = app2
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/documents/{doc_id}"))
                .header(header::COOKIE, &cookie2)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_doc.status(), StatusCode::OK);
    assert!(!restore_dir.join("uploads").join(restored_file).exists());

    // Cascade delete: deleting room deletes room_spec
    let del_room = app2
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/rooms/{room_id}"))
                .header(header::COOKIE, &cookie2)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_room.status(), StatusCode::OK);
    let specs_after = body_json(
        app2.clone()
            .oneshot(
                Request::builder()
                    .uri("/api/room-specs")
                    .header(header::COOKIE, &cookie2)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(specs_after.as_array().unwrap().len(), 0);

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&restore_dir);
}

#[tokio::test]
async fn phase2_adversarial_review_regressions() {
    let dir = temp_data_dir("adv-reg");
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool,
        test_config(dir.clone()),
        50,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;
    let b = "P2ADV";

    // 1. Multi-byte UTF-8 filename > 160 bytes must not panic, must preserve .pdf,
    //    and non-ASCII filename must still emit ASCII Content-Disposition.
    let long_utf8_name = format!("{}.pdf", "é".repeat(85));
    let doc_body = multipart_file_body(b, &long_utf8_name, "application/pdf", TINY_PDF, &[]);
    let doc_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
                .header("x-requested-with", "fetch")
                .body(Body::from(doc_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(doc_resp.status(), StatusCode::CREATED);
    let doc = body_json(doc_resp).await;
    let doc_id = doc["id"].as_str().unwrap();
    assert_eq!(doc["original_filename"], "document.pdf");
    assert_eq!(doc["title"], "document.pdf");

    // 2. Non-ASCII filename emits Content-Disposition; inline vs attachment CSP
    let resume_body = multipart_file_body(b, "résumé.pdf", "application/pdf", TINY_PDF, &[]);
    let resume_doc = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/documents")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
                    .header("x-requested-with", "fetch")
                    .body(Body::from(resume_body))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let resume_id = resume_doc["id"].as_str().unwrap();

    let att = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/documents/{resume_id}/download"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(att.status(), StatusCode::OK);
    let att_disp = att
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .expect("Content-Disposition must be present for non-ASCII filenames")
        .to_str()
        .unwrap();
    assert!(att_disp.starts_with("attachment;"));
    assert!(att_disp.ends_with(".pdf\""));
    assert!(att
        .headers()
        .get(header::CONTENT_SECURITY_POLICY)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("sandbox"));

    let inl = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/documents/{doc_id}/download?inline=1"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(inl.status(), StatusCode::OK);
    assert_eq!(
        inl.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(),
        "default-src 'none'; frame-ancestors 'none'"
    );

    // 3. Backup import rejects cross-floor asset and expected_lifespan_years > 200
    let bad_cross_floor = json!({
        "schema_version": 1,
        "exported_at": "2026-01-01T00:00:00Z",
        "panels": [],
        "breakers": [],
        "breaker_slots": [],
        "panel_accessories": [],
        "floors": [
            { "id": "f1", "name": "F1", "level_order": 0, "canvas_width": 800, "canvas_height": 600, "background_image": null, "background_opacity": 0.35, "created_at": "t", "updated_at": "t" },
            { "id": "f2", "name": "F2", "level_order": 1, "canvas_width": 800, "canvas_height": 600, "background_image": null, "background_opacity": 0.35, "created_at": "t", "updated_at": "t" }
        ],
        "rooms": [
            { "id": "r1", "floor_id": "f1", "name": "R1", "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0, "points_json": null, "color": "#334155", "notes": "", "created_at": "t", "updated_at": "t" }
        ],
        "fixtures": [],
        "assets": [
            {
                "id": "a1", "name": "Bad Asset", "category": "hvac", "status": "active",
                "manufacturer": "", "model_number": "", "serial_number": "",
                "purchase_date": null, "install_date": null, "purchase_price_cents": null,
                "warranty_expires_date": null, "expected_lifespan_years": 15,
                "photo_path": null, "floor_id": "f2", "room_id": "r1", "fixture_id": null,
                "panel_id": null, "notes": "", "created_at": "t", "updated_at": "t"
            }
        ]
    });
    let cf_body = multipart_file_body(
        b,
        "bad-cf.json",
        "application/json",
        bad_cross_floor.to_string().as_bytes(),
        &[],
    );
    let cf_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
                .header("x-requested-with", "fetch")
                .body(Body::from(cf_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cf_resp.status(), StatusCode::BAD_REQUEST);

    let bad_lifespan = json!({
        "schema_version": 1,
        "exported_at": "2026-01-01T00:00:00Z",
        "panels": [],
        "breakers": [],
        "breaker_slots": [],
        "panel_accessories": [],
        "floors": [],
        "rooms": [],
        "fixtures": [],
        "assets": [
            {
                "id": "a1", "name": "Old Asset", "category": "hvac", "status": "active",
                "manufacturer": "", "model_number": "", "serial_number": "",
                "purchase_date": null, "install_date": null, "purchase_price_cents": null,
                "warranty_expires_date": null, "expected_lifespan_years": 500,
                "photo_path": null, "floor_id": null, "room_id": null, "fixture_id": null,
                "panel_id": null, "notes": "", "created_at": "t", "updated_at": "t"
            }
        ]
    });
    let ls_body = multipart_file_body(
        b,
        "bad-ls.json",
        "application/json",
        bad_lifespan.to_string().as_bytes(),
        &[],
    );
    let ls_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={b}"))
                .header("x-requested-with", "fetch")
                .body(Body::from(ls_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ls_resp.status(), StatusCode::BAD_REQUEST);

    let _ = std::fs::remove_dir_all(&dir);
}
