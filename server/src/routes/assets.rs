use axum::extract::{Multipart, Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::{FromRow, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::maintenance_schedule::{validate_enum, validate_iso_date};
use crate::domain::upload_safety::{
    cleanup_upload_if_unreferenced, detect_image_magic, write_bytes_safely, MAX_UPLOAD_BYTES,
};
use crate::domain::validation::{validate_hex_color, validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::asset::{
    AssetDto, AssetListQuery, RoomSpecDto, RoomSpecListQuery, UpsertAssetPayload,
    UpsertRoomSpecPayload, VALID_ASSET_CATEGORIES, VALID_ASSET_STATUSES, VALID_SPEC_TYPES,
};
use crate::routes::{extract_multipart_file, normalize_opt, OkResponse};
use crate::AppState;

#[derive(Debug, FromRow)]
struct ExistsRow {
    #[allow(dead_code)]
    id: String,
}

#[derive(Debug, FromRow)]
struct PhotoRow {
    photo_path: Option<String>,
}

#[derive(Debug, FromRow)]
struct RoomFloorRow {
    floor_id: String,
}

#[derive(Debug, FromRow)]
struct FixtureRefRow {
    floor_id: String,
    room_id: Option<String>,
}

const ASSET_BY_ID_SQL: &str = r#"
SELECT
    a.id, a.name, a.category, a.status,
    a.manufacturer, a.model_number, a.serial_number,
    a.purchase_date, a.install_date, a.purchase_price_cents,
    a.warranty_expires_date, a.expected_lifespan_years, a.photo_path,
    a.floor_id, fl.name AS floor_name,
    a.room_id, r.name AS room_name,
    a.fixture_id, fx.name AS fixture_name,
    a.panel_id, p.name AS panel_name,
    a.notes,
    (SELECT COUNT(*) FROM documents d WHERE d.asset_id = a.id) AS document_count,
    (SELECT COUNT(*) FROM maintenance_tasks mt WHERE mt.asset_id = a.id) AS maintenance_count,
    a.created_at, a.updated_at
FROM assets a
LEFT JOIN floors fl ON fl.id = a.floor_id
LEFT JOIN rooms r ON r.id = a.room_id
LEFT JOIN fixtures fx ON fx.id = a.fixture_id
LEFT JOIN panels p ON p.id = a.panel_id
WHERE a.id = ?
"#;

const ROOM_SPEC_BY_ID_SQL: &str = r#"
SELECT
    rs.id, rs.room_id, r.name AS room_name,
    r.floor_id, fl.name AS floor_name,
    rs.spec_type, rs.label, rs.brand, rs.color_name,
    rs.color_hex, rs.finish_or_sku, rs.dimensions_or_qty,
    rs.notes, rs.created_at, rs.updated_at
FROM room_specs rs
JOIN rooms r ON r.id = rs.room_id
JOIN floors fl ON fl.id = r.floor_id
WHERE rs.id = ?
"#;

async fn ensure_ref(
    conn: &mut SqliteConnection,
    table: &str,
    id: &str,
    label: &str,
) -> Result<(), AppError> {
    let sql = match table {
        "floors" => "SELECT id FROM floors WHERE id = ?",
        "panels" => "SELECT id FROM panels WHERE id = ?",
        "rooms" => "SELECT id FROM rooms WHERE id = ?",
        _ => return Err(AppError::BadRequest("Invalid reference table".to_string())),
    };
    let found = sqlx::query_as::<_, ExistsRow>(sql)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    if found.is_none() {
        return Err(AppError::BadRequest(format!("{label} '{id}' not found")));
    }
    Ok(())
}

async fn validate_asset_payload(
    conn: &mut SqliteConnection,
    payload: &UpsertAssetPayload,
) -> Result<
    (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
    AppError,
> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Asset name is required".to_string()));
    }
    validate_max_len(name, MAX_NAME_LEN, "Asset name")?;
    validate_max_len(&payload.manufacturer, MAX_NAME_LEN, "Manufacturer")?;
    validate_max_len(&payload.model_number, MAX_NAME_LEN, "Model number")?;
    validate_max_len(&payload.serial_number, MAX_NAME_LEN, "Serial number")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;

    validate_enum(&payload.category, VALID_ASSET_CATEGORIES, "category")?;
    validate_enum(&payload.status, VALID_ASSET_STATUSES, "status")?;

    if let Some(price) = payload.purchase_price_cents
        && price < 0
    {
        return Err(AppError::BadRequest(
            "purchase_price_cents cannot be negative".to_string(),
        ));
    }
    if let Some(years) = payload.expected_lifespan_years
        && !(1..=200).contains(&years)
    {
        return Err(AppError::BadRequest(
            "expected_lifespan_years must be between 1 and 200".to_string(),
        ));
    }

    let purchase_date = normalize_opt(payload.purchase_date.as_deref());
    let install_date = normalize_opt(payload.install_date.as_deref());
    let warranty_date = normalize_opt(payload.warranty_expires_date.as_deref());
    if let Some(ref d) = purchase_date {
        validate_iso_date(d, "purchase_date")?;
    }
    if let Some(ref d) = install_date {
        validate_iso_date(d, "install_date")?;
    }
    if let Some(ref d) = warranty_date {
        validate_iso_date(d, "warranty_expires_date")?;
    }

    let mut floor_id = normalize_opt(payload.floor_id.as_deref());
    let mut room_id = normalize_opt(payload.room_id.as_deref());
    let fixture_id = normalize_opt(payload.fixture_id.as_deref());
    let panel_id = normalize_opt(payload.panel_id.as_deref());

    if let Some(ref fid) = floor_id {
        ensure_ref(conn, "floors", fid, "Floor").await?;
    }
    if let Some(ref rid) = room_id {
        let room = sqlx::query_as::<_, RoomFloorRow>("SELECT floor_id FROM rooms WHERE id = ?")
            .bind(rid)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or_else(|| AppError::BadRequest(format!("Room '{rid}' not found")))?;
        if let Some(ref fid) = floor_id {
            if fid != &room.floor_id {
                return Err(AppError::BadRequest(
                    "Selected room does not belong to the selected floor".to_string(),
                ));
            }
        } else {
            floor_id = Some(room.floor_id);
        }
    }
    if let Some(ref fxid) = fixture_id {
        let fx = sqlx::query_as::<_, FixtureRefRow>(
            "SELECT floor_id, room_id FROM fixtures WHERE id = ?",
        )
        .bind(fxid)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("Fixture '{fxid}' not found")))?;
        if let Some(ref fid) = floor_id {
            if fid != &fx.floor_id {
                return Err(AppError::BadRequest(
                    "Selected fixture does not belong to the selected floor".to_string(),
                ));
            }
        } else {
            floor_id = Some(fx.floor_id);
        }
        if let Some(fx_rid) = fx.room_id {
            if let Some(ref rid) = room_id {
                if rid != &fx_rid {
                    return Err(AppError::BadRequest(
                        "Selected fixture does not belong to the selected room".to_string(),
                    ));
                }
            } else {
                room_id = Some(fx_rid);
            }
        }
    }
    if let Some(ref pid) = panel_id {
        ensure_ref(conn, "panels", pid, "Panel").await?;
    }

    Ok((
        purchase_date,
        install_date,
        warranty_date,
        floor_id,
        room_id,
        fixture_id,
        panel_id,
    ))
}

async fn fetch_asset_conn(conn: &mut SqliteConnection, id: &str) -> Result<AssetDto, AppError> {
    sqlx::query_as::<_, AssetDto>(ASSET_BY_ID_SQL)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Asset '{id}' not found")))
}

pub async fn fetch_asset(pool: &SqlitePool, id: &str) -> Result<AssetDto, AppError> {
    let mut conn = pool.acquire().await?;
    fetch_asset_conn(&mut conn, id).await
}

pub async fn list_assets(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<AssetListQuery>,
) -> Result<Json<Vec<AssetDto>>, AppError> {
    let category = normalize_opt(query.category.as_deref());
    if let Some(ref c) = category {
        validate_enum(c, VALID_ASSET_CATEGORIES, "category")?;
    }
    let status = normalize_opt(query.status.as_deref());
    if let Some(ref s) = status {
        validate_enum(s, VALID_ASSET_STATUSES, "status")?;
    }
    let room_id = normalize_opt(query.room_id.as_deref());
    let panel_id = normalize_opt(query.panel_id.as_deref());

    let items = sqlx::query_as::<_, AssetDto>(
        r#"
        SELECT
            a.id, a.name, a.category, a.status,
            a.manufacturer, a.model_number, a.serial_number,
            a.purchase_date, a.install_date, a.purchase_price_cents,
            a.warranty_expires_date, a.expected_lifespan_years, a.photo_path,
            a.floor_id, fl.name AS floor_name,
            a.room_id, r.name AS room_name,
            a.fixture_id, fx.name AS fixture_name,
            a.panel_id, p.name AS panel_name,
            a.notes,
            (SELECT COUNT(*) FROM documents d WHERE d.asset_id = a.id) AS document_count,
            (SELECT COUNT(*) FROM maintenance_tasks mt WHERE mt.asset_id = a.id) AS maintenance_count,
            a.created_at, a.updated_at
        FROM assets a
        LEFT JOIN floors fl ON fl.id = a.floor_id
        LEFT JOIN rooms r ON r.id = a.room_id
        LEFT JOIN fixtures fx ON fx.id = a.fixture_id
        LEFT JOIN panels p ON p.id = a.panel_id
        WHERE (?1 IS NULL OR a.category = ?1)
          AND (?2 IS NULL OR a.status = ?2)
          AND (?3 IS NULL OR a.room_id = ?3)
          AND (?4 IS NULL OR a.panel_id = ?4)
        ORDER BY CASE a.status WHEN 'needs_repair' THEN 0 WHEN 'active' THEN 1 ELSE 2 END ASC,
                 a.name ASC
        "#,
    )
    .bind(category)
    .bind(status)
    .bind(room_id)
    .bind(panel_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(items))
}

pub async fn get_asset(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<AssetDto>, AppError> {
    let asset = fetch_asset(&state.pool, &id).await?;
    Ok(Json(asset))
}

pub async fn create_asset(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<UpsertAssetPayload>,
) -> Result<(StatusCode, Json<AssetDto>), AppError> {
    let mut conn = state.pool.acquire().await?;
    let (purchase_date, install_date, warranty_date, floor_id, room_id, fixture_id, panel_id) =
        validate_asset_payload(&mut conn, &payload).await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO assets (
            id, name, category, status, manufacturer, model_number, serial_number,
            purchase_date, install_date, purchase_price_cents, warranty_expires_date,
            expected_lifespan_years, photo_path, floor_id, room_id, fixture_id,
            panel_id, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(payload.name.trim())
    .bind(&payload.category)
    .bind(&payload.status)
    .bind(payload.manufacturer.trim())
    .bind(payload.model_number.trim())
    .bind(payload.serial_number.trim())
    .bind(purchase_date)
    .bind(install_date)
    .bind(payload.purchase_price_cents)
    .bind(warranty_date)
    .bind(payload.expected_lifespan_years)
    .bind(floor_id)
    .bind(room_id)
    .bind(fixture_id)
    .bind(panel_id)
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&now)
    .execute(&mut *conn)
    .await?;

    let asset = fetch_asset_conn(&mut conn, &id).await?;
    Ok((StatusCode::CREATED, Json(asset)))
}

pub async fn update_asset(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<UpsertAssetPayload>,
) -> Result<Json<AssetDto>, AppError> {
    let mut conn = state.pool.acquire().await?;
    let _existing = fetch_asset_conn(&mut conn, &id).await?;
    let (purchase_date, install_date, warranty_date, floor_id, room_id, fixture_id, panel_id) =
        validate_asset_payload(&mut conn, &payload).await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE assets
        SET name = ?, category = ?, status = ?, manufacturer = ?, model_number = ?,
            serial_number = ?, purchase_date = ?, install_date = ?, purchase_price_cents = ?,
            warranty_expires_date = ?, expected_lifespan_years = ?, floor_id = ?,
            room_id = ?, fixture_id = ?, panel_id = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.name.trim())
    .bind(&payload.category)
    .bind(&payload.status)
    .bind(payload.manufacturer.trim())
    .bind(payload.model_number.trim())
    .bind(payload.serial_number.trim())
    .bind(purchase_date)
    .bind(install_date)
    .bind(payload.purchase_price_cents)
    .bind(warranty_date)
    .bind(payload.expected_lifespan_years)
    .bind(floor_id)
    .bind(room_id)
    .bind(fixture_id)
    .bind(panel_id)
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&id)
    .execute(&mut *conn)
    .await?;

    let asset = fetch_asset_conn(&mut conn, &id).await?;
    Ok(Json(asset))
}

pub async fn delete_asset(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<OkResponse>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing = fetch_asset_conn(&mut tx, &id).await?;

    sqlx::query("DELETE FROM assets WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    if let Some(photo) = existing.photo_path {
        cleanup_upload_if_unreferenced(&state.pool, &state.config.uploads_dir(), &photo).await;
    }

    Ok(Json(OkResponse { ok: true }))
}

pub async fn upload_photo(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    multipart: Multipart,
) -> Result<Json<AssetDto>, AppError> {
    let bytes = extract_multipart_file(multipart, "file", MAX_UPLOAD_BYTES).await?;
    let detected = detect_image_magic(&bytes)?;

    let _guard = state.backup_lock.lock().await;
    let existing = sqlx::query_as::<_, PhotoRow>("SELECT photo_path FROM assets WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Asset '{id}' not found")))?;

    let uploads_dir = state.config.uploads_dir();
    tokio::fs::create_dir_all(&uploads_dir)
        .await
        .map_err(AppError::internal)?;
    let filename = format!("asset-{}.{}", Uuid::new_v4(), detected.extension);
    write_bytes_safely(&uploads_dir.join(&filename), &bytes).await?;

    let now = Utc::now().to_rfc3339();
    let res = sqlx::query("UPDATE assets SET photo_path = ?, updated_at = ? WHERE id = ?")
        .bind(&filename)
        .bind(&now)
        .bind(&id)
        .execute(&state.pool)
        .await;

    match res {
        Ok(done) if done.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = tokio::fs::remove_file(uploads_dir.join(&filename)).await;
            return Err(AppError::NotFound(format!("Asset '{id}' not found")));
        }
        Err(err) => {
            let _ = tokio::fs::remove_file(uploads_dir.join(&filename)).await;
            return Err(err.into());
        }
    }

    if let Some(old) = existing.photo_path {
        cleanup_upload_if_unreferenced(&state.pool, &uploads_dir, &old).await;
    }

    let asset = fetch_asset(&state.pool, &id).await?;
    Ok(Json(asset))
}

pub async fn delete_photo(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<AssetDto>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing = sqlx::query_as::<_, PhotoRow>("SELECT photo_path FROM assets WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Asset '{id}' not found")))?;

    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE assets SET photo_path = NULL, updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    if let Some(old) = existing.photo_path {
        cleanup_upload_if_unreferenced(&state.pool, &state.config.uploads_dir(), &old).await;
    }

    let asset = fetch_asset(&state.pool, &id).await?;
    Ok(Json(asset))
}

pub async fn list_room_specs(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<RoomSpecListQuery>,
) -> Result<Json<Vec<RoomSpecDto>>, AppError> {
    let room_id = normalize_opt(query.room_id.as_deref());
    let spec_type = normalize_opt(query.spec_type.as_deref());
    if let Some(ref st) = spec_type {
        validate_enum(st, VALID_SPEC_TYPES, "spec_type")?;
    }

    let items = sqlx::query_as::<_, RoomSpecDto>(
        r#"
        SELECT
            rs.id, rs.room_id, r.name AS room_name,
            r.floor_id, fl.name AS floor_name,
            rs.spec_type, rs.label, rs.brand, rs.color_name,
            rs.color_hex, rs.finish_or_sku, rs.dimensions_or_qty,
            rs.notes, rs.created_at, rs.updated_at
        FROM room_specs rs
        JOIN rooms r ON r.id = rs.room_id
        JOIN floors fl ON fl.id = r.floor_id
        WHERE (?1 IS NULL OR rs.room_id = ?1)
          AND (?2 IS NULL OR rs.spec_type = ?2)
        ORDER BY fl.level_order ASC, r.name ASC, rs.spec_type ASC, rs.label ASC
        "#,
    )
    .bind(room_id)
    .bind(spec_type)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(items))
}

pub async fn create_room_spec(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<UpsertRoomSpecPayload>,
) -> Result<(StatusCode, Json<RoomSpecDto>), AppError> {
    let label = payload.label.trim();
    if label.is_empty() {
        return Err(AppError::BadRequest("Spec label is required".to_string()));
    }
    validate_max_len(label, MAX_NAME_LEN, "Spec label")?;
    validate_max_len(&payload.brand, MAX_NAME_LEN, "Brand")?;
    validate_max_len(&payload.color_name, MAX_NAME_LEN, "Color name")?;
    validate_max_len(&payload.finish_or_sku, MAX_NAME_LEN, "Finish/SKU")?;
    validate_max_len(&payload.dimensions_or_qty, MAX_NAME_LEN, "Dimensions/quantity")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;
    validate_enum(&payload.spec_type, VALID_SPEC_TYPES, "spec_type")?;

    let color_hex = match normalize_opt(payload.color_hex.as_deref()) {
        Some(raw) => Some(validate_hex_color(&raw)?),
        None => None,
    };

    let mut conn = state.pool.acquire().await?;
    ensure_ref(&mut conn, "rooms", payload.room_id.trim(), "Room").await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO room_specs (
            id, room_id, spec_type, label, brand, color_name, color_hex,
            finish_or_sku, dimensions_or_qty, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(payload.room_id.trim())
    .bind(&payload.spec_type)
    .bind(label)
    .bind(payload.brand.trim())
    .bind(payload.color_name.trim())
    .bind(color_hex)
    .bind(payload.finish_or_sku.trim())
    .bind(payload.dimensions_or_qty.trim())
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&now)
    .execute(&mut *conn)
    .await?;

    let spec = sqlx::query_as::<_, RoomSpecDto>(ROOM_SPEC_BY_ID_SQL)
        .bind(&id)
        .fetch_one(&mut *conn)
        .await?;
    Ok((StatusCode::CREATED, Json(spec)))
}

pub async fn update_room_spec(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<UpsertRoomSpecPayload>,
) -> Result<Json<RoomSpecDto>, AppError> {
    let label = payload.label.trim();
    if label.is_empty() {
        return Err(AppError::BadRequest("Spec label is required".to_string()));
    }
    validate_max_len(label, MAX_NAME_LEN, "Spec label")?;
    validate_max_len(&payload.brand, MAX_NAME_LEN, "Brand")?;
    validate_max_len(&payload.color_name, MAX_NAME_LEN, "Color name")?;
    validate_max_len(&payload.finish_or_sku, MAX_NAME_LEN, "Finish/SKU")?;
    validate_max_len(&payload.dimensions_or_qty, MAX_NAME_LEN, "Dimensions/quantity")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;
    validate_enum(&payload.spec_type, VALID_SPEC_TYPES, "spec_type")?;

    let color_hex = match normalize_opt(payload.color_hex.as_deref()) {
        Some(raw) => Some(validate_hex_color(&raw)?),
        None => None,
    };

    let mut conn = state.pool.acquire().await?;
    let existing = sqlx::query_as::<_, ExistsRow>("SELECT id FROM room_specs WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *conn)
        .await?;
    if existing.is_none() {
        return Err(AppError::NotFound(format!("Room spec '{id}' not found")));
    }
    ensure_ref(&mut conn, "rooms", payload.room_id.trim(), "Room").await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE room_specs
        SET room_id = ?, spec_type = ?, label = ?, brand = ?, color_name = ?,
            color_hex = ?, finish_or_sku = ?, dimensions_or_qty = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.room_id.trim())
    .bind(&payload.spec_type)
    .bind(label)
    .bind(payload.brand.trim())
    .bind(payload.color_name.trim())
    .bind(color_hex)
    .bind(payload.finish_or_sku.trim())
    .bind(payload.dimensions_or_qty.trim())
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&id)
    .execute(&mut *conn)
    .await?;

    let spec = sqlx::query_as::<_, RoomSpecDto>(ROOM_SPEC_BY_ID_SQL)
        .bind(&id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(Json(spec))
}

pub async fn delete_room_spec(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<OkResponse>, AppError> {
    let res = sqlx::query("DELETE FROM room_specs WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Room spec '{id}' not found")));
    }
    Ok(Json(OkResponse { ok: true }))
}
