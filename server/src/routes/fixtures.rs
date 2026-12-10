use std::collections::HashSet;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::error::AppError;
use crate::models::floor::{FixtureDto, FixtureRow, RoomRow, UpsertFixturePayload};
use crate::routes::floors::{fetch_fixture_dto, fetch_floor_row};
use crate::routes::rooms::{resolve_room_id, room_row_to_dto};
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

#[derive(Serialize)]
pub struct OkResponse {
    pub ok: bool,
}

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(floor_id): Path<String>,
    Json(payload): Json<UpsertFixturePayload>,
) -> Result<(StatusCode, Json<FixtureDto>), AppError> {
    let _ = fetch_floor_row(&state.pool, &floor_id).await?;
    validate_fixture_basics(&payload)?;

    let breaker_id = normalize_opt(payload.breaker_id.as_deref());
    if let Some(ref bid) = breaker_id {
        validate_active_breaker(&state.pool, bid).await?;
    }

    let linked_panel_id = normalize_opt(payload.linked_panel_id.as_deref());
    if let Some(ref pid) = linked_panel_id {
        validate_active_panel(&state.pool, pid).await?;
    }

    let protected_by_id = normalize_opt(payload.protected_by_fixture_id.as_deref());
    if let Some(ref gfci_id) = protected_by_id {
        validate_gfci_chain(&state.pool, None, gfci_id).await?;
    }

    let explicit_room_id = normalize_opt(payload.room_id.as_deref());
    let room_id = match explicit_room_id {
        Some(rid) => {
            validate_room_belongs_to_floor(&state.pool, &rid, &floor_id).await?;
            Some(rid)
        }
        None if payload.auto_resolve_room.unwrap_or(true) => {
            let room_rows =
                sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE floor_id = ?")
                    .bind(&floor_id)
                    .fetch_all(&state.pool)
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
    .execute(&state.pool)
    .await?;

    let dto = fetch_fixture_dto(&state.pool, &id).await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertFixturePayload>,
) -> Result<Json<FixtureDto>, AppError> {
    let existing = sqlx::query_as::<_, FixtureRow>("SELECT * FROM fixtures WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Fixture '{id}' not found")))?;

    validate_fixture_basics(&payload)?;

    let breaker_id = normalize_opt(payload.breaker_id.as_deref());
    if let Some(ref bid) = breaker_id {
        validate_active_breaker(&state.pool, bid).await?;
    }

    let linked_panel_id = normalize_opt(payload.linked_panel_id.as_deref());
    if let Some(ref pid) = linked_panel_id {
        validate_active_panel(&state.pool, pid).await?;
    }

    let protected_by_id = normalize_opt(payload.protected_by_fixture_id.as_deref());
    if let Some(ref gfci_id) = protected_by_id {
        validate_gfci_chain(&state.pool, Some(&id), gfci_id).await?;
    }

    let explicit_room_id = normalize_opt(payload.room_id.as_deref());
    let room_id = if payload.auto_resolve_room == Some(true) {
        let room_rows = sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE floor_id = ?")
            .bind(&existing.floor_id)
            .fetch_all(&state.pool)
            .await?;
        let rooms: Vec<_> = room_rows.into_iter().map(room_row_to_dto).collect();
        resolve_room_id(&rooms, payload.x, payload.y)
    } else if let Some(rid) = explicit_room_id {
        validate_room_belongs_to_floor(&state.pool, &rid, &existing.floor_id).await?;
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
    .execute(&state.pool)
    .await?;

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
    if !VALID_FIXTURE_TYPES.contains(&payload.fixture_type.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Invalid fixture_type '{}'",
            payload.fixture_type
        )));
    }
    if !payload.x.is_finite() || !payload.y.is_finite() {
        return Err(AppError::BadRequest(
            "Fixture coordinates must be finite numbers".to_string(),
        ));
    }
    Ok(())
}

async fn validate_active_breaker(pool: &SqlitePool, breaker_id: &str) -> Result<(), AppError> {
    let row = sqlx::query_as::<_, BreakerPanelStatusRow>(
        r#"
        SELECT p.status
        FROM breakers b
        JOIN panels p ON p.id = b.panel_id
        WHERE b.id = ?
        "#,
    )
    .bind(breaker_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::BadRequest(format!("Breaker '{breaker_id}' not found")))?;

    if row.status != "active" {
        return Err(AppError::BadRequest(
            "Live fixtures can only be linked to breakers on active panels".to_string(),
        ));
    }

    Ok(())
}

async fn validate_active_panel(pool: &SqlitePool, panel_id: &str) -> Result<(), AppError> {
    let row = sqlx::query_as::<_, PanelStatusRow>("SELECT status FROM panels WHERE id = ?")
        .bind(panel_id)
        .fetch_optional(pool)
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
    pool: &SqlitePool,
    room_id: &str,
    floor_id: &str,
) -> Result<(), AppError> {
    let row = sqlx::query_as::<_, RoomFloorRow>("SELECT floor_id FROM rooms WHERE id = ?")
        .bind(room_id)
        .fetch_optional(pool)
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
    pool: &SqlitePool,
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
    .fetch_optional(pool)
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
        .fetch_optional(pool)
        .await?
        .and_then(|r| r.protected_by_fixture_id);
    }

    Ok(())
}

fn normalize_opt(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}
