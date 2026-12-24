use std::collections::HashSet;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::{FromRow, SqliteConnection};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::accessory_catalog::outlet_expected_voltage;
use crate::domain::validation::{validate_finite_coord, validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::floor::{FixtureDto, FixtureRow, FloorRow, RoomRow, UpsertFixturePayload};
use crate::routes::floors::fetch_fixture_dto;
use crate::routes::rooms::{resolve_room_id, room_row_to_dto};
use crate::routes::{normalize_opt, OkResponse};
use crate::AppState;

const VALID_FIXTURE_TYPES: &[&str] = &[
    "outlet",
    "gfci_outlet",
    "dead_front_gfci",
    "outlet_240v",
    "light",
    "switch",
    "ceiling_fan",
    "appliance",
    "hvac",
    "smoke_co",
    "exterior",
    "ev_charger",
    "network",
    "panel_location",
    "junction_box",
    "other",
];

#[derive(Debug, FromRow)]
struct BreakerPanelStatusRow {
    status: String,
    device_role: String,
}

#[derive(Debug, FromRow)]
struct PanelStatusRow {
    status: String,
}

#[derive(Debug, FromRow)]
struct RoomFloorRow {
    floor_id: String,
}

#[derive(Debug, FromRow)]
struct GfciParentRow {
    protected_by_fixture_id: Option<String>,
}

#[derive(Debug, FromRow)]
struct CountRow {
    count: i64,
}

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(floor_id): Path<String>,
    Json(payload): Json<UpsertFixturePayload>,
) -> Result<(StatusCode, Json<FixtureDto>), AppError> {
    validate_fixture_basics(&payload)?;

    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query_as::<_, FloorRow>("SELECT * FROM floors WHERE id = ?")
        .bind(&floor_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Floor '{floor_id}' not found")))?;

    let breaker_id = normalize_opt(payload.breaker_id.as_deref());
    if let Some(ref bid) = breaker_id {
        validate_active_breaker(&mut tx, bid).await?;
    }

    let linked_panel_id = normalize_opt(payload.linked_panel_id.as_deref());
    if let Some(ref pid) = linked_panel_id {
        validate_active_panel(&mut tx, pid).await?;
    }

    let protected_by_id = normalize_opt(payload.protected_by_fixture_id.as_deref());
    if let Some(ref gfci_id) = protected_by_id {
        validate_gfci_chain(&mut tx, None, gfci_id).await?;
    }

    let explicit_room_id = normalize_opt(payload.room_id.as_deref());
    let room_id = match explicit_room_id {
        Some(rid) => {
            validate_room_belongs_to_floor(&mut tx, &rid, &floor_id).await?;
            Some(rid)
        }
        None if payload.auto_resolve_room.unwrap_or(true) => {
            let room_rows =
                sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE floor_id = ?")
                    .bind(&floor_id)
                    .fetch_all(&mut *tx)
                    .await?;
            let rooms: Vec<_> = room_rows.into_iter().map(room_row_to_dto).collect();
            resolve_room_id(&rooms, payload.x, payload.y)
        }
        None => None,
    };

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO fixtures (
            id, floor_id, room_id, breaker_id, protected_by_fixture_id, linked_panel_id,
            name, fixture_type, x, y, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&floor_id)
    .bind(&room_id)
    .bind(&breaker_id)
    .bind(&protected_by_id)
    .bind(&linked_panel_id)
    .bind(payload.name.trim())
    .bind(&payload.fixture_type)
    .bind(payload.x)
    .bind(payload.y)
    .bind(&payload.notes)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let dto = fetch_fixture_dto(&state.pool, &id).await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertFixturePayload>,
) -> Result<Json<FixtureDto>, AppError> {
    validate_fixture_basics(&payload)?;

    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing = sqlx::query_as::<_, FixtureRow>("SELECT * FROM fixtures WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Fixture '{id}' not found")))?;

    if payload.fixture_type != existing.fixture_type {
        let acc_count = sqlx::query_as::<_, CountRow>(
            "SELECT COUNT(*) AS count FROM outlet_accessories WHERE fixture_id = ?",
        )
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?;

        if acc_count.count > 0 {
            let next_voltage = outlet_expected_voltage(&payload.fixture_type);
            let prev_voltage = outlet_expected_voltage(&existing.fixture_type);
            if next_voltage.is_none() {
                return Err(AppError::BadRequest(
                    "Remove attached outlet accessories before changing this fixture to a non-outlet type".to_string(),
                ));
            }
            if next_voltage != prev_voltage {
                return Err(AppError::BadRequest(
                    "Remove attached outlet accessories before changing between 120V and 240V outlet types".to_string(),
                ));
            }
        }
    }

    let breaker_id = normalize_opt(payload.breaker_id.as_deref());
    if let Some(ref bid) = breaker_id {
        validate_active_breaker(&mut tx, bid).await?;
    }

    let linked_panel_id = normalize_opt(payload.linked_panel_id.as_deref());
    if let Some(ref pid) = linked_panel_id {
        validate_active_panel(&mut tx, pid).await?;
    }

    let protected_by_id = normalize_opt(payload.protected_by_fixture_id.as_deref());
    if let Some(ref gfci_id) = protected_by_id {
        validate_gfci_chain(&mut tx, Some(&id), gfci_id).await?;
    }

    let explicit_room_id = normalize_opt(payload.room_id.as_deref());
    let room_id = if payload.auto_resolve_room == Some(true) {
        let room_rows = sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE floor_id = ?")
            .bind(&existing.floor_id)
            .fetch_all(&mut *tx)
            .await?;
        let rooms: Vec<_> = room_rows.into_iter().map(room_row_to_dto).collect();
        resolve_room_id(&rooms, payload.x, payload.y)
    } else if let Some(rid) = explicit_room_id {
        validate_room_belongs_to_floor(&mut tx, &rid, &existing.floor_id).await?;
        Some(rid)
    } else {
        None
    };

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE fixtures
        SET room_id = ?, breaker_id = ?, protected_by_fixture_id = ?, linked_panel_id = ?,
            name = ?, fixture_type = ?, x = ?, y = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&room_id)
    .bind(&breaker_id)
    .bind(&protected_by_id)
    .bind(&linked_panel_id)
    .bind(payload.name.trim())
    .bind(&payload.fixture_type)
    .bind(payload.x)
    .bind(payload.y)
    .bind(&payload.notes)
    .bind(&now)
    .bind(&id)
    .execute(&mut *tx)
    .await?;

    if room_id != existing.room_id {
        sqlx::query("UPDATE assets SET room_id = ?, updated_at = ? WHERE fixture_id = ?")
            .bind(&room_id)
            .bind(&now)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE maintenance_tasks SET room_id = ?, updated_at = ? WHERE fixture_id = ?",
        )
        .bind(&room_id)
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    let dto = fetch_fixture_dto(&state.pool, &id).await?;
    Ok(Json(dto))
}

pub async fn delete(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let existing = sqlx::query_as::<_, FixtureRow>("SELECT * FROM fixtures WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?;

    if existing.is_none() {
        return Err(AppError::NotFound(format!("Fixture '{id}' not found")));
    }

    sqlx::query("DELETE FROM fixtures WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    Ok(Json(OkResponse { ok: true }))
}

fn validate_fixture_basics(payload: &UpsertFixturePayload) -> Result<(), AppError> {
    if payload.name.trim().is_empty() {
        return Err(AppError::BadRequest("Fixture name is required".to_string()));
    }
    validate_max_len(payload.name.trim(), MAX_NAME_LEN, "Fixture name")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;
    if !VALID_FIXTURE_TYPES.contains(&payload.fixture_type.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Invalid fixture_type '{}'",
            payload.fixture_type
        )));
    }
    validate_finite_coord(payload.x, "Fixture x")?;
    validate_finite_coord(payload.y, "Fixture y")?;
    Ok(())
}

async fn validate_active_breaker(
    conn: &mut SqliteConnection,
    breaker_id: &str,
) -> Result<(), AppError> {
    let row = sqlx::query_as::<_, BreakerPanelStatusRow>(
        r#"
        SELECT p.status, b.device_role
        FROM breakers b
        JOIN panels p ON p.id = b.panel_id
        WHERE b.id = ?
        "#,
    )
    .bind(breaker_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::BadRequest(format!("Breaker '{breaker_id}' not found")))?;

    if row.status != "active" {
        return Err(AppError::BadRequest(
            "Live fixtures can only be linked to breakers on active panels".to_string(),
        ));
    }
    if row.device_role == "blank" {
        return Err(AppError::BadRequest(
            "Fixtures cannot be linked to a blank filler plate".to_string(),
        ));
    }

    Ok(())
}

async fn validate_active_panel(conn: &mut SqliteConnection, panel_id: &str) -> Result<(), AppError> {
    let row = sqlx::query_as::<_, PanelStatusRow>("SELECT status FROM panels WHERE id = ?")
        .bind(panel_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("Panel '{panel_id}' not found")))?;

    if row.status != "active" {
        return Err(AppError::BadRequest(
            "Panel location pins can only link to active panels".to_string(),
        ));
    }
    Ok(())
}

async fn validate_room_belongs_to_floor(
    conn: &mut SqliteConnection,
    room_id: &str,
    floor_id: &str,
) -> Result<(), AppError> {
    let row = sqlx::query_as::<_, RoomFloorRow>("SELECT floor_id FROM rooms WHERE id = ?")
        .bind(room_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("Room '{room_id}' not found")))?;

    if row.floor_id != floor_id {
        return Err(AppError::BadRequest(
            "Assigned room must belong to the same floor".to_string(),
        ));
    }
    Ok(())
}

async fn validate_gfci_chain(
    conn: &mut SqliteConnection,
    self_id: Option<&str>,
    target_gfci_id: &str,
) -> Result<(), AppError> {
    if self_id == Some(target_gfci_id) {
        return Err(AppError::BadRequest(
            "A fixture cannot protect itself".to_string(),
        ));
    }

    let exists = sqlx::query_as::<_, GfciParentRow>(
        "SELECT protected_by_fixture_id FROM fixtures WHERE id = ?",
    )
    .bind(target_gfci_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| {
        AppError::BadRequest(format!(
            "Upstream GFCI fixture '{target_gfci_id}' not found"
        ))
    })?;

    let mut visited = HashSet::new();
    visited.insert(target_gfci_id.to_string());
    let mut curr = exists.protected_by_fixture_id;

    while let Some(next_id) = curr {
        if self_id == Some(next_id.as_str()) {
            return Err(AppError::BadRequest(
                "GFCI protection chain cycle detected".to_string(),
            ));
        }
        if !visited.insert(next_id.clone()) {
            return Err(AppError::BadRequest(
                "GFCI protection chain cycle detected".to_string(),
            ));
        }
        curr = sqlx::query_as::<_, GfciParentRow>(
            "SELECT protected_by_fixture_id FROM fixtures WHERE id = ?",
        )
        .bind(&next_id)
        .fetch_optional(&mut *conn)
        .await?
        .and_then(|r| r.protected_by_fixture_id);
    }

    Ok(())
}
