use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::{FromRow, SqliteConnection};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::maintenance_schedule::validate_enum;
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::consumable::{
    AdjustConsumablePayload, ConsumableDto, ConsumableListQuery, ConsumableRow,
    UpsertConsumablePayload, VALID_CONSUMABLE_CATEGORIES,
};
use crate::routes::{normalize_opt, OkResponse};
use crate::AppState;

const CONSUMABLE_BY_ID_SQL: &str = r#"
SELECT
    c.id, c.name, c.category, c.part_spec, c.brand,
    c.quantity_on_hand, c.reorder_threshold, c.unit_cost_cents,
    c.purchase_url, c.asset_id, a.name AS asset_name,
    c.maintenance_task_id, mt.title AS maintenance_task_title,
    c.room_id, r.name AS room_name,
    c.last_restocked_at, c.notes, c.created_at, c.updated_at
FROM consumables c
LEFT JOIN assets a ON a.id = c.asset_id
LEFT JOIN maintenance_tasks mt ON mt.id = c.maintenance_task_id
LEFT JOIN rooms r ON r.id = c.room_id
WHERE c.id = ?
"#;

#[derive(Debug, FromRow)]
struct ExistsRow {
    #[allow(dead_code)]
    id: String,
}

#[derive(Debug, FromRow)]
struct QtyRow {
    quantity_on_hand: i64,
}

fn validate_optional_http_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    validate_max_len(trimmed, 500, "Purchase URL")?;
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| AppError::BadRequest("Purchase URL must be a valid http(s) URL".to_string()))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(AppError::BadRequest(
            "Purchase URL must use http:// or https://".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

async fn validate_consumable_payload(
    conn: &mut SqliteConnection,
    payload: &UpsertConsumablePayload,
) -> Result<(String, Option<String>, Option<String>, Option<String>), AppError> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Consumable name is required".to_string()));
    }
    validate_max_len(name, MAX_NAME_LEN, "Consumable name")?;
    validate_enum(&payload.category, VALID_CONSUMABLE_CATEGORIES, "category")?;
    validate_max_len(payload.part_spec.trim(), MAX_NAME_LEN, "Part spec")?;
    validate_max_len(payload.brand.trim(), MAX_NAME_LEN, "Brand")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;

    if !(0..=1_000_000).contains(&payload.quantity_on_hand) {
        return Err(AppError::BadRequest(
            "quantity_on_hand must be between 0 and 1,000,000".to_string(),
        ));
    }
    if !(0..=1_000_000).contains(&payload.reorder_threshold) {
        return Err(AppError::BadRequest(
            "reorder_threshold must be between 0 and 1,000,000".to_string(),
        ));
    }
    if let Some(cost) = payload.unit_cost_cents
        && !(0..=100_000_000).contains(&cost)
    {
        return Err(AppError::BadRequest(
            "unit_cost_cents must be non-negative".to_string(),
        ));
    }
    let purchase_url = validate_optional_http_url(&payload.purchase_url)?;

    let asset_id = normalize_opt(payload.asset_id.as_deref());
    if let Some(ref aid) = asset_id {
        let found = sqlx::query_as::<_, ExistsRow>("SELECT id FROM assets WHERE id = ?")
            .bind(aid)
            .fetch_optional(&mut *conn)
            .await?;
        if found.is_none() {
            return Err(AppError::BadRequest(format!("Asset '{aid}' not found")));
        }
    }

    let maintenance_task_id = normalize_opt(payload.maintenance_task_id.as_deref());
    if let Some(ref mid) = maintenance_task_id {
        let found =
            sqlx::query_as::<_, ExistsRow>("SELECT id FROM maintenance_tasks WHERE id = ?")
                .bind(mid)
                .fetch_optional(&mut *conn)
                .await?;
        if found.is_none() {
            return Err(AppError::BadRequest(format!(
                "Maintenance task '{mid}' not found"
            )));
        }
    }

    let room_id = normalize_opt(payload.room_id.as_deref());
    if let Some(ref rid) = room_id {
        let found = sqlx::query_as::<_, ExistsRow>("SELECT id FROM rooms WHERE id = ?")
            .bind(rid)
            .fetch_optional(&mut *conn)
            .await?;
        if found.is_none() {
            return Err(AppError::BadRequest(format!("Room '{rid}' not found")));
        }
    }

    Ok((purchase_url, asset_id, maintenance_task_id, room_id))
}

async fn fetch_consumable_conn(
    conn: &mut SqliteConnection,
    id: &str,
) -> Result<ConsumableDto, AppError> {
    let row = sqlx::query_as::<_, ConsumableRow>(CONSUMABLE_BY_ID_SQL)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Consumable '{id}' not found")))?;
    Ok(row.into())
}

pub async fn list_consumables(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<ConsumableListQuery>,
) -> Result<Json<Vec<ConsumableDto>>, AppError> {
    let category = normalize_opt(query.category.as_deref());
    if let Some(ref c) = category {
        validate_enum(c, VALID_CONSUMABLE_CATEGORIES, "category")?;
    }
    let low_stock_only = matches!(
        query.low_stock.as_deref(),
        Some("1") | Some("true") | Some("yes")
    );
    let asset_id = normalize_opt(query.asset_id.as_deref());
    let task_id = normalize_opt(query.maintenance_task_id.as_deref());

    let rows = sqlx::query_as::<_, ConsumableRow>(
        r#"
        SELECT
            c.id, c.name, c.category, c.part_spec, c.brand,
            c.quantity_on_hand, c.reorder_threshold, c.unit_cost_cents,
            c.purchase_url, c.asset_id, a.name AS asset_name,
            c.maintenance_task_id, mt.title AS maintenance_task_title,
            c.room_id, r.name AS room_name,
            c.last_restocked_at, c.notes, c.created_at, c.updated_at
        FROM consumables c
        LEFT JOIN assets a ON a.id = c.asset_id
        LEFT JOIN maintenance_tasks mt ON mt.id = c.maintenance_task_id
        LEFT JOIN rooms r ON r.id = c.room_id
        WHERE (?1 IS NULL OR c.category = ?1)
          AND (?2 = 0 OR c.quantity_on_hand <= c.reorder_threshold)
          AND (?3 IS NULL OR c.asset_id = ?3)
          AND (?4 IS NULL OR c.maintenance_task_id = ?4)
        ORDER BY (CASE WHEN c.quantity_on_hand <= c.reorder_threshold THEN 0 ELSE 1 END) ASC,
                 c.category ASC,
                 LOWER(c.name) ASC
        "#,
    )
    .bind(category)
    .bind(if low_stock_only { 1i64 } else { 0i64 })
    .bind(asset_id)
    .bind(task_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

pub async fn create_consumable(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<UpsertConsumablePayload>,
) -> Result<(StatusCode, Json<ConsumableDto>), AppError> {
    let mut conn = state.pool.acquire().await?;
    let (purchase_url, asset_id, maintenance_task_id, room_id) =
        validate_consumable_payload(&mut conn, &payload).await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let last_restocked_at = if payload.quantity_on_hand > 0 {
        Some(now.clone())
    } else {
        None
    };

    sqlx::query(
        r#"
        INSERT INTO consumables (
            id, name, category, part_spec, brand, quantity_on_hand, reorder_threshold,
            unit_cost_cents, purchase_url, asset_id, maintenance_task_id, room_id,
            last_restocked_at, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(payload.name.trim())
    .bind(&payload.category)
    .bind(payload.part_spec.trim())
    .bind(payload.brand.trim())
    .bind(payload.quantity_on_hand)
    .bind(payload.reorder_threshold)
    .bind(payload.unit_cost_cents)
    .bind(&purchase_url)
    .bind(asset_id)
    .bind(maintenance_task_id)
    .bind(room_id)
    .bind(last_restocked_at)
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&now)
    .execute(&mut *conn)
    .await?;

    Ok((StatusCode::CREATED, Json(fetch_consumable_conn(&mut conn, &id).await?)))
}

pub async fn update_consumable(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertConsumablePayload>,
) -> Result<Json<ConsumableDto>, AppError> {
    let mut conn = state.pool.acquire().await?;
    let existing =
        sqlx::query_as::<_, QtyRow>("SELECT quantity_on_hand FROM consumables WHERE id = ?")
            .bind(&id)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Consumable '{id}' not found")))?;

    let (purchase_url, asset_id, maintenance_task_id, room_id) =
        validate_consumable_payload(&mut conn, &payload).await?;
    let now = Utc::now().to_rfc3339();
    let restocked = payload.quantity_on_hand > existing.quantity_on_hand;

    sqlx::query(
        r#"
        UPDATE consumables
        SET name = ?, category = ?, part_spec = ?, brand = ?,
            quantity_on_hand = ?, reorder_threshold = ?, unit_cost_cents = ?,
            purchase_url = ?, asset_id = ?, maintenance_task_id = ?, room_id = ?,
            last_restocked_at = CASE WHEN ? = 1 THEN ? ELSE last_restocked_at END,
            notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.name.trim())
    .bind(&payload.category)
    .bind(payload.part_spec.trim())
    .bind(payload.brand.trim())
    .bind(payload.quantity_on_hand)
    .bind(payload.reorder_threshold)
    .bind(payload.unit_cost_cents)
    .bind(&purchase_url)
    .bind(asset_id)
    .bind(maintenance_task_id)
    .bind(room_id)
    .bind(if restocked { 1i64 } else { 0i64 })
    .bind(&now)
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&id)
    .execute(&mut *conn)
    .await?;

    Ok(Json(fetch_consumable_conn(&mut conn, &id).await?))
}

pub async fn adjust_consumable(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<AdjustConsumablePayload>,
) -> Result<Json<ConsumableDto>, AppError> {
    if payload.delta == 0 || !(-10_000..=10_000).contains(&payload.delta) {
        return Err(AppError::BadRequest(
            "delta must be non-zero and between -10000 and 10000".to_string(),
        ));
    }

    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing =
        sqlx::query_as::<_, QtyRow>("SELECT quantity_on_hand FROM consumables WHERE id = ?")
            .bind(&id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Consumable '{id}' not found")))?;

    let next_qty = existing
        .quantity_on_hand
        .checked_add(payload.delta)
        .ok_or_else(|| AppError::BadRequest("Quantity overflow".to_string()))?;
    if next_qty < 0 {
        return Err(AppError::BadRequest(
            "Quantity on hand cannot go below 0".to_string(),
        ));
    }
    if next_qty > 1_000_000 {
        return Err(AppError::BadRequest(
            "Quantity on hand cannot exceed 1,000,000".to_string(),
        ));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE consumables
        SET quantity_on_hand = ?,
            last_restocked_at = CASE WHEN ? > 0 THEN ? ELSE last_restocked_at END,
            updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(next_qty)
    .bind(payload.delta)
    .bind(&now)
    .bind(&now)
    .bind(&id)
    .execute(&mut *tx)
    .await?;

    let dto = fetch_consumable_conn(&mut tx, &id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

pub async fn delete_consumable(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let res = sqlx::query("DELETE FROM consumables WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Consumable '{id}' not found")));
    }
    Ok(Json(OkResponse { ok: true }))
}
