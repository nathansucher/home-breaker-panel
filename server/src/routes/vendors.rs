use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::maintenance_schedule::validate_enum;
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::vendor::{
    UpsertVendorPayload, VendorDto, VendorListQuery, VALID_VENDOR_TRADES,
};
use crate::routes::{normalize_opt, OkResponse};
use crate::AppState;

const VENDOR_BY_ID_SQL: &str = r#"
SELECT
    v.id, v.name, v.trade, v.phone, v.email, v.website,
    v.license_number, v.notes,
    (SELECT COUNT(*) FROM documents d WHERE d.vendor_id = v.id) AS document_count,
    v.created_at, v.updated_at
FROM vendors v
WHERE v.id = ?
"#;

fn validate_vendor(payload: &UpsertVendorPayload) -> Result<(), AppError> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Vendor name is required".to_string()));
    }
    validate_max_len(name, MAX_NAME_LEN, "Vendor name")?;
    validate_enum(&payload.trade, VALID_VENDOR_TRADES, "trade")?;
    validate_max_len(&payload.phone, MAX_NAME_LEN, "Phone")?;
    validate_max_len(&payload.email, MAX_NAME_LEN, "Email")?;
    validate_max_len(&payload.website, MAX_NAME_LEN, "Website")?;
    validate_max_len(&payload.license_number, MAX_NAME_LEN, "License number")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;
    Ok(())
}

pub async fn list_vendors(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<VendorListQuery>,
) -> Result<Json<Vec<VendorDto>>, AppError> {
    let trade = normalize_opt(query.trade.as_deref());
    if let Some(ref t) = trade {
        validate_enum(t, VALID_VENDOR_TRADES, "trade")?;
    }

    let items = sqlx::query_as::<_, VendorDto>(
        r#"
        SELECT
            v.id, v.name, v.trade, v.phone, v.email, v.website,
            v.license_number, v.notes,
            (SELECT COUNT(*) FROM documents d WHERE d.vendor_id = v.id) AS document_count,
            v.created_at, v.updated_at
        FROM vendors v
        WHERE (?1 IS NULL OR v.trade = ?1)
        ORDER BY v.name ASC
        "#,
    )
    .bind(trade)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(items))
}

pub async fn create_vendor(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<UpsertVendorPayload>,
) -> Result<(StatusCode, Json<VendorDto>), AppError> {
    validate_vendor(&payload)?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO vendors (
            id, name, trade, phone, email, website, license_number, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(payload.name.trim())
    .bind(&payload.trade)
    .bind(payload.phone.trim())
    .bind(payload.email.trim())
    .bind(payload.website.trim())
    .bind(payload.license_number.trim())
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let vendor = sqlx::query_as::<_, VendorDto>(VENDOR_BY_ID_SQL)
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok((StatusCode::CREATED, Json(vendor)))
}

pub async fn update_vendor(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<UpsertVendorPayload>,
) -> Result<Json<VendorDto>, AppError> {
    validate_vendor(&payload)?;
    let now = Utc::now().to_rfc3339();

    let res = sqlx::query(
        r#"
        UPDATE vendors
        SET name = ?, trade = ?, phone = ?, email = ?, website = ?,
            license_number = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.name.trim())
    .bind(&payload.trade)
    .bind(payload.phone.trim())
    .bind(payload.email.trim())
    .bind(payload.website.trim())
    .bind(payload.license_number.trim())
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Vendor '{id}' not found")));
    }

    let vendor = sqlx::query_as::<_, VendorDto>(VENDOR_BY_ID_SQL)
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(vendor))
}

pub async fn delete_vendor(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<OkResponse>, AppError> {
    let res = sqlx::query("DELETE FROM vendors WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Vendor '{id}' not found")));
    }
    Ok(Json(OkResponse { ok: true }))
}
