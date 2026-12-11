use std::path::PathBuf;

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

async fn api_json(
    app: &axum::Router,
    cookie: &str,
    method: Method,
    uri: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, cookie)
        .header("x-requested-with", "fetch");
    let body = if let Some(val) = payload {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        Body::from(val.to_string())
    } else {
        Body::empty()
    };
    let resp = app.clone().oneshot(builder.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let json = body_json(resp).await;
    (status, json)
}

fn multipart_backup_body(boundary: &str, filename: &str, content_type: &str, bytes: &[u8]) -> Vec<u8> {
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

async fn create_panel_and_breakers(
    app: &axum::Router,
    cookie: &str,
) -> (String, String, String, String) {
    let (status, panel) = api_json(
        app,
        cookie,
        Method::POST,
        "/api/panels",
        Some(json!({
            "name": "Main Panel",
            "bus_type": "main_breaker",
            "breaker_style": "toggle",
            "column_layout": "odd_even",
            "phase_layout": "alternating_rows",
            "total_slots": 20,
            "main_amperage": 200
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let panel_id = panel["id"].as_str().unwrap().to_string();

    let (status, b15) = api_json(
        app,
        cookie,
        Method::POST,
        &format!("/api/panels/{panel_id}/breakers"),
        Some(json!({
            "poles": 1,
            "amperage": 15,
            "circuit_voltage": "120V",
            "wire_gauge": "14 AWG",
            "label": "Bedroom Outlets",
            "slots": [
                { "slot_number": 1, "half_slot": "A" },
                { "slot_number": 1, "half_slot": "B" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let breaker_15_id = b15["id"].as_str().unwrap().to_string();

    let (status, b20) = api_json(
        app,
        cookie,
        Method::POST,
        &format!("/api/panels/{panel_id}/breakers"),
        Some(json!({
            "poles": 1,
            "amperage": 20,
            "circuit_voltage": "120V",
            "wire_gauge": "12 AWG",
            "label": "Office Outlets",
            "slots": [
                { "slot_number": 2, "half_slot": "A" },
                { "slot_number": 2, "half_slot": "B" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let breaker_20_id = b20["id"].as_str().unwrap().to_string();

    let (status, b240) = api_json(
        app,
        cookie,
        Method::POST,
        &format!("/api/panels/{panel_id}/breakers"),
        Some(json!({
            "poles": 2,
            "amperage": 30,
            "circuit_voltage": "240V",
            "wire_gauge": "10 AWG",
            "label": "Dryer",
            "slots": [
                { "slot_number": 5, "half_slot": "A" },
                { "slot_number": 5, "half_slot": "B" },
                { "slot_number": 7, "half_slot": "A" },
                { "slot_number": 7, "half_slot": "B" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let breaker_240_id = b240["id"].as_str().unwrap().to_string();

    (panel_id, breaker_15_id, breaker_20_id, breaker_240_id)
}

#[tokio::test]
async fn catalog_crud_validation_and_fixture_type_guards() {
    let tmp = std::env::temp_dir().join(format!("hbp-acc-crud-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));
    let cookie = setup_authed_cookie(&app).await;

    // 1. Catalog returns 120V and 240V items
    let (status, catalog) = api_json(
        &app,
        &cookie,
        Method::GET,
        "/api/outlet-accessory-catalog",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = catalog.as_array().unwrap();
    assert!(items.iter().any(|i| i["voltage"] == 120 && i["key"] == "space_heater"));
    assert!(items.iter().any(|i| i["voltage"] == 240 && i["key"] == "electric_dryer_240v"));

    let (panel_id, b15_id, _b20_id, b240_id) = create_panel_and_breakers(&app, &cookie).await;

    let (status, floor) = api_json(
        &app,
        &cookie,
        Method::POST,
        "/api/floors",
        Some(json!({ "name": "1st Floor" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let floor_id = floor["id"].as_str().unwrap().to_string();

    // Create 120V outlet, GFCI outlet, 240V outlet, and a light fixture
    let (s, out_120) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/floors/{floor_id}/fixtures"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "South Wall Outlet",
            "fixture_type": "outlet",
            "x": 100.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let out_120_id = out_120["id"].as_str().unwrap().to_string();

    let (s, gfci) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/floors/{floor_id}/fixtures"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "Bath GFCI",
            "fixture_type": "gfci_outlet",
            "x": 150.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let gfci_id = gfci["id"].as_str().unwrap().to_string();

    let (s, out_240) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/floors/{floor_id}/fixtures"),
        Some(json!({
            "breaker_id": b240_id,
            "name": "Dryer Receptacle",
            "fixture_type": "outlet_240v",
            "x": 200.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let out_240_id = out_240["id"].as_str().unwrap().to_string();

    let (s, light) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/floors/{floor_id}/fixtures"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "Hall Light",
            "fixture_type": "light",
            "x": 250.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let light_id = light["id"].as_str().unwrap().to_string();

    // 2. Add catalog items with default amps, overridden amps, quantity > 1, and custom item
    let (s, acc1) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{out_120_id}/accessories"),
        Some(json!({
            "catalog_key": "monitor",
            "quantity": 2
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(acc1["name"], "Computer Monitor");
    assert_eq!(acc1["amps"], 0.5);
    assert_eq!(acc1["quantity"], 2);
    assert_eq!(acc1["voltage"], 120);
    let acc1_id = acc1["id"].as_str().unwrap().to_string();

    let (s, acc2) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{out_120_id}/accessories"),
        Some(json!({
            "catalog_key": null,
            "name": "3D Printer",
            "category": "office",
            "amps": 3.5,
            "quantity": 1,
            "notes": "Peak bed warm-up"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(acc2["amps"], 3.5);
    let acc2_id = acc2["id"].as_str().unwrap().to_string();

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{gfci_id}/accessories"),
        Some(json!({
            "catalog_key": "cpap_machine",
            "amps": 1.0,
            "quantity": 1
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{out_240_id}/accessories"),
        Some(json!({
            "catalog_key": "electric_dryer_240v",
            "quantity": 1
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);

    // Check floor detail hydration: out_120 has 2 * 0.5 + 3.5 = 4.5A
    let (s, floor_detail) =
        api_json(&app, &cookie, Method::GET, &format!("/api/floors/{floor_id}"), None).await;
    assert_eq!(s, StatusCode::OK);
    let hydrated_120 = floor_detail["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == out_120_id)
        .unwrap();
    assert_eq!(hydrated_120["total_load_amps"], 4.5);
    assert_eq!(hydrated_120["accessories"].as_array().unwrap().len(), 2);

    // 3. Rejections: non-outlet fixture, voltage mismatch, bad key, bad amps/qty, empty name
    let (s, _) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{light_id}/accessories"),
        Some(json!({ "catalog_key": "floor_lamp_led", "quantity": 1 })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{out_120_id}/accessories"),
        Some(json!({ "catalog_key": "electric_dryer_240v", "quantity": 1 })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{out_240_id}/accessories"),
        Some(json!({ "catalog_key": "toaster", "quantity": 1 })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{out_120_id}/accessories"),
        Some(json!({ "catalog_key": "does_not_exist", "quantity": 1 })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    for bad_amps in [0.0, -1.0, 201.0] {
        let (s, _) = api_json(
            &app,
            &cookie,
            Method::POST,
            &format!("/api/fixtures/{out_120_id}/accessories"),
            Some(json!({ "name": "Bad", "amps": bad_amps, "quantity": 1 })),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }

    for bad_qty in [0, 100] {
        let (s, _) = api_json(
            &app,
            &cookie,
            Method::POST,
            &format!("/api/fixtures/{out_120_id}/accessories"),
            Some(json!({ "name": "Bad", "amps": 1.0, "quantity": bad_qty })),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{out_120_id}/accessories"),
        Some(json!({ "name": "   ", "amps": 1.0, "quantity": 1 })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // 4. Update and delete accessory, verify panel load updates
    let (s, updated) = api_json(
        &app,
        &cookie,
        Method::PUT,
        &format!("/api/outlet-accessories/{acc1_id}"),
        Some(json!({
            "catalog_key": "monitor",
            "amps": 0.75,
            "quantity": 3
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(updated["amps"], 0.75);
    assert_eq!(updated["quantity"], 3);

    // b15_id now has: (0.75 * 3) + 3.5 + 1.0 = 6.75A
    let (s, panel_detail) =
        api_json(&app, &cookie, Method::GET, &format!("/api/panels/{panel_id}"), None).await;
    assert_eq!(s, StatusCode::OK);
    let b15_dto = panel_detail["breakers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == b15_id)
        .unwrap();
    assert_eq!(b15_dto["estimated_load_amps"], 6.75);
    assert_eq!(b15_dto["outlet_accessory_count"], 3);

    // 5. Fixture type guard while accessories exist
    let (s, _) = api_json(
        &app,
        &cookie,
        Method::PUT,
        &format!("/api/fixtures/{out_120_id}"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "South Wall Outlet",
            "fixture_type": "light",
            "x": 100.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::PUT,
        &format!("/api/fixtures/{out_120_id}"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "South Wall Outlet",
            "fixture_type": "outlet_240v",
            "x": 100.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Same-voltage change (outlet -> gfci_outlet) IS allowed while accessories exist
    let (s, converted) = api_json(
        &app,
        &cookie,
        Method::PUT,
        &format!("/api/fixtures/{out_120_id}"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "South Wall GFCI",
            "fixture_type": "gfci_outlet",
            "x": 100.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(converted["accessories"].as_array().unwrap().len(), 2);

    // Delete both accessories from out_120, then converting to light succeeds
    assert_eq!(
        api_json(
            &app,
            &cookie,
            Method::DELETE,
            &format!("/api/outlet-accessories/{acc1_id}"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        api_json(
            &app,
            &cookie,
            Method::DELETE,
            &format!("/api/outlet-accessories/{acc2_id}"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );

    let (s, _) = api_json(
        &app,
        &cookie,
        Method::PUT,
        &format!("/api/fixtures/{out_120_id}"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "Converted Light",
            "fixture_type": "light",
            "x": 100.0,
            "y": 100.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // Enforce MAX_ACCESSORIES_PER_OUTLET (50)
    for idx in 0..50 {
        let (s, _) = api_json(
            &app,
            &cookie,
            Method::POST,
            &format!("/api/fixtures/{gfci_id}/accessories"),
            Some(json!({ "name": format!("Item {idx}"), "amps": 0.1, "quantity": 1 })),
        )
        .await;
        if idx < 49 {
            assert_eq!(s, StatusCode::CREATED);
        } else {
            // gfci already had 1 item (cpap), so the 50th new item (51st total) is rejected
            assert_eq!(s, StatusCode::BAD_REQUEST);
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn circuit_load_warnings_reassignment_cascade_search_and_backup() {
    let tmp = std::env::temp_dir().join(format!("hbp-acc-calc-{}", uuid::Uuid::new_v4()));
    let pool = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::new(pool, test_config(tmp.clone())));
    let cookie = setup_authed_cookie(&app).await;

    let (panel_id, b15_id, b20_id, _b240_id) = create_panel_and_breakers(&app, &cookie).await;

    let (s, floor) = api_json(
        &app,
        &cookie,
        Method::POST,
        "/api/floors",
        Some(json!({ "name": "Basement" })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let floor_id = floor["id"].as_str().unwrap().to_string();

    let (s, outlet) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/floors/{floor_id}/fixtures"),
        Some(json!({
            "breaker_id": b15_id,
            "name": "Desk Outlet",
            "fixture_type": "outlet",
            "x": 80.0,
            "y": 80.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let outlet_id = outlet["id"].as_str().unwrap().to_string();

    // Exact 80% on 15A breaker (12.0A) -> no load warning
    let (s, load_item) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{outlet_id}/accessories"),
        Some(json!({
            "name": "Continuous Load",
            "amps": 12.0,
            "quantity": 1
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let load_item_id = load_item["id"].as_str().unwrap().to_string();

    let (s, p_detail) =
        api_json(&app, &cookie, Method::GET, &format!("/api/panels/{panel_id}"), None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(!p_detail["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["code"] == "circuit_high_load" || w["code"] == "circuit_overload"));

    // >80% and <=100% (12.5A Space Heater) -> circuit_high_load
    let (s, _) = api_json(
        &app,
        &cookie,
        Method::PUT,
        &format!("/api/outlet-accessories/{load_item_id}"),
        Some(json!({
            "catalog_key": "space_heater",
            "quantity": 1
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (_, p_detail) =
        api_json(&app, &cookie, Method::GET, &format!("/api/panels/{panel_id}"), None).await;
    let warnings = p_detail["warnings"].as_array().unwrap();
    assert!(warnings
        .iter()
        .any(|w| w["code"] == "circuit_high_load" && w["breaker_id"] == b15_id));
    assert!(!warnings
        .iter()
        .any(|w| w["code"] == "circuit_overload" && w["breaker_id"] == b15_id));

    // >100% (add 3.5A = 16.0A on 15A breaker) -> circuit_overload only
    let (s, extra_item) = api_json(
        &app,
        &cookie,
        Method::POST,
        &format!("/api/fixtures/{outlet_id}/accessories"),
        Some(json!({
            "catalog_key": "desktop_pc",
            "quantity": 1
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let _extra_item_id = extra_item["id"].as_str().unwrap().to_string();

    let (_, p_detail) =
        api_json(&app, &cookie, Method::GET, &format!("/api/panels/{panel_id}"), None).await;
    let warnings = p_detail["warnings"].as_array().unwrap();
    assert!(warnings
        .iter()
        .any(|w| w["code"] == "circuit_overload" && w["breaker_id"] == b15_id));
    assert!(!warnings
        .iter()
        .any(|w| w["code"] == "circuit_high_load" && w["breaker_id"] == b15_id));

    // GET /api/breakers/{id}/loads breakdown
    let (s, loads_dto) = api_json(
        &app,
        &cookie,
        Method::GET,
        &format!("/api/breakers/{b15_id}/loads"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(loads_dto["estimated_load_amps"], 16.0);
    assert_eq!(loads_dto["outlet_accessory_count"], 2);
    assert_eq!(loads_dto["fixtures"].as_array().unwrap().len(), 1);
    assert_eq!(
        loads_dto["fixtures"][0]["accessories"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Search finds outlet by attached accessory name
    let (s, search_res) = api_json(
        &app,
        &cookie,
        Method::GET,
        "/api/search?q=space%20heater",
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(search_res["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["id"] == outlet_id));

    // Reassign outlet to 20A breaker (16.0A <= 80% of 20A) -> shifts load from b15 to b20
    let (s, reassigned) = api_json(
        &app,
        &cookie,
        Method::PUT,
        &format!("/api/fixtures/{outlet_id}"),
        Some(json!({
            "breaker_id": b20_id,
            "name": "Desk Outlet",
            "fixture_type": "outlet",
            "x": 80.0,
            "y": 80.0
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(reassigned["accessories"].as_array().unwrap().len(), 2);

    let (_, p_detail) =
        api_json(&app, &cookie, Method::GET, &format!("/api/panels/{panel_id}"), None).await;
    let b15_after = p_detail["breakers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == b15_id)
        .unwrap();
    let b20_after = p_detail["breakers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == b20_id)
        .unwrap();
    assert_eq!(b15_after["estimated_load_amps"], 0.0);
    assert_eq!(b20_after["estimated_load_amps"], 16.0);

    // Backup export JSON includes outlet_accessories and round-trips cleanly
    let export_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/backup/export?format=json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(export_resp.status(), StatusCode::OK);
    let backup_bytes = export_resp.into_body().collect().await.unwrap().to_bytes();
    let backup_doc: Value = serde_json::from_slice(&backup_bytes).unwrap();
    assert_eq!(backup_doc["outlet_accessories"].as_array().unwrap().len(), 2);

    // Invalid backup (voltage mismatch in outlet_accessories) is rejected
    let mut bad_doc = backup_doc.clone();
    bad_doc["outlet_accessories"][0]["voltage"] = json!(240);
    let boundary = "hbpaccbad";
    let bad_body = multipart_backup_body(
        boundary,
        "bad.json",
        "application/json",
        serde_json::to_vec(&bad_doc).unwrap().as_slice(),
    );
    let bad_resp = app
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
                .body(Body::from(bad_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

    // Legacy v1 JSON backup without outlet_accessories imports cleanly
    let mut legacy_doc = backup_doc.clone();
    legacy_doc.as_object_mut().unwrap().remove("outlet_accessories");
    let legacy_body = multipart_backup_body(
        "hbpacclegacy",
        "legacy.json",
        "application/json",
        serde_json::to_vec(&legacy_doc).unwrap().as_slice(),
    );
    let legacy_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .header(
                    header::CONTENT_TYPE,
                    "multipart/form-data; boundary=hbpacclegacy",
                )
                .body(Body::from(legacy_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(legacy_resp.status(), StatusCode::OK);
    let legacy_counts = body_json(legacy_resp).await;
    assert_eq!(legacy_counts["counts"]["outlet_accessories"], 0);

    // Full backup restore brings outlet_accessories back
    let full_body = multipart_backup_body(
        "hbpaccfull",
        "full.json",
        "application/json",
        &backup_bytes,
    );
    let full_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/backup/import")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .header(
                    header::CONTENT_TYPE,
                    "multipart/form-data; boundary=hbpaccfull",
                )
                .body(Body::from(full_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(full_resp.status(), StatusCode::OK);
    let full_counts = body_json(full_resp).await;
    assert_eq!(full_counts["counts"]["outlet_accessories"], 2);

    // Deleting the outlet fixture cascades and zeroes breaker load
    let (s, _) = api_json(
        &app,
        &cookie,
        Method::DELETE,
        &format!("/api/fixtures/{outlet_id}"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (_, p_detail) =
        api_json(&app, &cookie, Method::GET, &format!("/api/panels/{panel_id}"), None).await;
    let b20_zero = p_detail["breakers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == b20_id)
        .unwrap();
    assert_eq!(b20_zero["estimated_load_amps"], 0.0);
    assert_eq!(b20_zero["outlet_accessory_count"], 0);

    let _ = std::fs::remove_dir_all(&tmp);
}
