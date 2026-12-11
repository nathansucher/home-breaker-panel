use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::panel::{AccessoryDto, AccessoryRow, UpsertAccessoryPayload};
use crate::routes::panels::fetch_panel_row;
use crate::routes::{normalize_opt, OkResponse};
use crate::AppState;

const VALID_ACCESSORY_TYPES: &[&str] = &[
    "surge_protector",
    "energy_monitor",
    "interlock_kit",
    "transfer_switch",
    "transformer",
    "grounding",
    "other",
];

const VALID_HEALTH_STATUSES: &[&str] = &["ok", "replace", "unknown"];

#[derive(Debug, FromRow)]
struct BreakerLabelRow {
    id: String,
    panel_id: String,
    label: String,
}

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(panel_id): Path<String>,
    Json(payload): Json<UpsertAccessoryPayload>,
) -> Result<(StatusCode, Json<AccessoryDto>), AppError> {
    let panel = fetch_panel_row(&state.pool, &panel_id).await?;
    if panel.status == "archived" {
        return Err(AppError::BadRequest(
            "Archived panels are read-only".to_string(),
        ));
    }

    validate_accessory_payload(&payload)?;
    let breaker_label =
        validate_breaker_belongs_to_panel(&state.pool, &panel.id, payload.breaker_id.as_deref())
            .await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let breaker_id = payload
        .breaker_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    sqlx::query(
        r#"
        INSERT INTO panel_accessories (
            id, panel_id, breaker_id, accessory_type, name, manufacturer,
            model_number, install_date, health_status, last_inspected_date,
            notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&panel.id)
    .bind(&breaker_id)
    .bind(&payload.accessory_type)
    .bind(payload.name.trim())
    .bind(payload.manufacturer.trim())
    .bind(payload.model_number.trim())
    .bind(normalize_opt(payload.install_date.as_deref()))
    .bind(&payload.health_status)
    .bind(normalize_opt(payload.last_inspected_date.as_deref()))
    .bind(&payload.notes)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, AccessoryRow>("SELECT * FROM panel_accessories WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;

    Ok((StatusCode::CREATED, Json(row_to_dto(row, breaker_label))))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertAccessoryPayload>,
) -> Result<Json<AccessoryDto>, AppError> {
    let existing = sqlx::query_as::<_, AccessoryRow>("SELECT * FROM panel_accessories WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Accessory '{id}' not found")))?;

    let panel = fetch_panel_row(&state.pool, &existing.panel_id).await?;
    if panel.status == "archived" {
        return Err(AppError::BadRequest(
            "Archived panels are read-only".to_string(),
        ));
    }

    validate_accessory_payload(&payload)?;
    let breaker_label =
        validate_breaker_belongs_to_panel(&state.pool, &panel.id, payload.breaker_id.as_deref())
            .await?;

    let now = Utc::now().to_rfc3339();
    let breaker_id = payload
        .breaker_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    sqlx::query(
        r#"
        UPDATE panel_accessories
        SET breaker_id = ?, accessory_type = ?, name = ?, manufacturer = ?,
            model_number = ?, install_date = ?, health_status = ?,
            last_inspected_date = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&breaker_id)
    .bind(&payload.accessory_type)
    .bind(payload.name.trim())
    .bind(payload.manufacturer.trim())
    .bind(payload.model_number.trim())
    .bind(normalize_opt(payload.install_date.as_deref()))
    .bind(&payload.health_status)
    .bind(normalize_opt(payload.last_inspected_date.as_deref()))
    .bind(&payload.notes)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, AccessoryRow>("SELECT * FROM panel_accessories WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;

    Ok(Json(row_to_dto(row, breaker_label)))
}

pub async fn delete(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let existing = sqlx::query_as::<_, AccessoryRow>("SELECT * FROM panel_accessories WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Accessory '{id}' not found")))?;

    let panel = fetch_panel_row(&state.pool, &existing.panel_id).await?;
    if panel.status == "archived" {
        return Err(AppError::BadRequest(
            "Archived panels are read-only".to_string(),
        ));
    }

    sqlx::query("DELETE FROM panel_accessories WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    Ok(Json(OkResponse { ok: true }))
}

fn validate_accessory_payload(payload: &UpsertAccessoryPayload) -> Result<(), AppError> {
    if payload.name.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Accessory name is required".to_string(),
        ));
    }
    validate_max_len(payload.name.trim(), MAX_NAME_LEN, "Accessory name")?;
    validate_max_len(payload.manufacturer.trim(), MAX_NAME_LEN, "Manufacturer")?;
    validate_max_len(payload.model_number.trim(), MAX_NAME_LEN, "Model number")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;
    if !VALID_ACCESSORY_TYPES.contains(&payload.accessory_type.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Invalid accessory_type '{}'",
            payload.accessory_type
        )));
    }
    if !VALID_HEALTH_STATUSES.contains(&payload.health_status.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Invalid health_status '{}'",
            payload.health_status
        )));
    }
    Ok(())
}

async fn validate_breaker_belongs_to_panel(
    pool: &SqlitePool,
    panel_id: &str,
    breaker_id: Option<&str>,
) -> Result<Option<String>, AppError> {
    let Some(bid) = breaker_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    let row = sqlx::query_as::<_, BreakerLabelRow>(
        "SELECT id, panel_id, label FROM breakers WHERE id = ?",
    )
    .bind(bid)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::BadRequest(format!("Breaker '{bid}' not found")))?;

    if row.panel_id != panel_id {
        return Err(AppError::BadRequest(
            "Linked breaker must belong to the same panel".to_string(),
        ));
    }
    let _ = row.id;
    Ok(Some(row.label))
}

fn row_to_dto(row: AccessoryRow, breaker_label: Option<String>) -> AccessoryDto {
    AccessoryDto {
        id: row.id,
        panel_id: row.panel_id,
        breaker_id: row.breaker_id,
        breaker_label,
        source_accessory_id: row.source_accessory_id,
        accessory_type: row.accessory_type,
        name: row.name,
        manufacturer: row.manufacturer,
        model_number: row.model_number,
        install_date: row.install_date,
        health_status: row.health_status,
        last_inspected_date: row.last_inspected_date,
        notes: row.notes,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}
