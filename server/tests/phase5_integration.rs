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
async fn bulldog_upgrade_drift_split_mwbc_bom_cutover_revert_and_backup() {
    let temp1 = std::env::temp_dir().join(format!("hbp-upg-1-{}", uuid::Uuid::new_v4()));
    let temp2 = std::env::temp_dir().join(format!("hbp-upg-2-{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir_all(temp1.join("uploads")).await.unwrap();
    tokio::fs::create_dir_all(temp2.join("uploads")).await.unwrap();

    let pool1 = db::init_memory_pool().await.unwrap();
    let app = build_router(AppState::with_rate_limit(
        pool1,
        test_config(temp1.clone()),
        100,
        Duration::from_secs(60),
    ));
    let cookie = setup_authed_cookie(&app).await;

    // 1. Create Bulldog split-bus panel + Garage Subpanel
    let bulldog = body_json(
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
                            "name": "Bulldog Split-Bus",
                            "panel_role": "main_service",
                            "bus_type": "split_bus",
                            "breaker_style": "pushmatic",
                            "column_layout": "odd_even",
                            "phase_layout": "split_columns",
                            "total_slots": 20,
                            "split_upper_slots": 8,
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
    let bulldog_id = bulldog["id"].as_str().unwrap().to_string();

    let subpanel = body_json(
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
                            "name": "Garage Subpanel",
                            "panel_role": "subpanel",
                            "bus_type": "main_lug",
                            "breaker_style": "toggle",
                            "column_layout": "odd_even",
                            "phase_layout": "alternating_rows",
                            "total_slots": 12
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let subpanel_id = subpanel["id"].as_str().unwrap().to_string();

    // Add lower_bus_main (1,2), Garage feeder (3,4), MWBC A (9), MWBC B (10)
    let lower_main = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{bulldog_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "upper",
                            "poles": 2,
                            "amperage": 60,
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
            .unwrap(),
    )
    .await;
    let lower_main_id = lower_main["id"].as_str().unwrap().to_string();

    let feeder = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{bulldog_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "upper",
                            "poles": 2,
                            "amperage": 100,
                            "device_role": "subpanel_feeder",
                            "target_panel_id": subpanel_id,
                            "label": "Garage Feeder",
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
            .unwrap(),
    )
    .await;
    let feeder_id = feeder["id"].as_str().unwrap().to_string();

    let mwbc_a = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{bulldog_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "lower",
                            "poles": 1,
                            "amperage": 20,
                            "handle_tie_group": "kit-mwbc",
                            "label": "Kitchen Plugs A",
                            "slots": [{"slot_number": 9, "half_slot": "A"}, {"slot_number": 9, "half_slot": "B"}]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let mwbc_a_id = mwbc_a["id"].as_str().unwrap().to_string();

    let mwbc_b = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{bulldog_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "lower",
                            "poles": 1,
                            "amperage": 20,
                            "handle_tie_group": "kit-mwbc",
                            "label": "Kitchen Plugs B",
                            "slots": [{"slot_number": 10, "half_slot": "A"}, {"slot_number": 10, "half_slot": "B"}]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let mwbc_b_id = mwbc_b["id"].as_str().unwrap().to_string();

    // Add accessory on Bulldog panel
    let src_acc = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{bulldog_id}/accessories"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "accessory_type": "energy_monitor",
                            "name": "Emporia Vue 2"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let src_acc_id = src_acc["id"].as_str().unwrap().to_string();

    // Floor + fixtures linked to mwbc_a (which we will SPLIT) + feeder + panel_location pin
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

    let fx1 = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor_id}/fixtures"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Counter Left",
                            "fixture_type": "gfci_outlet",
                            "breaker_id": mwbc_a_id,
                            "x": 100.0,
                            "y": 100.0
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let fx1_id = fx1["id"].as_str().unwrap().to_string();

    let fx2 = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor_id}/fixtures"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Counter Right",
                            "fixture_type": "gfci_outlet",
                            "breaker_id": mwbc_a_id,
                            "x": 200.0,
                            "y": 100.0
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let fx2_id = fx2["id"].as_str().unwrap().to_string();

    let panel_pin = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/floors/{floor_id}/fixtures"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Main Panel Location",
                            "fixture_type": "panel_location",
                            "linked_panel_id": bulldog_id,
                            "x": 40.0,
                            "y": 40.0
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let panel_pin_id = panel_pin["id"].as_str().unwrap().to_string();

    // 2. Create Upgrade Plan Option A (200A Main) + sibling Draft Option B
    let upg_a = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/upgrades")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Option A - Square D 200A",
                            "source_panel_id": bulldog_id,
                            "target_panel": {
                                "name": "Main 200A Square D",
                                "panel_role": "main_service",
                                "bus_type": "main_breaker",
                                "breaker_style": "toggle",
                                "column_layout": "odd_even",
                                "phase_layout": "alternating_rows",
                                "plug_on_neutral": true,
                                "total_slots": 40,
                                "main_amperage": 200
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
    let upg_a_id = upg_a["id"].as_str().unwrap().to_string();
    let target_panel_id = upg_a["target_panel"]["id"].as_str().unwrap().to_string();

    // Verify Bulldog lower_bus_main was auto-retired!
    let auto_retire = upg_a["mappings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["source_breaker_id"] == lower_main_id)
        .unwrap();
    assert_eq!(auto_retire["action"], "retire");

    // Sibling Option B
    let upg_b = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/upgrades")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "name": "Option B - Eaton 200A",
                            "source_panel_id": bulldog_id,
                            "target_panel": {
                                "name": "Eaton 200A",
                                "panel_role": "main_service",
                                "bus_type": "main_breaker",
                                "breaker_style": "toggle",
                                "column_layout": "odd_even",
                                "phase_layout": "alternating_rows",
                                "total_slots": 42,
                                "main_amperage": 200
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
    let upg_b_id = upg_b["id"].as_str().unwrap().to_string();

    // 3. Populate target breakers on target_panel_id:
    // - Target Feeder at 1,3
    // - Two 1-pole GFCI breakers on SAME LEG (slots 5 and 6 -> both L1!) for MWBC split to trigger both warnings!
    let tgt_feeder = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{target_panel_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 2,
                            "amperage": 100,
                            "device_role": "subpanel_feeder",
                            "label": "Garage Feeder",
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
            .unwrap(),
    )
    .await;
    let tgt_feeder_id = tgt_feeder["id"].as_str().unwrap().to_string();

    let tgt_k1 = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{target_panel_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 1,
                            "amperage": 20,
                            "protection_type": "gfci",
                            "label": "Kitchen Left GFCI",
                            "slots": [{"slot_number": 5, "half_slot": "A"}, {"slot_number": 5, "half_slot": "B"}]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let tgt_k1_id = tgt_k1["id"].as_str().unwrap().to_string();

    let tgt_k2 = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{target_panel_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "main",
                            "poles": 1,
                            "amperage": 20,
                            "protection_type": "gfci",
                            "label": "Kitchen Right GFCI",
                            "slots": [{"slot_number": 6, "half_slot": "A"}, {"slot_number": 6, "half_slot": "B"}]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let tgt_k2_id = tgt_k2["id"].as_str().unwrap().to_string();

    // Carry over Emporia Vue 2 accessory
    let carry_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{upg_a_id}/carry-over-accessory"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({ "source_accessory_id": src_acc_id, "target_breaker_id": null })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(carry_resp.status(), StatusCode::CREATED);

    // Map feeder -> tgt_feeder, mwbc_a -> SPLIT (tgt_k1, tgt_k2), mwbc_b -> tgt_k2
    let map_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{upg_a_id}/mappings"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "mappings": [
                            {"source_breaker_id": feeder_id, "target_breaker_id": tgt_feeder_id, "action": "move"},
                            {"source_breaker_id": mwbc_a_id, "target_breaker_id": tgt_k1_id, "action": "split"},
                            {"source_breaker_id": mwbc_a_id, "target_breaker_id": tgt_k2_id, "action": "split"},
                            {"source_breaker_id": mwbc_b_id, "target_breaker_id": tgt_k2_id, "action": "move"}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(map_resp.status(), StatusCode::OK);
    let upg_detail = body_json(map_resp).await;

    // Verify MWBC warnings (1P GFCI + same leg) & BOM carried-over accessory
    let warnings = upg_detail["warnings"].as_array().unwrap();
    assert!(warnings.iter().any(|w| w["code"] == "mwbc_1p_afci_gfci"));
    assert!(warnings.iter().any(|w| w["code"] == "mwbc_same_leg_swap"));
    assert_eq!(
        upg_detail["bom"]["carried_over_accessories"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // 4. Cutover must be BLOCKED (409) until split fixture overrides are set!
    let blocked_cutover = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{upg_a_id}/cutover"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked_cutover.status(), StatusCode::CONFLICT);

    // Assign fx1 -> tgt_k1, fx2 -> tgt_k2
    let ov_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{upg_a_id}/fixture-overrides"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "overrides": [
                            {"fixture_id": fx1_id, "target_breaker_id": tgt_k1_id},
                            {"fixture_id": fx2_id, "target_breaker_id": tgt_k2_id}
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ov_resp.status(), StatusCode::OK);

    // 5. Simulate drift: add a new live breaker to Bulldog source panel -> cutover blocked again!
    let drift_breaker = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/panels/{bulldog_id}/breakers"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::COOKIE, &cookie)
                    .header("x-requested-with", "fetch")
                    .body(Body::from(
                        json!({
                            "bus_section": "lower",
                            "poles": 1,
                            "amperage": 15,
                            "label": "Late Discovery",
                            "slots": [{"slot_number": 11, "half_slot": "A"}, {"slot_number": 11, "half_slot": "B"}]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let drift_id = drift_breaker["id"].as_str().unwrap().to_string();

    let drift_preview = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/upgrades/{upg_a_id}/cutover-preview"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(drift_preview["can_cutover"], false);

    // Retire the late discovery breaker so cutover is clean
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/upgrades/{upg_a_id}/mappings"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::from(
                    json!({
                        "mappings": [{"source_breaker_id": drift_id, "target_breaker_id": null, "action": "retire"}]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // 6. Execute Cutover!
    let cutover_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{upg_a_id}/cutover"))
                .header(header::COOKIE, &cookie)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cutover_resp.status(), StatusCode::OK);
    let after_cutover = body_json(cutover_resp).await;
    assert_eq!(after_cutover["status"], "completed");
    assert_eq!(after_cutover["target_panel"]["status"], "active");
    assert_eq!(after_cutover["source_panel"]["status"], "archived");

    // Verify fixtures remapped + panel_location pin remapped + subpanel fed_by updated + Option B cancelled
    let fl_after = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/floors/{floor_id}"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let fx1_after = fl_after["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == fx1_id)
        .unwrap();
    let fx2_after = fl_after["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == fx2_id)
        .unwrap();
    let pin_after = fl_after["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == panel_pin_id)
        .unwrap();
    assert_eq!(fx1_after["breaker_id"], tgt_k1_id);
    assert_eq!(fx2_after["breaker_id"], tgt_k2_id);
    assert_eq!(pin_after["linked_panel_id"], target_panel_id);

    let sub_after = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/panels/{subpanel_id}"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(sub_after["fed_by"]["panel_id"], target_panel_id);

    let upg_b_after = body_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/upgrades/{upg_b_id}"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(upg_b_after["status"], "cancelled");

    // 7. Export .zip backup with completed upgrade + archived/active/planned panels and restore into fresh DB!
    let export_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/backup/export?format=zip")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let zip_bytes = body_bytes(export_resp).await;

    let pool2 = db::init_memory_pool().await.unwrap();
    let app2 = build_router(AppState::with_rate_limit(
        pool2,
        test_config(temp2.clone()),
        100,
        Duration::from_secs(60),
    ));
    let cookie2 = setup_authed_cookie(&app2).await;
    let boundary = "----UpgBackupBoundary";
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
    assert_eq!(import_json["counts"]["upgrades"], 2);

    // 8. Revert Cutover on app2 and verify exact pre-cutover state restored!
    let revert_resp = app2
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/upgrades/{upg_a_id}/revert"))
                .header(header::COOKIE, &cookie2)
                .header("x-requested-with", "fetch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revert_resp.status(), StatusCode::OK);
    let reverted = body_json(revert_resp).await;
    assert_eq!(reverted["status"], "draft");
    assert_eq!(reverted["source_panel"]["status"], "active");
    assert_eq!(reverted["target_panel"]["status"], "planned");

    let fl_reverted = body_json(
        app2.clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/floors/{floor_id}"))
                    .header(header::COOKIE, &cookie2)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let fx1_rev = fl_reverted["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == fx1_id)
        .unwrap();
    let pin_rev = fl_reverted["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == panel_pin_id)
        .unwrap();
    assert_eq!(fx1_rev["breaker_id"], mwbc_a_id);
    assert_eq!(pin_rev["linked_panel_id"], bulldog_id);

    let sub_rev = body_json(
        app2.oneshot(
            Request::builder()
                .uri(format!("/api/panels/{subpanel_id}"))
                .header(header::COOKIE, &cookie2)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(sub_rev["fed_by"]["panel_id"], bulldog_id);

    let _ = tokio::fs::remove_dir_all(&temp1).await;
    let _ = tokio::fs::remove_dir_all(&temp2).await;
}
