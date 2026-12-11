use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::FromRow;
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::accessory_catalog::{
    find_catalog_item, outlet_expected_voltage, round_amps, CatalogAccessoryItem,
    MAX_ACCESSORIES_PER_OUTLET, MAX_ACCESSORY_AMPS, MAX_ACCESSORY_QUANTITY, MIN_ACCESSORY_AMPS,
    OUTLET_ACCESSORY_CATALOG, VALID_ACCESSORY_CATEGORIES,
};
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::floor::{
    FixtureRow, OutletAccessoryDto, OutletAccessoryRow, UpsertOutletAccessoryPayload,
};
use crate::routes::{normalize_opt, OkResponse};
use crate::AppState;

#[derive(Debug, FromRow)]
struct CountRow {
    count: i64,
}

struct ResolvedAccessoryFields {
    catalog_key: Option<String>,
    name: String,
    category: String,
    amps: f64,
    voltage: i64,
    quantity: i64,
    notes: String,
}

pub fn outlet_accessory_row_to_dto(row: OutletAccessoryRow) -> OutletAccessoryDto {
    OutletAccessoryDto {
        id: row.id,
        fixture_id: row.fixture_id,
        catalog_key: row.catalog_key,
        name: row.name,
        category: row.category,
        amps: row.amps,
        voltage: row.voltage,
        quantity: row.quantity,
        notes: row.notes,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub async fn catalog(_session: AuthSession) -> Json<&'static [CatalogAccessoryItem]> {
    Json(OUTLET_ACCESSORY_CATALOG)
}

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(fixture_id): Path<String>,
    Json(payload): Json<UpsertOutletAccessoryPayload>,
) -> Result<(StatusCode, Json<OutletAccessoryDto>), AppError> {
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;

    let fixture = sqlx::query_as::<_, FixtureRow>("SELECT * FROM fixtures WHERE id = ?")
        .bind(&fixture_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Fixture '{fixture_id}' not found")))?;

    let expected_voltage = outlet_expected_voltage(&fixture.fixture_type).ok_or_else(|| {
        AppError::BadRequest(format!(
            "Accessories can only be attached to outlet fixtures (not '{}')",
            fixture.fixture_type
        ))
    })?;

    let existing_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM outlet_accessories WHERE fixture_id = ?",
    )
    .bind(&fixture_id)
    .fetch_one(&mut *tx)
    .await?;

    if existing_count.count >= MAX_ACCESSORIES_PER_OUTLET {
        return Err(AppError::BadRequest(format!(
            "An outlet can have at most {MAX_ACCESSORIES_PER_OUTLET} accessories"
        )));
    }

    let resolved = resolve_and_validate_payload(&payload, expected_voltage)?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO outlet_accessories (
            id, fixture_id, catalog_key, name, category, amps, voltage,
            quantity, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&fixture_id)
    .bind(&resolved.catalog_key)
    .bind(&resolved.name)
    .bind(&resolved.category)
    .bind(resolved.amps)
    .bind(resolved.voltage)
    .bind(resolved.quantity)
    .bind(&resolved.notes)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let created = sqlx::query_as::<_, OutletAccessoryRow>(
        "SELECT * FROM outlet_accessories WHERE id = ?",
    )
    .bind(&id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(outlet_accessory_row_to_dto(created))))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertOutletAccessoryPayload>,
) -> Result<Json<OutletAccessoryDto>, AppError> {
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;

    let existing = sqlx::query_as::<_, OutletAccessoryRow>(
        "SELECT * FROM outlet_accessories WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Outlet accessory '{id}' not found")))?;

    let fixture = sqlx::query_as::<_, FixtureRow>("SELECT * FROM fixtures WHERE id = ?")
        .bind(&existing.fixture_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| {
            AppError::NotFound(format!("Parent fixture '{}' not found", existing.fixture_id))
        })?;

    let expected_voltage = outlet_expected_voltage(&fixture.fixture_type).ok_or_else(|| {
        AppError::BadRequest(format!(
            "Accessories can only be attached to outlet fixtures (not '{}')",
            fixture.fixture_type
        ))
    })?;

    let resolved = resolve_and_validate_payload(&payload, expected_voltage)?;
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE outlet_accessories
        SET catalog_key = ?, name = ?, category = ?, amps = ?, voltage = ?,
            quantity = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&resolved.catalog_key)
    .bind(&resolved.name)
    .bind(&resolved.category)
    .bind(resolved.amps)
    .bind(resolved.voltage)
    .bind(resolved.quantity)
    .bind(&resolved.notes)
    .bind(&now)
    .bind(&id)
    .execute(&mut *tx)
    .await?;

    let updated = sqlx::query_as::<_, OutletAccessoryRow>(
        "SELECT * FROM outlet_accessories WHERE id = ?",
    )
    .bind(&id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(outlet_accessory_row_to_dto(updated)))
}

pub async fn delete(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let res = sqlx::query("DELETE FROM outlet_accessories WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Outlet accessory '{id}' not found"
        )));
    }

    Ok(Json(OkResponse { ok: true }))
}

fn resolve_and_validate_payload(
    payload: &UpsertOutletAccessoryPayload,
    expected_voltage: i64,
) -> Result<ResolvedAccessoryFields, AppError> {
    let catalog_key = normalize_opt(payload.catalog_key.as_deref());

    let (name, category, amps) = if let Some(ref key) = catalog_key {
        let item = find_catalog_item(key).ok_or_else(|| {
            AppError::BadRequest(format!("Unknown catalog accessory '{key}'"))
        })?;
        if item.voltage != expected_voltage {
            return Err(AppError::BadRequest(format!(
                "'{}' is a {}V accessory and cannot be attached to a {}V outlet",
                item.name, item.voltage, expected_voltage
            )));
        }
        let name = normalize_opt(payload.name.as_deref())
            .unwrap_or_else(|| item.name.to_string());
        let category = normalize_opt(payload.category.as_deref())
            .unwrap_or_else(|| item.category.to_string());
        let amps = payload.amps.unwrap_or(item.default_amps);
        (name, category, amps)
    } else {
        let name = normalize_opt(payload.name.as_deref()).ok_or_else(|| {
            AppError::BadRequest("Accessory name is required".to_string())
        })?;
        let category = normalize_opt(payload.category.as_deref())
            .unwrap_or_else(|| "other".to_string());
        let amps = payload.amps.ok_or_else(|| {
            AppError::BadRequest("Accessory amps draw is required".to_string())
        })?;
        (name, category, amps)
    };

    if let Some(v) = payload.voltage
        && v != expected_voltage
    {
        return Err(AppError::BadRequest(format!(
            "Accessory voltage ({v}V) does not match outlet voltage ({expected_voltage}V)"
        )));
    }

    validate_max_len(&name, MAX_NAME_LEN, "Accessory name")?;
    if !VALID_ACCESSORY_CATEGORIES.contains(&category.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Invalid accessory category '{category}'"
        )));
    }
    if !amps.is_finite() || !(MIN_ACCESSORY_AMPS..=MAX_ACCESSORY_AMPS).contains(&amps) {
        return Err(AppError::BadRequest(format!(
            "Accessory amps must be between {MIN_ACCESSORY_AMPS} and {MAX_ACCESSORY_AMPS}"
        )));
    }
    if !(1..=MAX_ACCESSORY_QUANTITY).contains(&payload.quantity) {
        return Err(AppError::BadRequest(format!(
            "Quantity must be between 1 and {MAX_ACCESSORY_QUANTITY}"
        )));
    }
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;

    Ok(ResolvedAccessoryFields {
        catalog_key,
        name,
        category,
        amps: round_amps(amps),
        voltage: expected_voltage,
        quantity: payload.quantity,
        notes: payload.notes.clone(),
    })
}
