use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::validation::{
    validate_finite_coord, validate_hex_color, validate_max_len, MAX_COORD_ABS, MAX_NAME_LEN,
    MAX_NOTES_LEN, MAX_POINTS_COUNT,
};
use crate::error::AppError;
use crate::models::floor::{Point2D, RoomDto, RoomRow, UpsertRoomPayload};
use crate::routes::floors::fetch_floor_row;
use crate::routes::OkResponse;
use crate::AppState;

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(floor_id): Path<String>,
    Json(payload): Json<UpsertRoomPayload>,
) -> Result<(StatusCode, Json<RoomDto>), AppError> {
    let _ = fetch_floor_row(&state.pool, &floor_id).await?;
    let valid_color = validate_hex_color(&payload.color)?;
    let (x, y, width, height, points_json) = normalize_room_geometry(&payload)?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO rooms (
            id, floor_id, name, x, y, width, height, points_json,
            color, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&floor_id)
    .bind(payload.name.trim())
    .bind(x)
    .bind(y)
    .bind(width)
    .bind(height)
    .bind(&points_json)
    .bind(&valid_color)
    .bind(&payload.notes)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;

    Ok((StatusCode::CREATED, Json(room_row_to_dto(row))))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertRoomPayload>,
) -> Result<Json<RoomDto>, AppError> {
    let valid_color = validate_hex_color(&payload.color)?;
    let (x, y, width, height, points_json) = normalize_room_geometry(&payload)?;
    let now = Utc::now().to_rfc3339();

    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;

    let existing = sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Room '{id}' not found")))?;

    sqlx::query(
        r#"
        UPDATE rooms
        SET name = ?, x = ?, y = ?, width = ?, height = ?, points_json = ?,
            color = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.name.trim())
    .bind(x)
    .bind(y)
    .bind(width)
    .bind(height)
    .bind(&points_json)
    .bind(&valid_color)
    .bind(&payload.notes)
    .bind(&now)
    .bind(&id)
    .execute(&mut *tx)
    .await?;

    if payload.translate_fixtures == Some(true) {
        let dx = x - existing.x;
        let dy = y - existing.y;
        if dx.abs() > f64::EPSILON || dy.abs() > f64::EPSILON {
            sqlx::query(
                "UPDATE fixtures SET x = x + ?, y = y + ?, updated_at = ? WHERE room_id = ?",
            )
            .bind(dx)
            .bind(dy)
            .bind(&now)
            .bind(&id)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                "UPDATE system_pins SET x = x + ?, y = y + ?, updated_at = ? WHERE room_id = ?",
            )
            .bind(dx)
            .bind(dy)
            .bind(&now)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    let updated = sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;

    Ok(Json(room_row_to_dto(updated)))
}

pub async fn delete(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let existing = sqlx::query_as::<_, RoomRow>("SELECT * FROM rooms WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?;

    if existing.is_none() {
        return Err(AppError::NotFound(format!("Room '{id}' not found")));
    }

    sqlx::query("DELETE FROM rooms WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    Ok(Json(OkResponse { ok: true }))
}

fn normalize_room_geometry(
    payload: &UpsertRoomPayload,
) -> Result<(f64, f64, f64, f64, Option<String>), AppError> {
    if payload.name.trim().is_empty() {
        return Err(AppError::BadRequest("Room name is required".to_string()));
    }
    validate_max_len(payload.name.trim(), MAX_NAME_LEN, "Room name")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;

    if let Some(points) = &payload.points {
        if points.len() < 3 {
            return Err(AppError::BadRequest(
                "Polygon rooms require at least 3 points".to_string(),
            ));
        }
        if points.len() > MAX_POINTS_COUNT {
            return Err(AppError::BadRequest(format!(
                "Polygon rooms can have at most {MAX_POINTS_COUNT} points"
            )));
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for pt in points {
            validate_finite_coord(pt.x, "Polygon x")?;
            validate_finite_coord(pt.y, "Polygon y")?;
            min_x = min_x.min(pt.x);
            min_y = min_y.min(pt.y);
            max_x = max_x.max(pt.x);
            max_y = max_y.max(pt.y);
        }
        let width = max_x - min_x;
        let height = max_y - min_y;
        if !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
            || width > MAX_COORD_ABS
            || height > MAX_COORD_ABS
        {
            return Err(AppError::BadRequest(
                "Polygon room must have finite positive width and height".to_string(),
            ));
        }
        let json_str = serde_json::to_string(points).map_err(AppError::internal)?;
        return Ok((min_x, min_y, width, height, Some(json_str)));
    }

    validate_finite_coord(payload.x, "Room x")?;
    validate_finite_coord(payload.y, "Room y")?;
    if !payload.width.is_finite()
        || !payload.height.is_finite()
        || payload.width <= 0.0
        || payload.height <= 0.0
        || payload.width > MAX_COORD_ABS
        || payload.height > MAX_COORD_ABS
    {
        return Err(AppError::BadRequest(
            "Room dimensions must have positive finite width and height".to_string(),
        ));
    }

    Ok((payload.x, payload.y, payload.width, payload.height, None))
}

pub fn room_row_to_dto(row: RoomRow) -> RoomDto {
    let points = row
        .points_json
        .as_deref()
        .and_then(|s| serde_json::from_str::<Vec<Point2D>>(s).ok());
    RoomDto {
        id: row.id,
        floor_id: row.floor_id,
        name: row.name,
        x: row.x,
        y: row.y,
        width: row.width,
        height: row.height,
        points,
        color: row.color,
        notes: row.notes,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub fn point_in_room(x: f64, y: f64, room: &RoomDto) -> bool {
    if let Some(pts) = &room.points
        && pts.len() >= 3
    {
        return point_in_polygon(x, y, pts);
    }
    x >= room.x && x <= room.x + room.width && y >= room.y && y <= room.y + room.height
}

fn point_in_polygon(x: f64, y: f64, pts: &[Point2D]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let xi = pts[i].x;
        let yi = pts[i].y;
        let xj = pts[j].x;
        let yj = pts[j].y;

        let intersect = ((yi > y) != (yj > y))
            && (x < (xj - xi) * (y - yi) / ((yj - yi) + 1e-12) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn resolve_room_id(rooms: &[RoomDto], x: f64, y: f64) -> Option<String> {
    rooms
        .iter()
        .filter(|r| point_in_room(x, y, r))
        .min_by(|a, b| {
            let area_a = a.width * a.height;
            let area_b = b.width * b.height;
            area_a
                .partial_cmp(&area_b)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|r| r.id.clone())
}
