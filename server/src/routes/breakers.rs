use std::collections::HashSet;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::slot_validation::{validate_breaker_placement, BreakerPlacementInput};
use crate::error::AppError;
use crate::models::panel::{BreakerDto, BreakerRow, UpsertBreakerPayload};
use crate::routes::panels::{fetch_panel_breakers, fetch_panel_row};
use crate::AppState;

#[derive(Debug, FromRow)]
struct TargetPanelStatusRow {
    id: String,
    status: String,
}

#[derive(Debug, FromRow)]
struct TargetEdgeRow {
    target_panel_id: String,
}

#[derive(Serialize)]
pub struct OkResponse {
    pub ok: bool,
}

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(panel_id): Path<String>,
    Json(payload): Json<UpsertBreakerPayload>,
) -> Result<(StatusCode, Json<BreakerDto>), AppError> {
    let panel = fetch_panel_row(&state.pool, &panel_id).await?;
    if panel.status == "archived" {
        return Err(AppError::BadRequest(
            "Archived panels are read-only".to_string(),
        ));
    }

    let existing_breakers = fetch_panel_breakers(&state.pool, &panel).await?;
    let existing_inputs: Vec<BreakerPlacementInput> = existing_breakers
        .iter()
        .map(BreakerDto::to_placement_input)
        .collect();

    let target_panel_id = normalize_target_panel_id(payload.target_panel_id.as_deref());
    if let Some(ref tid) = target_panel_id {
        validate_subpanel_link(&state.pool, &panel.id, &panel.status, tid).await?;
    }

    let candidate = payload_to_input(None, &payload);
    validate_breaker_placement(
        &panel.to_validation_config(),
        &candidate,
        &existing_inputs,
        None,
    )?;

    let breaker_id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let mut tx = state.pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO breakers (
            id, panel_id, bus_section, handle_tie_group, poles, amperage,
            circuit_voltage, wire_gauge, conductor_material, is_grounded,
            is_generator_backed, protection_type, device_role, target_panel_id,
            label, category, color, is_on, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&breaker_id)
    .bind(&panel.id)
    .bind(&payload.bus_section)
    .bind(normalize_opt_str(payload.handle_tie_group.as_deref()))
    .bind(payload.poles)
    .bind(payload.amperage)
    .bind(normalize_opt_str(payload.circuit_voltage.as_deref()))
    .bind(normalize_opt_str(payload.wire_gauge.as_deref()))
    .bind(&payload.conductor_material)
    .bind(&payload.is_grounded)
    .bind(if payload.is_generator_backed { 1i64 } else { 0i64 })
    .bind(&payload.protection_type)
    .bind(&payload.device_role)
    .bind(&target_panel_id)
    .bind(payload.label.trim())
    .bind(payload.category.trim())
    .bind(payload.color.trim())
    .bind(if payload.is_on { 1i64 } else { 0i64 })
    .bind(&payload.notes)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    for slot in &payload.slots {
        let res = sqlx::query(
            "INSERT INTO breaker_slots (breaker_id, panel_id, slot_number, half_slot) VALUES (?, ?, ?, ?)",
        )
        .bind(&breaker_id)
        .bind(&panel.id)
        .bind(slot.slot_number)
        .bind(&slot.half_slot)
        .execute(&mut *tx)
        .await;

        if let Err(err) = res {
            if let sqlx::Error::Database(db_err) = &err
                && db_err.is_unique_violation()
            {
                return Err(AppError::Conflict(format!(
                    "Slot collision at {}{}",
                    slot.slot_number, slot.half_slot
                )));
            }
            return Err(err.into());
        }
    }

    tx.commit().await?;

    let updated = fetch_panel_breakers(&state.pool, &panel)
        .await?
        .into_iter()
        .find(|b| b.id == breaker_id)
        .ok_or_else(|| AppError::NotFound("Created breaker not found".to_string()))?;

    Ok((StatusCode::CREATED, Json(updated)))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertBreakerPayload>,
) -> Result<Json<BreakerDto>, AppError> {
    let breaker = sqlx::query_as::<_, BreakerRow>("SELECT * FROM breakers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Breaker '{id}' not found")))?;

    let panel = fetch_panel_row(&state.pool, &breaker.panel_id).await?;
    if panel.status == "archived" {
        return Err(AppError::BadRequest(
            "Archived panels are read-only".to_string(),
        ));
    }

    let existing_breakers = fetch_panel_breakers(&state.pool, &panel).await?;
    let existing_inputs: Vec<BreakerPlacementInput> = existing_breakers
        .iter()
        .map(BreakerDto::to_placement_input)
        .collect();

    let target_panel_id = normalize_target_panel_id(payload.target_panel_id.as_deref());
    if let Some(ref tid) = target_panel_id {
        validate_subpanel_link(&state.pool, &panel.id, &panel.status, tid).await?;
    }

    let candidate = payload_to_input(Some(id.clone()), &payload);
    validate_breaker_placement(
        &panel.to_validation_config(),
        &candidate,
        &existing_inputs,
        Some(&id),
    )?;

    let now = Utc::now().to_rfc3339();
    let mut tx = state.pool.begin().await?;

    sqlx::query(
        r#"
        UPDATE breakers
        SET bus_section = ?, handle_tie_group = ?, poles = ?, amperage = ?,
            circuit_voltage = ?, wire_gauge = ?, conductor_material = ?, is_grounded = ?,
            is_generator_backed = ?, protection_type = ?, device_role = ?, target_panel_id = ?,
            label = ?, category = ?, color = ?, is_on = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&payload.bus_section)
    .bind(normalize_opt_str(payload.handle_tie_group.as_deref()))
    .bind(payload.poles)
    .bind(payload.amperage)
    .bind(normalize_opt_str(payload.circuit_voltage.as_deref()))
    .bind(normalize_opt_str(payload.wire_gauge.as_deref()))
    .bind(&payload.conductor_material)
    .bind(&payload.is_grounded)
    .bind(if payload.is_generator_backed { 1i64 } else { 0i64 })
    .bind(&payload.protection_type)
    .bind(&payload.device_role)
    .bind(&target_panel_id)
    .bind(payload.label.trim())
    .bind(payload.category.trim())
    .bind(payload.color.trim())
    .bind(if payload.is_on { 1i64 } else { 0i64 })
    .bind(&payload.notes)
    .bind(&now)
    .bind(&id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM breaker_slots WHERE breaker_id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    for slot in &payload.slots {
        let res = sqlx::query(
            "INSERT INTO breaker_slots (breaker_id, panel_id, slot_number, half_slot) VALUES (?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&panel.id)
        .bind(slot.slot_number)
        .bind(&slot.half_slot)
        .execute(&mut *tx)
        .await;

        if let Err(err) = res {
            if let sqlx::Error::Database(db_err) = &err
                && db_err.is_unique_violation()
            {
                return Err(AppError::Conflict(format!(
                    "Slot collision at {}{}",
                    slot.slot_number, slot.half_slot
                )));
            }
            return Err(err.into());
        }
    }

    tx.commit().await?;

    let updated = fetch_panel_breakers(&state.pool, &panel)
        .await?
        .into_iter()
        .find(|b| b.id == id)
        .ok_or_else(|| AppError::NotFound("Updated breaker not found".to_string()))?;

    Ok(Json(updated))
}

pub async fn delete(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let breaker = sqlx::query_as::<_, BreakerRow>("SELECT * FROM breakers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Breaker '{id}' not found")))?;

    let panel = fetch_panel_row(&state.pool, &breaker.panel_id).await?;
    if panel.status == "archived" {
        return Err(AppError::BadRequest(
            "Archived panels are read-only".to_string(),
        ));
    }

    sqlx::query("DELETE FROM breakers WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    Ok(Json(OkResponse { ok: true }))
}

fn normalize_opt_str(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn normalize_target_panel_id(val: Option<&str>) -> Option<String> {
    normalize_opt_str(val)
}

fn payload_to_input(id: Option<String>, payload: &UpsertBreakerPayload) -> BreakerPlacementInput {
    BreakerPlacementInput {
        id,
        bus_section: payload.bus_section.clone(),
        handle_tie_group: normalize_opt_str(payload.handle_tie_group.as_deref()),
        poles: payload.poles,
        amperage: payload.amperage,
        circuit_voltage: normalize_opt_str(payload.circuit_voltage.as_deref()),
        wire_gauge: normalize_opt_str(payload.wire_gauge.as_deref()),
        conductor_material: payload.conductor_material.clone(),
        is_grounded: payload.is_grounded.clone(),
        protection_type: payload.protection_type.clone(),
        device_role: payload.device_role.clone(),
        label: payload.label.clone(),
        slots: payload.slots.clone(),
    }
}

async fn validate_subpanel_link(
    pool: &SqlitePool,
    source_panel_id: &str,
    source_status: &str,
    target_panel_id: &str,
) -> Result<(), AppError> {
    if source_panel_id == target_panel_id {
        return Err(AppError::BadRequest(
            "A panel cannot feed itself".to_string(),
        ));
    }

    let target = sqlx::query_as::<_, TargetPanelStatusRow>(
        "SELECT id, status FROM panels WHERE id = ?",
    )
    .bind(target_panel_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::BadRequest(format!("Target panel '{target_panel_id}' not found")))?;

    if target.status == "archived" {
        return Err(AppError::BadRequest(
            "Cannot feed an archived panel".to_string(),
        ));
    }
    if source_status == "active" && target.status != "active" {
        return Err(AppError::BadRequest(
            "An active panel can only feed another active panel".to_string(),
        ));
    }

    // BFS from target_panel_id to ensure we never cycle back to source_panel_id.
    let mut visited: HashSet<String> = HashSet::new();
    let mut stack: Vec<String> = vec![target.id];

    while let Some(curr) = stack.pop() {
        if curr == source_panel_id {
            return Err(AppError::BadRequest(
                "Subpanel feeder loop detected: target panel feeds back into this panel".to_string(),
            ));
        }
        if !visited.insert(curr.clone()) {
            continue;
        }
        let next_rows = sqlx::query_as::<_, TargetEdgeRow>(
            "SELECT target_panel_id FROM breakers WHERE panel_id = ? AND target_panel_id IS NOT NULL",
        )
        .bind(&curr)
        .fetch_all(pool)
        .await?;
        for r in next_rows {
            stack.push(r.target_panel_id);
        }
    }

    Ok(())
}
