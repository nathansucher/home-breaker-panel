use std::path::Path;

use axum::extract::{Multipart, Path as AxumPath, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::Json;
use chrono::{NaiveDate, Utc};
use sqlx::{FromRow, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::maintenance_catalog::{MaintenanceTemplate, MAINTENANCE_TEMPLATES};
use crate::domain::maintenance_schedule::{
    build_ics_calendar, compute_next_due_date, validate_enum, validate_iso_date,
    VALID_ANCHOR_MODES, VALID_INTERVAL_UNITS, VALID_MAINTENANCE_CATEGORIES,
    VALID_MAINTENANCE_STATUSES, VALID_PRIORITIES, VALID_SCHEDULE_TYPES,
};
use crate::domain::upload_safety::{
    cleanup_upload_if_unreferenced, detect_image_magic, write_bytes_safely, MAX_UPLOAD_BYTES,
};
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::maintenance::{
    CompleteMaintenancePayload, CompleteMaintenanceResponse, MaintenanceListQuery,
    MaintenanceLogDto, MaintenanceTaskDetailDto, MaintenanceTaskDto, UpsertMaintenanceTaskPayload,
};
use crate::routes::{extract_multipart_file, normalize_opt, OkResponse};
use crate::AppState;



#[derive(Debug, FromRow)]
struct ExistsRow {
    #[allow(dead_code)]
    id: String,
}

#[derive(Debug, FromRow)]
struct LogPhotoRow {
    #[allow(dead_code)]
    id: String,
    photo_path: Option<String>,
}

#[derive(Debug, FromRow)]
struct LogTaskPhotoRow {
    task_id: String,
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

async fn ensure_exists(
    conn: &mut SqliteConnection,
    table: &str,
    id: &str,
    label: &str,
) -> Result<(), AppError> {
    let sql = match table {
        "floors" => "SELECT id FROM floors WHERE id = ?",
        "rooms" => "SELECT id FROM rooms WHERE id = ?",
        "fixtures" => "SELECT id FROM fixtures WHERE id = ?",
        "panels" => "SELECT id FROM panels WHERE id = ?",
        "assets" => "SELECT id FROM assets WHERE id = ?",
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

async fn validate_task_payload(
    conn: &mut SqliteConnection,
    payload: &UpsertMaintenanceTaskPayload,
) -> Result<
    (
        Option<i64>,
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
    let title = payload.title.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest("Task title is required".to_string()));
    }
    validate_max_len(title, MAX_NAME_LEN, "Task title")?;
    validate_max_len(&payload.description, MAX_NOTES_LEN, "Description")?;
    validate_max_len(&payload.consumables_notes, MAX_NOTES_LEN, "Consumables notes")?;

    validate_enum(&payload.category, VALID_MAINTENANCE_CATEGORIES, "category")?;
    validate_enum(&payload.priority, VALID_PRIORITIES, "priority")?;
    validate_enum(&payload.status, VALID_MAINTENANCE_STATUSES, "status")?;
    validate_enum(&payload.schedule_type, VALID_SCHEDULE_TYPES, "schedule_type")?;
    validate_enum(&payload.anchor_mode, VALID_ANCHOR_MODES, "anchor_mode")?;

    let (interval_value, interval_unit) = if payload.schedule_type == "one_time" {
        (None, None)
    } else {
        let val = payload.interval_value.ok_or_else(|| {
            AppError::BadRequest("interval_value is required for recurring tasks".to_string())
        })?;
        if val <= 0 || val > 3_650 {
            return Err(AppError::BadRequest(
                "interval_value must be between 1 and 3650".to_string(),
            ));
        }
        let unit = normalize_opt(payload.interval_unit.as_deref()).ok_or_else(|| {
            AppError::BadRequest("interval_unit is required for recurring tasks".to_string())
        })?;
        validate_enum(&unit, VALID_INTERVAL_UNITS, "interval_unit")?;
        (Some(val), Some(unit))
    };

    let next_due_date = normalize_opt(payload.next_due_date.as_deref());
    if let Some(ref d) = next_due_date {
        validate_iso_date(d, "next_due_date")?;
    }

    if let Some(mins) = payload.estimated_minutes
        && mins < 0
    {
        return Err(AppError::BadRequest(
            "estimated_minutes cannot be negative".to_string(),
        ));
    }
    if let Some(cost) = payload.estimated_cost_cents
        && cost < 0
    {
        return Err(AppError::BadRequest(
            "estimated_cost_cents cannot be negative".to_string(),
        ));
    }

    let mut floor_id = normalize_opt(payload.floor_id.as_deref());
    let mut room_id = normalize_opt(payload.room_id.as_deref());
    let fixture_id = normalize_opt(payload.fixture_id.as_deref());
    let panel_id = normalize_opt(payload.panel_id.as_deref());

    if let Some(ref fid) = floor_id {
        ensure_exists(conn, "floors", fid, "Floor").await?;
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
        let fixture = sqlx::query_as::<_, FixtureRefRow>(
            "SELECT floor_id, room_id FROM fixtures WHERE id = ?",
        )
        .bind(fxid)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("Fixture '{fxid}' not found")))?;
        if let Some(ref fid) = floor_id {
            if fid != &fixture.floor_id {
                return Err(AppError::BadRequest(
                    "Selected fixture does not belong to the selected floor".to_string(),
                ));
            }
        } else {
            floor_id = Some(fixture.floor_id);
        }
        if let Some(fx_rid) = fixture.room_id {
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
        ensure_exists(conn, "panels", pid, "Panel").await?;
    }
    let asset_id = normalize_opt(payload.asset_id.as_deref());
    if let Some(ref aid) = asset_id {
        ensure_exists(conn, "assets", aid, "Asset").await?;
    }

    Ok((
        interval_value,
        interval_unit,
        next_due_date,
        floor_id,
        room_id,
        fixture_id,
        panel_id,
        asset_id,
    ))
}

pub async fn fetch_task_dto(
    pool: &SqlitePool,
    id: &str,
) -> Result<MaintenanceTaskDto, AppError> {
    let mut conn = pool.acquire().await?;
    fetch_task_dto_conn(&mut conn, id).await
}

const TASK_BY_ID_SQL: &str = r#"
SELECT
    t.id, t.title, t.description, t.category, t.priority, t.status,
    t.schedule_type, t.interval_value, t.interval_unit, t.anchor_mode,
    t.next_due_date, t.last_completed_at, t.estimated_minutes,
    t.estimated_cost_cents, t.consumables_notes,
    t.floor_id, fl.name AS floor_name,
    t.room_id, r.name AS room_name,
    t.fixture_id, fx.name AS fixture_name,
    t.panel_id, p.name AS panel_name,
    t.asset_id, a.name AS asset_name,
    (SELECT COUNT(*) FROM maintenance_logs ml WHERE ml.task_id = t.id) AS log_count,
    t.created_at, t.updated_at
FROM maintenance_tasks t
LEFT JOIN floors fl ON fl.id = t.floor_id
LEFT JOIN rooms r ON r.id = t.room_id
LEFT JOIN fixtures fx ON fx.id = t.fixture_id
LEFT JOIN panels p ON p.id = t.panel_id
LEFT JOIN assets a ON a.id = t.asset_id
WHERE t.id = ?
"#;

async fn fetch_task_dto_conn(
    conn: &mut SqliteConnection,
    id: &str,
) -> Result<MaintenanceTaskDto, AppError> {
    sqlx::query_as::<_, MaintenanceTaskDto>(TASK_BY_ID_SQL)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Maintenance task '{id}' not found")))
}

async fn save_prefixed_image(
    uploads_dir: &Path,
    prefix: &str,
    bytes: &[u8],
) -> Result<String, AppError> {
    let detected = detect_image_magic(bytes)?;
    tokio::fs::create_dir_all(uploads_dir)
        .await
        .map_err(AppError::internal)?;
    let filename = format!("{prefix}-{}.{}", Uuid::new_v4(), detected.extension);
    let dest = uploads_dir.join(&filename);
    write_bytes_safely(&dest, bytes).await?;
    Ok(filename)
}

pub async fn list_tasks(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<MaintenanceListQuery>,
) -> Result<Json<Vec<MaintenanceTaskDto>>, AppError> {
    let status = normalize_opt(query.status.as_deref());
    if let Some(ref s) = status {
        validate_enum(s, VALID_MAINTENANCE_STATUSES, "status")?;
    }
    let category = normalize_opt(query.category.as_deref());
    if let Some(ref c) = category {
        validate_enum(c, VALID_MAINTENANCE_CATEGORIES, "category")?;
    }
    let room_id = normalize_opt(query.room_id.as_deref());
    let panel_id = normalize_opt(query.panel_id.as_deref());

    let tasks = sqlx::query_as::<_, MaintenanceTaskDto>(
        r#"
        SELECT
            t.id, t.title, t.description, t.category, t.priority, t.status,
            t.schedule_type, t.interval_value, t.interval_unit, t.anchor_mode,
            t.next_due_date, t.last_completed_at, t.estimated_minutes,
            t.estimated_cost_cents, t.consumables_notes,
            t.floor_id, fl.name AS floor_name,
            t.room_id, r.name AS room_name,
            t.fixture_id, fx.name AS fixture_name,
            t.panel_id, p.name AS panel_name,
            t.asset_id, a.name AS asset_name,
            (SELECT COUNT(*) FROM maintenance_logs ml WHERE ml.task_id = t.id) AS log_count,
            t.created_at, t.updated_at
        FROM maintenance_tasks t
        LEFT JOIN floors fl ON fl.id = t.floor_id
        LEFT JOIN rooms r ON r.id = t.room_id
        LEFT JOIN fixtures fx ON fx.id = t.fixture_id
        LEFT JOIN panels p ON p.id = t.panel_id
        LEFT JOIN assets a ON a.id = t.asset_id
        WHERE (?1 IS NULL OR t.status = ?1)
          AND (?2 IS NULL OR t.category = ?2)
          AND (?3 IS NULL OR t.room_id = ?3)
          AND (?4 IS NULL OR t.panel_id = ?4)
        ORDER BY CASE WHEN t.next_due_date IS NULL THEN 1 ELSE 0 END ASC,
                 t.next_due_date ASC, t.title ASC
        "#,
    )
    .bind(status)
    .bind(category)
    .bind(room_id)
    .bind(panel_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(tasks))
}

pub async fn get_task(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<MaintenanceTaskDetailDto>, AppError> {
    let task = fetch_task_dto(&state.pool, &id).await?;
    let logs = sqlx::query_as::<_, MaintenanceLogDto>(
        "SELECT * FROM maintenance_logs WHERE task_id = ? ORDER BY completed_at DESC, created_at DESC",
    )
    .bind(&id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(MaintenanceTaskDetailDto { task, logs }))
}

pub async fn create_task(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<UpsertMaintenanceTaskPayload>,
) -> Result<(StatusCode, Json<MaintenanceTaskDto>), AppError> {
    let mut conn = state.pool.acquire().await?;
    let (
        interval_value,
        interval_unit,
        next_due_date,
        floor_id,
        room_id,
        fixture_id,
        panel_id,
        asset_id,
    ) = validate_task_payload(&mut conn, &payload).await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO maintenance_tasks (
            id, title, description, category, priority, status,
            schedule_type, interval_value, interval_unit, anchor_mode,
            next_due_date, estimated_minutes, estimated_cost_cents,
            consumables_notes, floor_id, room_id, fixture_id, panel_id,
            asset_id, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(payload.title.trim())
    .bind(payload.description.trim())
    .bind(&payload.category)
    .bind(&payload.priority)
    .bind(&payload.status)
    .bind(&payload.schedule_type)
    .bind(interval_value)
    .bind(interval_unit)
    .bind(&payload.anchor_mode)
    .bind(next_due_date)
    .bind(payload.estimated_minutes)
    .bind(payload.estimated_cost_cents)
    .bind(payload.consumables_notes.trim())
    .bind(floor_id)
    .bind(room_id)
    .bind(fixture_id)
    .bind(panel_id)
    .bind(asset_id)
    .bind(&now)
    .bind(&now)
    .execute(&mut *conn)
    .await?;

    let task = fetch_task_dto_conn(&mut conn, &id).await?;
    Ok((StatusCode::CREATED, Json(task)))
}

pub async fn update_task(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<UpsertMaintenanceTaskPayload>,
) -> Result<Json<MaintenanceTaskDto>, AppError> {
    let mut conn = state.pool.acquire().await?;
    let _existing = fetch_task_dto_conn(&mut conn, &id).await?;
    let (
        interval_value,
        interval_unit,
        next_due_date,
        floor_id,
        room_id,
        fixture_id,
        panel_id,
        asset_id,
    ) = validate_task_payload(&mut conn, &payload).await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE maintenance_tasks
        SET title = ?, description = ?, category = ?, priority = ?, status = ?,
            schedule_type = ?, interval_value = ?, interval_unit = ?, anchor_mode = ?,
            next_due_date = ?, estimated_minutes = ?, estimated_cost_cents = ?,
            consumables_notes = ?, floor_id = ?, room_id = ?, fixture_id = ?,
            panel_id = ?, asset_id = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.title.trim())
    .bind(payload.description.trim())
    .bind(&payload.category)
    .bind(&payload.priority)
    .bind(&payload.status)
    .bind(&payload.schedule_type)
    .bind(interval_value)
    .bind(interval_unit)
    .bind(&payload.anchor_mode)
    .bind(next_due_date)
    .bind(payload.estimated_minutes)
    .bind(payload.estimated_cost_cents)
    .bind(payload.consumables_notes.trim())
    .bind(floor_id)
    .bind(room_id)
    .bind(fixture_id)
    .bind(panel_id)
    .bind(asset_id)
    .bind(&now)
    .bind(&id)
    .execute(&mut *conn)
    .await?;

    let task = fetch_task_dto_conn(&mut conn, &id).await?;
    Ok(Json(task))
}

pub async fn delete_task(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<OkResponse>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let _existing = fetch_task_dto_conn(&mut tx, &id).await?;
    let log_photos = sqlx::query_as::<_, LogPhotoRow>(
        "SELECT id, photo_path FROM maintenance_logs WHERE task_id = ? AND photo_path IS NOT NULL",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM maintenance_tasks WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let uploads_dir = state.config.uploads_dir();
    for row in log_photos {
        if let Some(photo) = row.photo_path {
            cleanup_upload_if_unreferenced(&state.pool, &uploads_dir, &photo).await;
        }
    }

    Ok(Json(OkResponse { ok: true }))
}

fn parse_completed_at(raw: Option<&str>) -> Result<(String, NaiveDate), AppError> {
    let Some(s) = normalize_opt(raw) else {
        let now = Utc::now();
        return Ok((now.to_rfc3339(), now.date_naive()));
    };

    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&s) {
        // Normalize stored timestamp to UTC (+00:00) for consistent SQLite MAX() ordering,
        // while keeping the caller's calendar date for recurrence calculations.
        return Ok((dt.with_timezone(&Utc).to_rfc3339(), dt.date_naive()));
    }
    let date = validate_iso_date(&s, "completed_at")?;
    let dt = date
        .and_hms_opt(12, 0, 0)
        .ok_or_else(|| AppError::BadRequest("Invalid completed_at date".to_string()))?;
    Ok((dt.and_utc().to_rfc3339(), date))
}

fn is_same_or_newer_timestamp(candidate: &str, existing: &str) -> bool {
    match (
        chrono::DateTime::parse_from_rfc3339(candidate),
        chrono::DateTime::parse_from_rfc3339(existing),
    ) {
        (Ok(cand_dt), Ok(exist_dt)) => cand_dt.with_timezone(&Utc) >= exist_dt.with_timezone(&Utc),
        _ => candidate >= existing,
    }
}

pub async fn complete_task(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<CompleteMaintenancePayload>,
) -> Result<(StatusCode, Json<CompleteMaintenanceResponse>), AppError> {
    validate_max_len(&payload.performed_by, MAX_NAME_LEN, "performed_by")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;
    if let Some(cost) = payload.actual_cost_cents
        && cost < 0
    {
        return Err(AppError::BadRequest(
            "actual_cost_cents cannot be negative".to_string(),
        ));
    }
    if let Some(mins) = payload.duration_minutes
        && mins < 0
    {
        return Err(AppError::BadRequest(
            "duration_minutes cannot be negative".to_string(),
        ));
    }

    let (completed_at_iso, completed_date) = parse_completed_at(payload.completed_at.as_deref())?;
    let now = Utc::now().to_rfc3339();
    let log_id = Uuid::new_v4().to_string();

    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing = fetch_task_dto_conn(&mut tx, &id).await?;

    let should_advance_schedule = match existing.last_completed_at.as_deref() {
        None => true,
        Some(prev) => is_same_or_newer_timestamp(&completed_at_iso, prev),
    };

    sqlx::query(
        r#"
        INSERT INTO maintenance_logs (
            id, task_id, completed_at, performed_by, actual_cost_cents,
            duration_minutes, notes, photo_path, created_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, NULL, ?)
        "#,
    )
    .bind(&log_id)
    .bind(&id)
    .bind(&completed_at_iso)
    .bind(payload.performed_by.trim())
    .bind(payload.actual_cost_cents)
    .bind(payload.duration_minutes)
    .bind(payload.notes.trim())
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    if should_advance_schedule {
        let next_due = compute_next_due_date(
            &existing.schedule_type,
            existing.interval_value,
            existing.interval_unit.as_deref(),
            &existing.anchor_mode,
            existing.next_due_date.as_deref(),
            completed_date,
        );

        sqlx::query(
            r#"
            UPDATE maintenance_tasks
            SET last_completed_at = ?, next_due_date = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(&completed_at_iso)
        .bind(&next_due)
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query("UPDATE maintenance_tasks SET updated_at = ? WHERE id = ?")
            .bind(&now)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }

    let task = fetch_task_dto_conn(&mut tx, &id).await?;
    let log = sqlx::query_as::<_, MaintenanceLogDto>(
        "SELECT * FROM maintenance_logs WHERE id = ?",
    )
    .bind(&log_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(CompleteMaintenanceResponse { task, log })))
}

pub async fn upload_log_photo(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(log_id): AxumPath<String>,
    multipart: Multipart,
) -> Result<Json<MaintenanceLogDto>, AppError> {
    // Drain and validate multipart body before acquiring backup_lock so slow clients cannot block backups.
    let bytes = extract_multipart_file(multipart, "file", MAX_UPLOAD_BYTES).await?;
    let _detected = detect_image_magic(&bytes)?;

    let _guard = state.backup_lock.lock().await;
    let existing = sqlx::query_as::<_, LogPhotoRow>(
        "SELECT id, photo_path FROM maintenance_logs WHERE id = ?",
    )
    .bind(&log_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Maintenance log '{log_id}' not found")))?;

    let uploads_dir = state.config.uploads_dir();
    let filename = save_prefixed_image(&uploads_dir, "maint", &bytes).await?;

    let res = sqlx::query("UPDATE maintenance_logs SET photo_path = ? WHERE id = ?")
        .bind(&filename)
        .bind(&log_id)
        .execute(&state.pool)
        .await;

    match res {
        Ok(done) if done.rows_affected() > 0 => {}
        Ok(_) => {
            let _ = tokio::fs::remove_file(uploads_dir.join(&filename)).await;
            return Err(AppError::NotFound(format!(
                "Maintenance log '{log_id}' not found"
            )));
        }
        Err(err) => {
            let _ = tokio::fs::remove_file(uploads_dir.join(&filename)).await;
            return Err(err.into());
        }
    }

    if let Some(old) = existing.photo_path {
        cleanup_upload_if_unreferenced(&state.pool, &uploads_dir, &old).await;
    }

    let log = sqlx::query_as::<_, MaintenanceLogDto>(
        "SELECT * FROM maintenance_logs WHERE id = ?",
    )
    .bind(&log_id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(log))
}

pub async fn delete_log(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(log_id): AxumPath<String>,
) -> Result<Json<OkResponse>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing = sqlx::query_as::<_, LogTaskPhotoRow>(
        "SELECT task_id, photo_path FROM maintenance_logs WHERE id = ?",
    )
    .bind(&log_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Maintenance log '{log_id}' not found")))?;

    sqlx::query("DELETE FROM maintenance_logs WHERE id = ?")
        .bind(&log_id)
        .execute(&mut *tx)
        .await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE maintenance_tasks
        SET last_completed_at = (
                SELECT MAX(completed_at) FROM maintenance_logs WHERE task_id = ?
            ),
            updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&existing.task_id)
    .bind(&now)
    .bind(&existing.task_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    if let Some(photo) = existing.photo_path {
        cleanup_upload_if_unreferenced(&state.pool, &state.config.uploads_dir(), &photo).await;
    }

    Ok(Json(OkResponse { ok: true }))
}

pub async fn list_templates(_session: AuthSession) -> Json<&'static [MaintenanceTemplate]> {
    Json(MAINTENANCE_TEMPLATES)
}

pub async fn export_calendar_ics(
    State(state): State<AppState>,
    _session: AuthSession,
) -> Result<Response, AppError> {
    let tasks = sqlx::query_as::<_, MaintenanceTaskDto>(
        r#"
        SELECT
            t.id, t.title, t.description, t.category, t.priority, t.status,
            t.schedule_type, t.interval_value, t.interval_unit, t.anchor_mode,
            t.next_due_date, t.last_completed_at, t.estimated_minutes,
            t.estimated_cost_cents, t.consumables_notes,
            t.floor_id, fl.name AS floor_name,
            t.room_id, r.name AS room_name,
            t.fixture_id, fx.name AS fixture_name,
            t.panel_id, p.name AS panel_name,
            t.asset_id, a.name AS asset_name,
            (SELECT COUNT(*) FROM maintenance_logs ml WHERE ml.task_id = t.id) AS log_count,
            t.created_at, t.updated_at
        FROM maintenance_tasks t
        LEFT JOIN floors fl ON fl.id = t.floor_id
        LEFT JOIN rooms r ON r.id = t.room_id
        LEFT JOIN fixtures fx ON fx.id = t.fixture_id
        LEFT JOIN panels p ON p.id = t.panel_id
        LEFT JOIN assets a ON a.id = t.asset_id
        WHERE t.status = 'active' AND t.next_due_date IS NOT NULL
        ORDER BY t.next_due_date ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    let dtstamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let ics = build_ics_calendar(&tasks, &dtstamp);

    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .body(axum::body::Body::from(ics))
        .map_err(AppError::internal)?;
    resp.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/calendar; charset=utf-8"),
    );
    resp.headers_mut().insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"home-ops-maintenance.ics\""),
    );
    Ok(resp)
}
