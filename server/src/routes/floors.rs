use std::collections::{BTreeMap, HashMap};

use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::accessory_catalog::{fixture_base_load_amps, round_amps};
use crate::domain::upload_safety::{
    cleanup_upload_if_unreferenced, save_validated_image, MAX_UPLOAD_BYTES,
};
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN};
use crate::error::AppError;
use crate::models::floor::{
    FixtureDto, FixtureRow, FloorDetailDto, FloorRow, FloorSummaryDto, OutletAccessoryDto,
    OutletAccessoryRow, RoomDto, RoomRow, UpsertFloorPayload,
};
use crate::routes::outlet_accessories::outlet_accessory_row_to_dto;
use crate::routes::rooms::room_row_to_dto;
use crate::routes::{extract_multipart_file, OkResponse};
use crate::AppState;

#[derive(Debug, FromRow)]
struct PinPhotoRow {
    photo_path: String,
}

#[derive(Debug, FromRow)]
struct GroupedCountRow {
    id: String,
    count: i64,
}

#[derive(Debug, FromRow)]
struct BreakerInfoRow {
    id: String,
    panel_id: String,
    panel_name: String,
    label: String,
    color: String,
    is_generator_backed: i64,
}

#[derive(Debug, FromRow)]
struct SlotRow {
    breaker_id: String,
    slot_number: i64,
    half_slot: String,
}

#[derive(Debug, FromRow)]
struct IdNameRow {
    id: String,
    name: String,
}

pub async fn list(
    State(state): State<AppState>,
    _session: AuthSession,
) -> Result<Json<Vec<FloorSummaryDto>>, AppError> {
    let floors = sqlx::query_as::<_, FloorRow>(
        "SELECT * FROM floors ORDER BY level_order ASC, created_at ASC",
    )
    .fetch_all(&state.pool)
    .await?;

    let room_counts = sqlx::query_as::<_, GroupedCountRow>(
        "SELECT floor_id AS id, COUNT(*) AS count FROM rooms GROUP BY floor_id",
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|r| (r.id, r.count))
    .collect::<HashMap<_, _>>();

    let fixture_counts = sqlx::query_as::<_, GroupedCountRow>(
        "SELECT floor_id AS id, COUNT(*) AS count FROM fixtures GROUP BY floor_id",
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|r| (r.id, r.count))
    .collect::<HashMap<_, _>>();

    let unassigned_counts = sqlx::query_as::<_, GroupedCountRow>(
        "SELECT floor_id AS id, COUNT(*) AS count FROM fixtures WHERE breaker_id IS NULL GROUP BY floor_id",
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|r| (r.id, r.count))
    .collect::<HashMap<_, _>>();

    let result = floors
        .into_iter()
        .map(|f| {
            let fid = f.id.clone();
            FloorSummaryDto {
                id: f.id,
                name: f.name,
                level_order: f.level_order,
                canvas_width: f.canvas_width,
                canvas_height: f.canvas_height,
                background_image: f.background_image,
                background_opacity: f.background_opacity,
                room_count: *room_counts.get(&fid).unwrap_or(&0),
                fixture_count: *fixture_counts.get(&fid).unwrap_or(&0),
                unassigned_fixture_count: *unassigned_counts.get(&fid).unwrap_or(&0),
                created_at: f.created_at,
                updated_at: f.updated_at,
            }
        })
        .collect();

    Ok(Json(result))
}

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<UpsertFloorPayload>,
) -> Result<(StatusCode, Json<FloorDetailDto>), AppError> {
    validate_floor_payload(&payload)?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO floors (
            id, name, level_order, canvas_width, canvas_height,
            background_opacity, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(payload.name.trim())
    .bind(payload.level_order)
    .bind(payload.canvas_width)
    .bind(payload.canvas_height)
    .bind(payload.background_opacity)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let detail = fetch_floor_detail(&state.pool, &id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn get(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<FloorDetailDto>, AppError> {
    let detail = fetch_floor_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertFloorPayload>,
) -> Result<Json<FloorDetailDto>, AppError> {
    let _ = fetch_floor_row(&state.pool, &id).await?;
    validate_floor_payload(&payload)?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE floors
        SET name = ?, level_order = ?, canvas_width = ?, canvas_height = ?,
            background_opacity = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.name.trim())
    .bind(payload.level_order)
    .bind(payload.canvas_width)
    .bind(payload.canvas_height)
    .bind(payload.background_opacity)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let detail = fetch_floor_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn delete(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;

    let floor = sqlx::query_as::<_, FloorRow>("SELECT * FROM floors WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Floor '{id}' not found")))?;

    let pin_photos = sqlx::query_as::<_, PinPhotoRow>(
        "SELECT photo_path FROM system_pins WHERE floor_id = ? AND photo_path IS NOT NULL",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM floors WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let uploads_dir = state.config.uploads_dir();
    if let Some(bg) = floor.background_image {
        cleanup_upload_if_unreferenced(&state.pool, &uploads_dir, &bg).await;
    }
    for row in pin_photos {
        cleanup_upload_if_unreferenced(&state.pool, &uploads_dir, &row.photo_path).await;
    }

    Ok(Json(OkResponse { ok: true }))
}

pub async fn upload_background(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    multipart: Multipart,
) -> Result<Json<FloorDetailDto>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let floor = fetch_floor_row(&state.pool, &id).await?;
    let bytes = extract_multipart_file(multipart, "file", MAX_UPLOAD_BYTES).await?;
    let filename = save_validated_image(&state.config.uploads_dir(), &bytes).await?;
    let now = Utc::now().to_rfc3339();

    let res = sqlx::query("UPDATE floors SET background_image = ?, updated_at = ? WHERE id = ?")
        .bind(&filename)
        .bind(&now)
        .bind(&id)
        .execute(&state.pool)
        .await;

    match res {
        Ok(done) if done.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = tokio::fs::remove_file(state.config.uploads_dir().join(&filename)).await;
            return Err(AppError::NotFound(format!("Floor '{id}' not found")));
        }
        Err(err) => {
            let _ = tokio::fs::remove_file(state.config.uploads_dir().join(&filename)).await;
            return Err(err.into());
        }
    }

    if let Some(old_bg) = floor.background_image {
        cleanup_upload_if_unreferenced(&state.pool, &state.config.uploads_dir(), &old_bg).await;
    }

    let detail = fetch_floor_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn delete_background(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<FloorDetailDto>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let floor = fetch_floor_row(&state.pool, &id).await?;
    let now = Utc::now().to_rfc3339();

    sqlx::query("UPDATE floors SET background_image = NULL, updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&id)
        .execute(&state.pool)
        .await?;

    if let Some(old_bg) = floor.background_image {
        cleanup_upload_if_unreferenced(&state.pool, &state.config.uploads_dir(), &old_bg).await;
    }

    let detail = fetch_floor_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

fn validate_floor_payload(payload: &UpsertFloorPayload) -> Result<(), AppError> {
    if payload.name.trim().is_empty() {
        return Err(AppError::BadRequest("Floor name is required".to_string()));
    }
    validate_max_len(payload.name.trim(), MAX_NAME_LEN, "Floor name")?;
    if !(200..=6000).contains(&payload.canvas_width)
        || !(200..=6000).contains(&payload.canvas_height)
    {
        return Err(AppError::BadRequest(
            "Canvas dimensions must be between 200 and 6000".to_string(),
        ));
    }
    if !payload.background_opacity.is_finite() || !(0.0..=1.0).contains(&payload.background_opacity)
    {
        return Err(AppError::BadRequest(
            "background_opacity must be between 0.0 and 1.0".to_string(),
        ));
    }
    Ok(())
}

pub async fn fetch_floor_row(pool: &SqlitePool, id: &str) -> Result<FloorRow, AppError> {
    sqlx::query_as::<_, FloorRow>("SELECT * FROM floors WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Floor '{id}' not found")))
}

pub async fn fetch_floor_detail(
    pool: &SqlitePool,
    floor_id: &str,
) -> Result<FloorDetailDto, AppError> {
    let floor = fetch_floor_row(pool, floor_id).await?;

    let room_rows = sqlx::query_as::<_, RoomRow>(
        "SELECT * FROM rooms WHERE floor_id = ? ORDER BY created_at ASC",
    )
    .bind(&floor.id)
    .fetch_all(pool)
    .await?;

    let rooms: Vec<RoomDto> = room_rows.into_iter().map(room_row_to_dto).collect();
    let fixtures = fetch_floor_fixtures(pool, &floor.id).await?;

    Ok(FloorDetailDto {
        id: floor.id,
        name: floor.name,
        level_order: floor.level_order,
        canvas_width: floor.canvas_width,
        canvas_height: floor.canvas_height,
        background_image: floor.background_image,
        background_opacity: floor.background_opacity,
        rooms,
        fixtures,
        created_at: floor.created_at,
        updated_at: floor.updated_at,
    })
}

pub async fn fetch_floor_fixtures(
    pool: &SqlitePool,
    floor_id: &str,
) -> Result<Vec<FixtureDto>, AppError> {
    let rows = sqlx::query_as::<_, FixtureRow>(
        "SELECT * FROM fixtures WHERE floor_id = ? ORDER BY created_at ASC",
    )
    .bind(floor_id)
    .fetch_all(pool)
    .await?;

    hydrate_fixture_dtos(pool, rows).await
}

pub async fn fetch_fixture_dto(
    pool: &SqlitePool,
    fixture_id: &str,
) -> Result<FixtureDto, AppError> {
    let row = sqlx::query_as::<_, FixtureRow>("SELECT * FROM fixtures WHERE id = ?")
        .bind(fixture_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Fixture '{fixture_id}' not found")))?;

    let mut list = hydrate_fixture_dtos(pool, vec![row]).await?;
    list.pop()
        .ok_or_else(|| AppError::NotFound(format!("Fixture '{fixture_id}' not found")))
}

async fn hydrate_fixture_dtos(
    pool: &SqlitePool,
    rows: Vec<FixtureRow>,
) -> Result<Vec<FixtureDto>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let room_names: HashMap<String, String> =
        sqlx::query_as::<_, IdNameRow>("SELECT id, name FROM rooms")
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect();

    let panel_names: HashMap<String, String> =
        sqlx::query_as::<_, IdNameRow>("SELECT id, name FROM panels")
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect();

    let breaker_infos: HashMap<String, BreakerInfoRow> = sqlx::query_as::<_, BreakerInfoRow>(
        r#"
        SELECT b.id, b.panel_id, p.name AS panel_name, b.label, b.color, b.is_generator_backed
        FROM breakers b
        JOIN panels p ON p.id = b.panel_id
        "#,
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| (r.id.clone(), r))
    .collect();

    let slot_rows = sqlx::query_as::<_, SlotRow>(
        "SELECT breaker_id, slot_number, half_slot FROM breaker_slots ORDER BY slot_number ASC, half_slot ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut slots_by_breaker: HashMap<String, BTreeMap<i64, Vec<String>>> = HashMap::new();
    for s in slot_rows {
        slots_by_breaker
            .entry(s.breaker_id)
            .or_default()
            .entry(s.slot_number)
            .or_default()
            .push(s.half_slot);
    }

    let fixture_names: HashMap<String, String> =
        sqlx::query_as::<_, IdNameRow>("SELECT id, name FROM fixtures")
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect();

    let accessory_rows = sqlx::query_as::<_, OutletAccessoryRow>(
        "SELECT * FROM outlet_accessories ORDER BY created_at ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut accessories_by_fixture: HashMap<String, Vec<OutletAccessoryDto>> = HashMap::new();
    for row in accessory_rows {
        accessories_by_fixture
            .entry(row.fixture_id.clone())
            .or_default()
            .push(outlet_accessory_row_to_dto(row));
    }

    let dtos = rows
        .into_iter()
        .map(|f| {
            let room_name = f
                .room_id
                .as_ref()
                .and_then(|rid| room_names.get(rid).cloned());
            let breaker = f.breaker_id.as_ref().and_then(|bid| breaker_infos.get(bid));
            let breaker_slots_summary = f.breaker_id.as_ref().and_then(|bid| {
                slots_by_breaker.get(bid).map(|slot_map| {
                    slot_map
                        .iter()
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
            });
            let protected_by_fixture_name = f
                .protected_by_fixture_id
                .as_ref()
                .and_then(|pid| fixture_names.get(pid).cloned());
            let linked_panel_name = f
                .linked_panel_id
                .as_ref()
                .and_then(|pid| panel_names.get(pid).cloned());
            let accessories = accessories_by_fixture.remove(&f.id).unwrap_or_default();
            let accessory_amps: f64 = accessories
                .iter()
                .map(|a| a.amps * (a.quantity as f64))
                .sum();
            let total_load_amps =
                round_amps(accessory_amps + fixture_base_load_amps(&f.fixture_type));

            FixtureDto {
                id: f.id,
                floor_id: f.floor_id,
                room_id: f.room_id,
                room_name,
                breaker_id: f.breaker_id,
                panel_id: breaker.map(|b| b.panel_id.clone()),
                panel_name: breaker.map(|b| b.panel_name.clone()),
                breaker_label: breaker.map(|b| b.label.clone()),
                breaker_slots_summary,
                breaker_color: breaker.map(|b| b.color.clone()),
                breaker_is_generator_backed: breaker
                    .map(|b| b.is_generator_backed != 0)
                    .unwrap_or(false),
                protected_by_fixture_id: f.protected_by_fixture_id,
                protected_by_fixture_name,
                linked_panel_id: f.linked_panel_id,
                linked_panel_name,
                name: f.name,
                fixture_type: f.fixture_type,
                x: f.x,
                y: f.y,
                notes: f.notes,
                accessories,
                total_load_amps,
                created_at: f.created_at,
                updated_at: f.updated_at,
            }
        })
        .collect();

    Ok(dtos)
}
