use std::collections::{BTreeMap, HashMap};

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::auth::AuthSession;
use crate::domain::validation::escape_like;
use crate::error::AppError;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchPanelHit {
    pub id: String,
    pub name: String,
    pub location: String,
    pub manufacturer: String,
    pub bus_type: String,
    pub breaker_style: String,
}

#[derive(Debug, Clone, FromRow)]
struct SearchBreakerRow {
    id: String,
    panel_id: String,
    panel_name: String,
    label: String,
    amperage: Option<i64>,
    category: String,
    device_role: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchBreakerHit {
    pub id: String,
    pub panel_id: String,
    pub panel_name: String,
    pub label: String,
    pub amperage: Option<i64>,
    pub category: String,
    pub device_role: String,
    pub slots_summary: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchAccessoryHit {
    pub id: String,
    pub panel_id: String,
    pub panel_name: String,
    pub name: String,
    pub accessory_type: String,
    pub manufacturer: String,
    pub model_number: String,
    pub health_status: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchRoomHit {
    pub id: String,
    pub floor_id: String,
    pub floor_name: String,
    pub name: String,
}

#[derive(Debug, Clone, FromRow)]
struct SearchFixtureRow {
    id: String,
    floor_id: String,
    floor_name: String,
    room_name: Option<String>,
    breaker_id: Option<String>,
    panel_id: Option<String>,
    panel_name: Option<String>,
    breaker_label: Option<String>,
    name: String,
    fixture_type: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchFixtureHit {
    pub id: String,
    pub floor_id: String,
    pub floor_name: String,
    pub room_name: Option<String>,
    pub breaker_id: Option<String>,
    pub panel_id: Option<String>,
    pub panel_name: Option<String>,
    pub breaker_label: Option<String>,
    pub breaker_slots_summary: Option<String>,
    pub name: String,
    pub fixture_type: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchMaintenanceHit {
    pub id: String,
    pub title: String,
    pub category: String,
    pub status: String,
    pub next_due_date: Option<String>,
    pub room_name: Option<String>,
    pub panel_name: Option<String>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchProjectHit {
    pub id: String,
    pub title: String,
    pub category: String,
    pub status: String,
    pub priority: String,
    pub room_name: Option<String>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchAssetHit {
    pub id: String,
    pub name: String,
    pub category: String,
    pub status: String,
    pub manufacturer: String,
    pub model_number: String,
    pub room_name: Option<String>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchRoomSpecHit {
    pub id: String,
    pub room_id: String,
    pub room_name: String,
    pub spec_type: String,
    pub label: String,
    pub brand: String,
    pub color_name: String,
    pub color_hex: Option<String>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchDocumentHit {
    pub id: String,
    pub title: String,
    pub doc_type: String,
    pub original_filename: String,
    pub asset_name: Option<String>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchVendorHit {
    pub id: String,
    pub name: String,
    pub trade: String,
    pub phone: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchSystemPinHit {
    pub id: String,
    pub floor_id: String,
    pub floor_name: String,
    pub room_name: Option<String>,
    pub system_layer: String,
    pub pin_type: String,
    pub name: String,
    pub is_emergency_shutoff: bool,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SearchConsumableHit {
    pub id: String,
    pub name: String,
    pub category: String,
    pub part_spec: String,
    pub quantity_on_hand: i64,
    pub reorder_threshold: i64,
}

#[derive(Debug, Serialize)]
pub struct SearchResponse {
    pub panels: Vec<SearchPanelHit>,
    pub breakers: Vec<SearchBreakerHit>,
    pub accessories: Vec<SearchAccessoryHit>,
    pub rooms: Vec<SearchRoomHit>,
    pub fixtures: Vec<SearchFixtureHit>,
    pub maintenance_tasks: Vec<SearchMaintenanceHit>,
    pub projects: Vec<SearchProjectHit>,
    pub assets: Vec<SearchAssetHit>,
    pub room_specs: Vec<SearchRoomSpecHit>,
    pub documents: Vec<SearchDocumentHit>,
    pub vendors: Vec<SearchVendorHit>,
    pub system_pins: Vec<SearchSystemPinHit>,
    pub consumables: Vec<SearchConsumableHit>,
}

#[derive(Debug, FromRow)]
struct SlotRow {
    breaker_id: String,
    slot_number: i64,
    half_slot: String,
}

pub async fn search(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<SearchQuery>,
) -> Result<Json<SearchResponse>, AppError> {
    let trimmed = query.q.trim().to_lowercase();
    if trimmed.is_empty() {
        return Ok(Json(SearchResponse {
            panels: Vec::new(),
            breakers: Vec::new(),
            accessories: Vec::new(),
            rooms: Vec::new(),
            fixtures: Vec::new(),
            maintenance_tasks: Vec::new(),
            projects: Vec::new(),
            assets: Vec::new(),
            room_specs: Vec::new(),
            documents: Vec::new(),
            vendors: Vec::new(),
            system_pins: Vec::new(),
            consumables: Vec::new(),
        }));
    }
    if trimmed.len() > 200 {
        return Err(AppError::BadRequest(
            "Search query must be at most 200 characters".to_string(),
        ));
    }

    let escaped = escape_like(&trimmed);
    let pattern = format!("%{escaped}%");

    let panels = sqlx::query_as::<_, SearchPanelHit>(
        r#"
        SELECT id, name, location, manufacturer, bus_type, breaker_style
        FROM panels
        WHERE status = 'active'
          AND (
              LOWER(name) LIKE ? ESCAPE '\'
              OR LOWER(location) LIKE ? ESCAPE '\'
              OR LOWER(manufacturer) LIKE ? ESCAPE '\'
              OR LOWER(model_number) LIKE ? ESCAPE '\'
              OR LOWER(notes) LIKE ? ESCAPE '\'
          )
        ORDER BY sort_order ASC, name ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let breaker_rows = sqlx::query_as::<_, SearchBreakerRow>(
        r#"
        SELECT b.id, b.panel_id, p.name AS panel_name, b.label, b.amperage,
               b.category, b.device_role
        FROM breakers b
        JOIN panels p ON p.id = b.panel_id
        WHERE p.status = 'active'
          AND (
              LOWER(b.label) LIKE ? ESCAPE '\'
              OR LOWER(b.category) LIKE ? ESCAPE '\'
              OR LOWER(b.notes) LIKE ? ESCAPE '\'
              OR LOWER(COALESCE(b.wire_gauge, '')) LIKE ? ESCAPE '\'
              OR LOWER(COALESCE(b.handle_tie_group, '')) LIKE ? ESCAPE '\'
          )
        ORDER BY p.sort_order ASC, b.label ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let accessories = sqlx::query_as::<_, SearchAccessoryHit>(
        r#"
        SELECT a.id, a.panel_id, p.name AS panel_name, a.name, a.accessory_type,
               a.manufacturer, a.model_number, a.health_status
        FROM panel_accessories a
        JOIN panels p ON p.id = a.panel_id
        WHERE p.status = 'active'
          AND (
              LOWER(a.name) LIKE ? ESCAPE '\'
              OR LOWER(a.manufacturer) LIKE ? ESCAPE '\'
              OR LOWER(a.model_number) LIKE ? ESCAPE '\'
              OR LOWER(a.notes) LIKE ? ESCAPE '\'
          )
        ORDER BY a.name ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let rooms = sqlx::query_as::<_, SearchRoomHit>(
        r#"
        SELECT r.id, r.floor_id, f.name AS floor_name, r.name
        FROM rooms r
        JOIN floors f ON f.id = r.floor_id
        WHERE LOWER(r.name) LIKE ? ESCAPE '\' OR LOWER(r.notes) LIKE ? ESCAPE '\'
        ORDER BY f.level_order ASC, r.name ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let fixture_rows = sqlx::query_as::<_, SearchFixtureRow>(
        r#"
        SELECT fx.id, fx.floor_id, fl.name AS floor_name, r.name AS room_name,
               fx.breaker_id, b.panel_id, p.name AS panel_name, b.label AS breaker_label,
               fx.name, fx.fixture_type
        FROM fixtures fx
        JOIN floors fl ON fl.id = fx.floor_id
        LEFT JOIN rooms r ON r.id = fx.room_id
        LEFT JOIN breakers b ON b.id = fx.breaker_id
        LEFT JOIN panels p ON p.id = b.panel_id
        WHERE LOWER(fx.name) LIKE ? ESCAPE '\'
           OR LOWER(fx.fixture_type) LIKE ? ESCAPE '\'
           OR LOWER(fx.notes) LIKE ? ESCAPE '\'
           OR LOWER(COALESCE(r.name, '')) LIKE ? ESCAPE '\'
           OR EXISTS (
               SELECT 1 FROM outlet_accessories oa
               WHERE oa.fixture_id = fx.id
                 AND LOWER(oa.name) LIKE ? ESCAPE '\'
           )
        ORDER BY fl.level_order ASC, fx.name ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    // Build slot summaries only when there are breaker or fixture hits
    let slot_rows = if breaker_rows.is_empty() && fixture_rows.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as::<_, SlotRow>(
            "SELECT breaker_id, slot_number, half_slot FROM breaker_slots ORDER BY slot_number ASC, half_slot ASC",
        )
        .fetch_all(&state.pool)
        .await?
    };

    let mut slot_map: HashMap<String, BTreeMap<i64, Vec<String>>> = HashMap::new();
    for s in slot_rows {
        slot_map
            .entry(s.breaker_id)
            .or_default()
            .entry(s.slot_number)
            .or_default()
            .push(s.half_slot);
    }

    let format_slots = |bid: &str| -> String {
        slot_map
            .get(bid)
            .map(|m| {
                m.iter()
                    .map(|(num, halves)| {
                        if halves.len() >= 2 {
                            format!("{num}")
                        } else {
                            format!("{num}{}", halves.first().map(String::as_str).unwrap_or(""))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_default()
    };

    let breakers = breaker_rows
        .into_iter()
        .map(|b| {
            let slots_summary = format_slots(&b.id);
            SearchBreakerHit {
                id: b.id,
                panel_id: b.panel_id,
                panel_name: b.panel_name,
                label: b.label,
                amperage: b.amperage,
                category: b.category,
                device_role: b.device_role,
                slots_summary,
            }
        })
        .collect();

    let fixtures = fixture_rows
        .into_iter()
        .map(|f| {
            let breaker_slots_summary = f.breaker_id.as_deref().map(format_slots);
            SearchFixtureHit {
                id: f.id,
                floor_id: f.floor_id,
                floor_name: f.floor_name,
                room_name: f.room_name,
                breaker_id: f.breaker_id,
                panel_id: f.panel_id,
                panel_name: f.panel_name,
                breaker_label: f.breaker_label,
                breaker_slots_summary,
                name: f.name,
                fixture_type: f.fixture_type,
            }
        })
        .collect();

    let maintenance_tasks = sqlx::query_as::<_, SearchMaintenanceHit>(
        r#"
        SELECT t.id, t.title, t.category, t.status, t.next_due_date,
               r.name AS room_name, p.name AS panel_name
        FROM maintenance_tasks t
        LEFT JOIN rooms r ON r.id = t.room_id
        LEFT JOIN panels p ON p.id = t.panel_id
        WHERE LOWER(t.title) LIKE ? ESCAPE '\'
           OR LOWER(t.description) LIKE ? ESCAPE '\'
           OR LOWER(t.consumables_notes) LIKE ? ESCAPE '\'
           OR LOWER(t.category) LIKE ? ESCAPE '\'
        ORDER BY CASE WHEN t.next_due_date IS NULL THEN 1 ELSE 0 END ASC, t.next_due_date ASC, t.title ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let projects = sqlx::query_as::<_, SearchProjectHit>(
        r#"
        SELECT pr.id, pr.title, pr.category, pr.status, pr.priority,
               r.name AS room_name
        FROM projects pr
        LEFT JOIN rooms r ON r.id = pr.room_id
        WHERE LOWER(pr.title) LIKE ? ESCAPE '\'
           OR LOWER(pr.description) LIKE ? ESCAPE '\'
           OR LOWER(pr.contractor_name) LIKE ? ESCAPE '\'
           OR LOWER(pr.notes) LIKE ? ESCAPE '\'
           OR LOWER(pr.category) LIKE ? ESCAPE '\'
        ORDER BY pr.updated_at DESC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let home_assets = sqlx::query_as::<_, SearchAssetHit>(
        r#"
        SELECT a.id, a.name, a.category, a.status, a.manufacturer, a.model_number,
               r.name AS room_name
        FROM assets a
        LEFT JOIN rooms r ON r.id = a.room_id
        WHERE LOWER(a.name) LIKE ? ESCAPE '\'
           OR LOWER(a.manufacturer) LIKE ? ESCAPE '\'
           OR LOWER(a.model_number) LIKE ? ESCAPE '\'
           OR LOWER(a.serial_number) LIKE ? ESCAPE '\'
           OR LOWER(a.notes) LIKE ? ESCAPE '\'
        ORDER BY a.name ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let room_specs = sqlx::query_as::<_, SearchRoomSpecHit>(
        r#"
        SELECT rs.id, rs.room_id, r.name AS room_name, rs.spec_type,
               rs.label, rs.brand, rs.color_name, rs.color_hex
        FROM room_specs rs
        JOIN rooms r ON r.id = rs.room_id
        WHERE LOWER(rs.label) LIKE ? ESCAPE '\'
           OR LOWER(rs.brand) LIKE ? ESCAPE '\'
           OR LOWER(rs.color_name) LIKE ? ESCAPE '\'
           OR LOWER(rs.finish_or_sku) LIKE ? ESCAPE '\'
           OR LOWER(rs.notes) LIKE ? ESCAPE '\'
        ORDER BY r.name ASC, rs.label ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let documents = sqlx::query_as::<_, SearchDocumentHit>(
        r#"
        SELECT d.id, d.title, d.doc_type, d.original_filename,
               a.name AS asset_name
        FROM documents d
        LEFT JOIN assets a ON a.id = d.asset_id
        WHERE LOWER(d.title) LIKE ? ESCAPE '\'
           OR LOWER(d.original_filename) LIKE ? ESCAPE '\'
           OR LOWER(d.doc_type) LIKE ? ESCAPE '\'
           OR LOWER(d.notes) LIKE ? ESCAPE '\'
        ORDER BY d.created_at DESC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let vendors = sqlx::query_as::<_, SearchVendorHit>(
        r#"
        SELECT id, name, trade, phone
        FROM vendors
        WHERE LOWER(name) LIKE ? ESCAPE '\'
           OR LOWER(trade) LIKE ? ESCAPE '\'
           OR LOWER(email) LIKE ? ESCAPE '\'
           OR LOWER(phone) LIKE ? ESCAPE '\'
           OR LOWER(notes) LIKE ? ESCAPE '\'
        ORDER BY name ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let system_pins = sqlx::query_as::<_, SearchSystemPinHit>(
        r#"
        SELECT sp.id, sp.floor_id, fl.name AS floor_name, r.name AS room_name,
               sp.system_layer, sp.pin_type, sp.name, sp.is_emergency_shutoff
        FROM system_pins sp
        JOIN floors fl ON fl.id = sp.floor_id
        LEFT JOIN rooms r ON r.id = sp.room_id
        WHERE LOWER(sp.name) LIKE ? ESCAPE '\'
           OR LOWER(sp.pin_type) LIKE ? ESCAPE '\'
           OR LOWER(sp.system_layer) LIKE ? ESCAPE '\'
           OR LOWER(sp.notes) LIKE ? ESCAPE '\'
           OR LOWER(COALESCE(r.name, '')) LIKE ? ESCAPE '\'
        ORDER BY fl.level_order ASC, sp.name ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    let consumables = sqlx::query_as::<_, SearchConsumableHit>(
        r#"
        SELECT id, name, category, part_spec, quantity_on_hand, reorder_threshold
        FROM consumables
        WHERE LOWER(name) LIKE ? ESCAPE '\'
           OR LOWER(part_spec) LIKE ? ESCAPE '\'
           OR LOWER(brand) LIKE ? ESCAPE '\'
           OR LOWER(category) LIKE ? ESCAPE '\'
           OR LOWER(notes) LIKE ? ESCAPE '\'
        ORDER BY LOWER(name) ASC
        LIMIT 20
        "#,
    )
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(SearchResponse {
        panels,
        breakers,
        accessories,
        rooms,
        fixtures,
        maintenance_tasks,
        projects,
        assets: home_assets,
        room_specs,
        documents,
        vendors,
        system_pins,
        consumables,
    }))
}
