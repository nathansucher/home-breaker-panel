use std::collections::{HashMap, HashSet};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::{FromRow, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::slot_validation::{validate_panel_config, PanelValidationConfig};
use crate::domain::upgrade_planner::{compute_upgrade_analysis, SourceFixtureRef};
use crate::domain::upload_safety::cleanup_upload_if_unreferenced;
use crate::domain::validation::{validate_checklist_json, validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::panel::{AccessoryDto, AccessoryRow};
use crate::models::upgrade::{
    CarryOverAccessoryPayload, CreateUpgradePayload, CutoverImpactDto, CutoverPreviewDto,
    FixtureBreakerSnapshot, PanelPinSnapshot, PanelUpgradeRow, PreCutoverSnapshot,
    UpdateUpgradePayload, UpgradeDetailDto, UpgradeFixtureOverrideRow, UpgradeMappingDto,
    UpgradeMappingRow, UpgradeSummaryDto, UpstreamFeederSnapshot, UpsertFixtureOverridesPayload,
    UpsertMappingsPayload,
};
use crate::routes::panels::{
    fetch_panel_breakers_conn, fetch_panel_detail, fetch_panel_row, fetch_panel_row_conn,
    validate_panel_payload_bounds,
};
use crate::routes::{normalize_opt, OkResponse};
use crate::AppState;

#[derive(Debug, FromRow)]
struct PanelNameRow {
    id: String,
    name: String,
}

#[derive(Debug, FromRow)]
struct SourceFixtureQueryRow {
    fixture_id: String,
    fixture_name: String,
    floor_name: String,
    room_name: Option<String>,
    breaker_id: String,
}

#[derive(Debug, FromRow)]
struct BreakerIdRow {
    id: String,
}

#[derive(Debug, FromRow)]
struct IdRow {
    id: String,
}

#[derive(Debug, FromRow)]
struct IdStatusRow {
    id: String,
    status: String,
}

#[derive(Debug, FromRow)]
struct PanelPinIdRow {
    id: String,
    linked_panel_id: Option<String>,
}

#[derive(Debug, FromRow)]
struct UpstreamFeederQueryRow {
    id: String,
    target_panel_id: Option<String>,
}

#[derive(Debug, FromRow)]
struct CountRow {
    count: i64,
}

pub async fn list(
    State(state): State<AppState>,
    _session: AuthSession,
) -> Result<Json<Vec<UpgradeSummaryDto>>, AppError> {
    let rows = sqlx::query_as::<_, PanelUpgradeRow>(
        "SELECT * FROM panel_upgrades ORDER BY created_at DESC",
    )
    .fetch_all(&state.pool)
    .await?;

    let panel_names: HashMap<String, String> =
        sqlx::query_as::<_, PanelNameRow>("SELECT id, name FROM panels")
            .fetch_all(&state.pool)
            .await?
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect();

    let mut result = Vec::with_capacity(rows.len());
    for u in rows {
        let total_src = sqlx::query_as::<_, CountRow>(
            "SELECT COUNT(*) AS count FROM breakers WHERE panel_id = ? AND device_role != 'blank'",
        )
        .bind(&u.source_panel_id)
        .fetch_one(&state.pool)
        .await?
        .count as usize;

        let mapped_src = sqlx::query_as::<_, CountRow>(
            r#"
            SELECT COUNT(DISTINCT m.source_breaker_id) AS count
            FROM upgrade_circuit_mappings m
            JOIN breakers b ON b.id = m.source_breaker_id
            WHERE m.upgrade_id = ? AND b.panel_id = ? AND b.device_role != 'blank'
            "#,
        )
        .bind(&u.id)
        .bind(&u.source_panel_id)
        .fetch_one(&state.pool)
        .await?
        .count as usize;

        result.push(UpgradeSummaryDto {
            id: u.id,
            name: u.name,
            source_panel_name: panel_names
                .get(&u.source_panel_id)
                .cloned()
                .unwrap_or_else(|| "Unknown".to_string()),
            source_panel_id: u.source_panel_id,
            target_panel_name: panel_names
                .get(&u.target_panel_id)
                .cloned()
                .unwrap_or_else(|| "Unknown".to_string()),
            target_panel_id: u.target_panel_id,
            status: u.status,
            target_date: u.target_date,
            total_source_breakers: total_src,
            mapped_source_breakers: mapped_src,
            unmapped_source_breakers: total_src.saturating_sub(mapped_src),
            completed_at: u.completed_at,
            created_at: u.created_at,
            updated_at: u.updated_at,
        });
    }

    Ok(Json(result))
}

pub async fn create(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<CreateUpgradePayload>,
) -> Result<(StatusCode, Json<UpgradeDetailDto>), AppError> {
    if payload.name.trim().is_empty() {
        return Err(AppError::BadRequest("Upgrade plan name is required".to_string()));
    }
    validate_max_len(payload.name.trim(), MAX_NAME_LEN, "Upgrade plan name")?;
    validate_max_len(&payload.electrician_notes, MAX_NOTES_LEN, "Electrician notes")?;
    let checklist = normalize_and_validate_checklist(&payload.checklist_json)?;

    let source_panel = fetch_panel_row(&state.pool, &payload.source_panel_id).await?;
    if source_panel.status != "active" {
        return Err(AppError::BadRequest(
            "Source panel for an upgrade must be an active panel".to_string(),
        ));
    }

    let tp = &payload.target_panel;
    if tp.name.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Target panel name is required".to_string(),
        ));
    }
    validate_panel_payload_bounds(tp)?;

    let target_cfg = PanelValidationConfig {
        status: "planned".to_string(),
        panel_role: tp.panel_role.clone(),
        bus_type: tp.bus_type.clone(),
        breaker_style: tp.breaker_style.clone(),
        column_layout: tp.column_layout.clone(),
        phase_layout: tp.phase_layout.clone(),
        total_slots: tp.total_slots,
        split_upper_slots: if tp.bus_type == "split_bus" {
            tp.split_upper_slots
        } else {
            None
        },
    };
    validate_panel_config(&target_cfg)?;

    let upgrade_id = Uuid::new_v4().to_string();
    let target_panel_id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let split_upper = if tp.bus_type == "split_bus" {
        tp.split_upper_slots
    } else {
        None
    };

    let mut tx = state.pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO panels (
            id, name, location, status, panel_role, bus_type, breaker_style,
            column_layout, phase_layout, plug_on_neutral, total_slots, split_upper_slots,
            main_amperage, voltage, manufacturer, model_number, notes, sort_order,
            created_at, updated_at
        )
        VALUES (?, ?, ?, 'planned', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&target_panel_id)
    .bind(tp.name.trim())
    .bind(if tp.location.trim().is_empty() {
        source_panel.location.trim()
    } else {
        tp.location.trim()
    })
    .bind(&tp.panel_role)
    .bind(&tp.bus_type)
    .bind(&tp.breaker_style)
    .bind(&tp.column_layout)
    .bind(&tp.phase_layout)
    .bind(if tp.plug_on_neutral { 1i64 } else { 0i64 })
    .bind(tp.total_slots)
    .bind(split_upper)
    .bind(tp.main_amperage)
    .bind(tp.voltage.trim())
    .bind(tp.manufacturer.trim())
    .bind(tp.model_number.trim())
    .bind(&tp.notes)
    .bind(tp.sort_order)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO panel_upgrades (
            id, name, source_panel_id, target_panel_id, status, target_date,
            electrician_notes, checklist_json, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, 'draft', ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&upgrade_id)
    .bind(payload.name.trim())
    .bind(&source_panel.id)
    .bind(&target_panel_id)
    .bind(normalize_opt(payload.target_date.as_deref()))
    .bind(&payload.electrician_notes)
    .bind(&checklist)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    // Auto-suggest 'retire' for Bulldog split_bus lower_bus_main when upgrading to main_breaker
    if source_panel.bus_type == "split_bus" && tp.bus_type == "main_breaker" {
        let lower_mains = sqlx::query_as::<_, BreakerIdRow>(
            "SELECT id FROM breakers WHERE panel_id = ? AND device_role = 'lower_bus_main'",
        )
        .bind(&source_panel.id)
        .fetch_all(&mut *tx)
        .await?;

        for lm in lower_mains {
            sqlx::query(
                r#"
                INSERT INTO upgrade_circuit_mappings (
                    id, upgrade_id, source_breaker_id, target_breaker_id,
                    action, cutover_notes, created_at
                )
                VALUES (?, ?, ?, NULL, 'retire', ?, ?)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&upgrade_id)
            .bind(&lm.id)
            .bind("Auto-retired: split-bus lower-bus main replaced by new panel main breaker.")
            .bind(&now)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    let detail = fetch_upgrade_detail(&state.pool, &upgrade_id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn get(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<UpgradeDetailDto>, AppError> {
    let detail = fetch_upgrade_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn update(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpdateUpgradePayload>,
) -> Result<Json<UpgradeDetailDto>, AppError> {
    let existing = fetch_upgrade_row(&state.pool, &id).await?;
    if existing.status == "completed" {
        return Err(AppError::BadRequest(
            "Completed upgrade plans cannot be edited (use revert if needed)".to_string(),
        ));
    }
    if existing.status == "cancelled" {
        return Err(AppError::BadRequest(
            "Cancelled upgrade plans cannot be edited or re-opened".to_string(),
        ));
    }
    if payload.name.trim().is_empty() {
        return Err(AppError::BadRequest("Upgrade name is required".to_string()));
    }
    validate_max_len(payload.name.trim(), MAX_NAME_LEN, "Upgrade name")?;
    validate_max_len(&payload.electrician_notes, MAX_NOTES_LEN, "Electrician notes")?;
    let checklist = normalize_and_validate_checklist(&payload.checklist_json)?;
    if !matches!(payload.status.as_str(), "draft" | "ready" | "cancelled") {
        return Err(AppError::BadRequest(format!(
            "Invalid upgrade status '{}': must be 'draft', 'ready', or 'cancelled'",
            payload.status
        )));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE panel_upgrades
        SET name = ?, status = ?, target_date = ?, electrician_notes = ?,
            checklist_json = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(payload.name.trim())
    .bind(&payload.status)
    .bind(normalize_opt(payload.target_date.as_deref()))
    .bind(&payload.electrician_notes)
    .bind(&checklist)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let detail = fetch_upgrade_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn delete(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing = sqlx::query_as::<_, PanelUpgradeRow>(
        "SELECT * FROM panel_upgrades WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Upgrade '{id}' not found")))?;
    if existing.status == "completed" {
        return Err(AppError::BadRequest(
            "Completed upgrades cannot be deleted (revert first)".to_string(),
        ));
    }

    let target_panel = sqlx::query_as::<_, crate::models::panel::PanelRow>(
        "SELECT * FROM panels WHERE id = ?",
    )
        .bind(&existing.target_panel_id)
        .fetch_optional(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM panel_upgrades WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM panels WHERE id = ? AND status = 'planned'")
        .bind(&existing.target_panel_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    if let Some(tp) = target_panel
        && let Some(photo) = tp.photo_path
    {
        cleanup_upload_if_unreferenced(&state.pool, &state.config.uploads_dir(), &photo).await;
    }

    Ok(Json(OkResponse { ok: true }))
}

pub async fn upsert_mappings(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertMappingsPayload>,
) -> Result<Json<UpgradeDetailDto>, AppError> {
    if payload.mappings.len() > 500 {
        return Err(AppError::BadRequest(
            "Too many mappings in a single request (max 500)".to_string(),
        ));
    }
    for entry in &payload.mappings {
        validate_max_len(&entry.cutover_notes, MAX_NOTES_LEN, "Cutover notes")?;
    }

    let upgrade = fetch_upgrade_row(&state.pool, &id).await?;
    if matches!(upgrade.status.as_str(), "completed" | "cancelled") {
        return Err(AppError::BadRequest(
            "Cannot edit mappings on a completed or cancelled upgrade".to_string(),
        ));
    }

    let source_ids: HashSet<String> = sqlx::query_as::<_, IdRow>(
        "SELECT id FROM breakers WHERE panel_id = ?",
    )
    .bind(&upgrade.source_panel_id)
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|r| r.id)
    .collect();

    let target_ids: HashSet<String> = sqlx::query_as::<_, IdRow>(
        "SELECT id FROM breakers WHERE panel_id = ?",
    )
    .bind(&upgrade.target_panel_id)
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|r| r.id)
    .collect();

    let mut seen_pairs: HashSet<(&str, Option<&str>)> = HashSet::new();
    let mut retired_sources: HashSet<&str> = HashSet::new();
    let mut non_retired_sources: HashSet<&str> = HashSet::new();

    for entry in &payload.mappings {
        if !source_ids.contains(&entry.source_breaker_id) {
            return Err(AppError::BadRequest(format!(
                "Source breaker '{}' does not belong to this upgrade's source panel",
                entry.source_breaker_id
            )));
        }
        if !matches!(entry.action.as_str(), "move" | "split" | "merge" | "retire") {
            return Err(AppError::BadRequest(format!(
                "Invalid mapping action '{}'",
                entry.action
            )));
        }
        if entry.action == "retire" {
            if entry.target_breaker_id.is_some() {
                return Err(AppError::BadRequest(
                    "Retired mappings must not specify target_breaker_id".to_string(),
                ));
            }
            if !retired_sources.insert(entry.source_breaker_id.as_str()) {
                return Err(AppError::BadRequest(format!(
                    "Duplicate retire mapping for source breaker '{}'",
                    entry.source_breaker_id
                )));
            }
        } else {
            let Some(ref tid) = entry.target_breaker_id else {
                return Err(AppError::BadRequest(format!(
                    "Mapping action '{}' requires target_breaker_id",
                    entry.action
                )));
            };
            if !target_ids.contains(tid) {
                return Err(AppError::BadRequest(format!(
                    "Target breaker '{tid}' does not belong to this upgrade's planned panel"
                )));
            }
            non_retired_sources.insert(entry.source_breaker_id.as_str());
        }
        if !seen_pairs.insert((
            entry.source_breaker_id.as_str(),
            entry.target_breaker_id.as_deref(),
        )) {
            return Err(AppError::BadRequest(format!(
                "Duplicate mapping for source breaker '{}'",
                entry.source_breaker_id
            )));
        }
    }
    for src in &retired_sources {
        if non_retired_sources.contains(src) {
            return Err(AppError::BadRequest(format!(
                "Source breaker '{src}' cannot be both retired and mapped to a target breaker"
            )));
        }
    }

    let touched_sources: HashSet<&str> = payload
        .mappings
        .iter()
        .map(|m| m.source_breaker_id.as_str())
        .collect();

    let now = Utc::now().to_rfc3339();
    let mut tx = state.pool.begin().await?;

    for src_id in touched_sources {
        sqlx::query(
            "DELETE FROM upgrade_circuit_mappings WHERE upgrade_id = ? AND source_breaker_id = ?",
        )
        .bind(&id)
        .bind(src_id)
        .execute(&mut *tx)
        .await?;
    }

    for entry in &payload.mappings {
        sqlx::query(
            r#"
            INSERT INTO upgrade_circuit_mappings (
                id, upgrade_id, source_breaker_id, target_breaker_id,
                action, cutover_notes, created_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&id)
        .bind(&entry.source_breaker_id)
        .bind(&entry.target_breaker_id)
        .bind(&entry.action)
        .bind(&entry.cutover_notes)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE panel_upgrades SET updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    let detail = fetch_upgrade_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn delete_source_mapping(
    State(state): State<AppState>,
    _session: AuthSession,
    Path((id, source_breaker_id)): Path<(String, String)>,
) -> Result<Json<UpgradeDetailDto>, AppError> {
    let upgrade = fetch_upgrade_row(&state.pool, &id).await?;
    if matches!(upgrade.status.as_str(), "completed" | "cancelled") {
        return Err(AppError::BadRequest(
            "Cannot modify a completed or cancelled upgrade".to_string(),
        ));
    }

    sqlx::query(
        "DELETE FROM upgrade_circuit_mappings WHERE upgrade_id = ? AND source_breaker_id = ?",
    )
    .bind(&id)
    .bind(&source_breaker_id)
    .execute(&state.pool)
    .await?;

    let detail = fetch_upgrade_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn upsert_fixture_overrides(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpsertFixtureOverridesPayload>,
) -> Result<Json<UpgradeDetailDto>, AppError> {
    if payload.overrides.len() > 2000 {
        return Err(AppError::BadRequest(
            "Too many fixture overrides in a single request (max 2000)".to_string(),
        ));
    }
    let upgrade = fetch_upgrade_row(&state.pool, &id).await?;
    if matches!(upgrade.status.as_str(), "completed" | "cancelled") {
        return Err(AppError::BadRequest(
            "Cannot modify a completed or cancelled upgrade".to_string(),
        ));
    }

    let target_ids: HashSet<String> = sqlx::query_as::<_, IdRow>(
        "SELECT id FROM breakers WHERE panel_id = ?",
    )
    .bind(&upgrade.target_panel_id)
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|r| r.id)
    .collect();

    let source_fixture_ids: HashSet<String> =
        fetch_source_fixtures(&state.pool, &upgrade.source_panel_id)
            .await?
            .into_iter()
            .map(|f| f.fixture_id)
            .collect();

    let mut tx = state.pool.begin().await?;
    for ov in &payload.overrides {
        if !source_fixture_ids.contains(&ov.fixture_id) {
            return Err(AppError::BadRequest(format!(
                "Fixture '{}' is not linked to a breaker on this upgrade's source panel",
                ov.fixture_id
            )));
        }
        if let Some(ref tid) = ov.target_breaker_id
            && !target_ids.contains(tid)
        {
            return Err(AppError::BadRequest(format!(
                "Override target breaker '{tid}' does not belong to target panel"
            )));
        }

        sqlx::query(
            r#"
            INSERT INTO upgrade_fixture_overrides (upgrade_id, fixture_id, target_breaker_id)
            VALUES (?, ?, ?)
            ON CONFLICT(upgrade_id, fixture_id) DO UPDATE SET
                target_breaker_id = excluded.target_breaker_id
            "#,
        )
        .bind(&id)
        .bind(&ov.fixture_id)
        .bind(&ov.target_breaker_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let detail = fetch_upgrade_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn carry_over_accessory(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<CarryOverAccessoryPayload>,
) -> Result<(StatusCode, Json<AccessoryDto>), AppError> {
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let upgrade = sqlx::query_as::<_, PanelUpgradeRow>("SELECT * FROM panel_upgrades WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Upgrade plan '{id}' not found")))?;

    if matches!(upgrade.status.as_str(), "completed" | "cancelled") {
        return Err(AppError::BadRequest(
            "Cannot modify a completed or cancelled upgrade".to_string(),
        ));
    }

    let source_acc = sqlx::query_as::<_, AccessoryRow>(
        "SELECT * FROM panel_accessories WHERE id = ? AND panel_id = ?",
    )
    .bind(&payload.source_accessory_id)
    .bind(&upgrade.source_panel_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        AppError::BadRequest("Source accessory not found on source panel".to_string())
    })?;

    let existing_clone = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM panel_accessories WHERE panel_id = ? AND source_accessory_id = ?",
    )
    .bind(&upgrade.target_panel_id)
    .bind(&source_acc.id)
    .fetch_one(&mut *tx)
    .await?;
    if existing_clone.count > 0 {
        return Err(AppError::Conflict(
            "This accessory is already carried over to the target panel".to_string(),
        ));
    }

    let target_breaker_id = normalize_opt(payload.target_breaker_id.as_deref());
    if let Some(ref bid) = target_breaker_id {
        let count = sqlx::query_as::<_, CountRow>(
            "SELECT COUNT(*) AS count FROM breakers WHERE id = ? AND panel_id = ?",
        )
        .bind(bid)
        .bind(&upgrade.target_panel_id)
        .fetch_one(&mut *tx)
        .await?
        .count;
        if count == 0 {
            return Err(AppError::BadRequest(
                "Target breaker must belong to the planned target panel".to_string(),
            ));
        }
    }

    let new_id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO panel_accessories (
            id, panel_id, breaker_id, source_accessory_id, accessory_type, name,
            manufacturer, model_number, install_date, health_status,
            last_inspected_date, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&new_id)
    .bind(&upgrade.target_panel_id)
    .bind(&target_breaker_id)
    .bind(&source_acc.id)
    .bind(&source_acc.accessory_type)
    .bind(&source_acc.name)
    .bind(&source_acc.manufacturer)
    .bind(&source_acc.model_number)
    .bind(&source_acc.install_date)
    .bind(&source_acc.health_status)
    .bind(&source_acc.last_inspected_date)
    .bind(&source_acc.notes)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let detail = fetch_panel_detail(&state.pool, &upgrade.target_panel_id).await?;
    let dto = detail
        .accessories
        .into_iter()
        .find(|a| a.id == new_id)
        .ok_or_else(|| AppError::NotFound("Carried-over accessory not found".to_string()))?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn cutover_preview(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<CutoverPreviewDto>, AppError> {
    let preview = build_cutover_preview(&state.pool, &id).await?;
    Ok(Json(preview))
}

pub async fn execute_cutover(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<UpgradeDetailDto>, AppError> {
    let preview = build_cutover_preview(&state.pool, &id).await?;
    if !preview.can_cutover {
        return Err(AppError::Conflict(format!(
            "Cutover blocked: {}",
            preview.blocking_errors.join(" ")
        )));
    }

    let upgrade = fetch_upgrade_row(&state.pool, &id).await?;
    let detail = fetch_upgrade_detail(&state.pool, &id).await?;

    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    execute_cutover_inside_tx(&mut tx, &upgrade, &detail).await?;
    tx.commit().await?;

    let detail = fetch_upgrade_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn revert_cutover(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<UpgradeDetailDto>, AppError> {
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    revert_cutover_inside_tx(&mut tx, &id).await?;
    tx.commit().await?;

    let detail = fetch_upgrade_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

async fn execute_cutover_inside_tx(
    conn: &mut SqliteConnection,
    upgrade: &PanelUpgradeRow,
    detail: &UpgradeDetailDto,
) -> Result<(), AppError> {
    let upgrade_id = upgrade.id.as_str();

    // Re-check upgrade status, panel statuses, breakers, mappings, fixtures, and overrides inside write lock
    let locked_row = sqlx::query_as::<_, IdStatusRow>(
        "SELECT id, status FROM panel_upgrades WHERE id = ?",
    )
    .bind(upgrade_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::NotFound("Upgrade plan not found".to_string()))?;

    let src_row = fetch_panel_row_conn(&mut *conn, &upgrade.source_panel_id).await?;
    let tgt_row = fetch_panel_row_conn(&mut *conn, &upgrade.target_panel_id).await?;

    let mut locked_source_panel = detail.source_panel.clone();
    locked_source_panel.status = src_row.status.clone();
    locked_source_panel.breakers = fetch_panel_breakers_conn(&mut *conn, &src_row).await?;
    let mut locked_target_panel = detail.target_panel.clone();
    locked_target_panel.status = tgt_row.status.clone();
    locked_target_panel.breakers = fetch_panel_breakers_conn(&mut *conn, &tgt_row).await?;

    let mapping_rows = sqlx::query_as::<_, UpgradeMappingRow>(
        "SELECT * FROM upgrade_circuit_mappings WHERE upgrade_id = ? ORDER BY created_at ASC",
    )
    .bind(upgrade_id)
    .fetch_all(&mut *conn)
    .await?;
    let locked_mappings: Vec<UpgradeMappingDto> = mapping_rows
        .into_iter()
        .map(|m| UpgradeMappingDto {
            id: m.id,
            upgrade_id: m.upgrade_id,
            source_breaker_id: m.source_breaker_id,
            target_breaker_id: m.target_breaker_id,
            action: m.action,
            cutover_notes: m.cutover_notes,
            created_at: m.created_at,
        })
        .collect();

    let source_fixtures = fetch_source_fixtures_conn(&mut *conn, &upgrade.source_panel_id).await?;

    let override_rows = sqlx::query_as::<_, UpgradeFixtureOverrideRow>(
        "SELECT * FROM upgrade_fixture_overrides WHERE upgrade_id = ?",
    )
    .bind(upgrade_id)
    .fetch_all(&mut *conn)
    .await?;
    let overrides: HashMap<String, Option<String>> = override_rows
        .into_iter()
        .map(|o| (o.fixture_id, o.target_breaker_id))
        .collect();

    let analysis = compute_upgrade_analysis(
        &locked_row.status,
        &locked_source_panel,
        &locked_target_panel,
        &locked_mappings,
        &source_fixtures,
        &overrides,
    );
    if !analysis.blocking_errors.is_empty() {
        return Err(AppError::Conflict(analysis.blocking_errors.join(" ")));
    }

    // Build snapshot of everything we are about to mutate
    let fixture_breakers: Vec<FixtureBreakerSnapshot> = source_fixtures
        .iter()
        .map(|fx| FixtureBreakerSnapshot {
            fixture_id: fx.fixture_id.clone(),
            breaker_id: Some(fx.breaker_id.clone()),
        })
        .collect();

    let panel_pins = sqlx::query_as::<_, PanelPinIdRow>(
        "SELECT id, linked_panel_id FROM fixtures WHERE linked_panel_id = ?",
    )
    .bind(&upgrade.source_panel_id)
    .fetch_all(&mut *conn)
    .await?;
    let panel_location_pins: Vec<PanelPinSnapshot> = panel_pins
        .into_iter()
        .map(|r| PanelPinSnapshot {
            fixture_id: r.id,
            linked_panel_id: r.linked_panel_id,
        })
        .collect();

    let upstream_feeders = sqlx::query_as::<_, UpstreamFeederQueryRow>(
        "SELECT id, target_panel_id FROM breakers WHERE target_panel_id = ?",
    )
    .bind(&upgrade.source_panel_id)
    .fetch_all(&mut *conn)
    .await?;
    let upstream_feeder_breakers: Vec<UpstreamFeederSnapshot> = upstream_feeders
        .into_iter()
        .map(|r| UpstreamFeederSnapshot {
            breaker_id: r.id,
            target_panel_id: r.target_panel_id,
        })
        .collect();

    let source_subpanel_feeders = sqlx::query_as::<_, UpstreamFeederQueryRow>(
        "SELECT id, target_panel_id FROM breakers WHERE panel_id = ? AND target_panel_id IS NOT NULL",
    )
    .bind(&upgrade.source_panel_id)
    .fetch_all(&mut *conn)
    .await?;
    let cleared_source_feeder_targets: Vec<UpstreamFeederSnapshot> = source_subpanel_feeders
        .iter()
        .map(|r| UpstreamFeederSnapshot {
            breaker_id: r.id.clone(),
            target_panel_id: r.target_panel_id.clone(),
        })
        .collect();

    let mut mappings_by_source: HashMap<&str, Vec<&UpgradeMappingDto>> = HashMap::new();
    for m in &locked_mappings {
        mappings_by_source
            .entry(m.source_breaker_id.as_str())
            .or_default()
            .push(m);
    }

    let target_breaker_map: HashMap<&str, Option<&str>> = detail
        .target_panel
        .breakers
        .iter()
        .map(|b| (b.id.as_str(), b.target_panel_id.as_deref()))
        .collect();

    let mut added_target_subpanel_targets: Vec<UpstreamFeederSnapshot> = Vec::new();
    for src_feeder in &source_subpanel_feeders {
        if let Some(m_list) = mappings_by_source.get(src_feeder.id.as_str()) {
            for m in m_list {
                if let Some(ref tid) = m.target_breaker_id
                    && target_breaker_map.get(tid.as_str()).copied().flatten().is_none()
                {
                    added_target_subpanel_targets.push(UpstreamFeederSnapshot {
                        breaker_id: tid.clone(),
                        target_panel_id: src_feeder.target_panel_id.clone(),
                    });
                }
            }
        }
    }

    let sibling_rows = sqlx::query_as::<_, IdStatusRow>(
        "SELECT id, status FROM panel_upgrades WHERE source_panel_id = ? AND id != ? AND status IN ('draft', 'ready')",
    )
    .bind(&upgrade.source_panel_id)
    .bind(upgrade_id)
    .fetch_all(&mut *conn)
    .await?;
    let cancelled_sibling_upgrade_ids: Vec<(String, String)> = sibling_rows
        .into_iter()
        .map(|r| (r.id, r.status))
        .collect();

    let snapshot = PreCutoverSnapshot {
        source_panel_id: upgrade.source_panel_id.clone(),
        source_panel_prev_status: locked_source_panel.status.clone(),
        target_panel_id: upgrade.target_panel_id.clone(),
        target_panel_prev_status: locked_target_panel.status.clone(),
        upgrade_prev_status: Some(locked_row.status.clone()),
        fixture_breakers,
        panel_location_pins,
        upstream_feeder_breakers,
        cleared_source_feeder_targets,
        added_target_subpanel_targets,
        cancelled_sibling_upgrade_ids,
    };
    let snapshot_json = serde_json::to_string(&snapshot).map_err(AppError::internal)?;
    let now = Utc::now().to_rfc3339();

    // 1. Promote target panel & archive source panel
    sqlx::query("UPDATE panels SET status = 'active', updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&upgrade.target_panel_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE panels SET status = 'archived', updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&upgrade.source_panel_id)
        .execute(&mut *conn)
        .await?;

    // 2. Remap fixtures.breaker_id
    for fx in &source_fixtures {
        let m_list = mappings_by_source
            .get(fx.breaker_id.as_str())
            .cloned()
            .unwrap_or_default();
        let next_breaker_id: Option<String> = if m_list.iter().all(|m| m.action == "retire") {
            None
        } else if m_list.iter().any(|m| m.action == "split") || m_list.len() >= 2 {
            overrides.get(&fx.fixture_id).cloned().flatten()
        } else {
            m_list.first().and_then(|m| m.target_breaker_id.clone())
        };

        sqlx::query("UPDATE fixtures SET breaker_id = ?, updated_at = ? WHERE id = ?")
            .bind(&next_breaker_id)
            .bind(&now)
            .bind(&fx.fixture_id)
            .execute(&mut *conn)
            .await?;
    }

    // 3. Remap panel_location pins (linked_panel_id)
    for pin in &snapshot.panel_location_pins {
        sqlx::query("UPDATE fixtures SET linked_panel_id = ?, updated_at = ? WHERE id = ?")
            .bind(&upgrade.target_panel_id)
            .bind(&now)
            .bind(&pin.fixture_id)
            .execute(&mut *conn)
            .await?;
    }

    // 4. Remap upstream subpanel feeders
    for uf in &snapshot.upstream_feeder_breakers {
        sqlx::query("UPDATE breakers SET target_panel_id = ?, updated_at = ? WHERE id = ?")
            .bind(&upgrade.target_panel_id)
            .bind(&now)
            .bind(&uf.breaker_id)
            .execute(&mut *conn)
            .await?;
    }

    // 5. Transfer downstream subpanel links to mapped target feeder breakers & clear archived source feeders
    for added in &snapshot.added_target_subpanel_targets {
        sqlx::query("UPDATE breakers SET target_panel_id = ?, updated_at = ? WHERE id = ?")
            .bind(&added.target_panel_id)
            .bind(&now)
            .bind(&added.breaker_id)
            .execute(&mut *conn)
            .await?;
    }
    for cleared in &snapshot.cleared_source_feeder_targets {
        sqlx::query("UPDATE breakers SET target_panel_id = NULL, updated_at = ? WHERE id = ?")
            .bind(&now)
            .bind(&cleared.breaker_id)
            .execute(&mut *conn)
            .await?;
    }

    // 6. Cancel sibling drafts
    for (sib_id, _) in &snapshot.cancelled_sibling_upgrade_ids {
        sqlx::query("UPDATE panel_upgrades SET status = 'cancelled', updated_at = ? WHERE id = ?")
            .bind(&now)
            .bind(sib_id)
            .execute(&mut *conn)
            .await?;
    }

    // 7. Mark current upgrade completed with snapshot
    sqlx::query(
        r#"
        UPDATE panel_upgrades
        SET status = 'completed', completed_at = ?, pre_cutover_snapshot_json = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&now)
    .bind(&snapshot_json)
    .bind(&now)
    .bind(upgrade_id)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

async fn revert_cutover_inside_tx(
    conn: &mut SqliteConnection,
    upgrade_id: &str,
) -> Result<(), AppError> {
    let upgrade = sqlx::query_as::<_, PanelUpgradeRow>("SELECT * FROM panel_upgrades WHERE id = ?")
        .bind(upgrade_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Upgrade plan '{upgrade_id}' not found")))?;

    if upgrade.status != "completed" {
        return Err(AppError::BadRequest(
            "Only completed upgrades can be reverted".to_string(),
        ));
    }
    let snapshot_json = upgrade.pre_cutover_snapshot_json.ok_or_else(|| {
        AppError::BadRequest("No pre-cutover snapshot recorded for this upgrade".to_string())
    })?;
    let snapshot: PreCutoverSnapshot =
        serde_json::from_str(&snapshot_json).map_err(|_| {
            AppError::BadRequest("Corrupt pre-cutover snapshot".to_string())
        })?;

    if snapshot.source_panel_id != upgrade.source_panel_id
        || snapshot.target_panel_id != upgrade.target_panel_id
        || snapshot.source_panel_prev_status != "active"
        || snapshot.target_panel_prev_status != "planned"
    {
        return Err(AppError::BadRequest(
            "Pre-cutover snapshot does not match this upgrade plan".to_string(),
        ));
    }
    for (_, prior_status) in &snapshot.cancelled_sibling_upgrade_ids {
        if !matches!(prior_status.as_str(), "draft" | "ready") {
            return Err(AppError::BadRequest(
                "Pre-cutover snapshot contains invalid sibling upgrade status".to_string(),
            ));
        }
    }
    let restored_upgrade_status = match snapshot.upgrade_prev_status.as_deref() {
        None => "draft",
        Some(s @ ("draft" | "ready")) => s,
        Some(_) => {
            return Err(AppError::BadRequest(
                "Pre-cutover snapshot contains invalid upgrade status".to_string(),
            ));
        }
    };

    // Prevent reverting if post-cutover live references would be left pointing at a 'planned' panel
    let snap_fixture_ids: HashSet<&str> = snapshot
        .fixture_breakers
        .iter()
        .map(|f| f.fixture_id.as_str())
        .collect();
    let current_target_fixtures = sqlx::query_as::<_, IdRow>(
        r#"
        SELECT fx.id
        FROM fixtures fx
        JOIN breakers b ON b.id = fx.breaker_id
        WHERE b.panel_id = ?
        "#,
    )
    .bind(&snapshot.target_panel_id)
    .fetch_all(&mut *conn)
    .await?;
    let extra_fixtures = current_target_fixtures
        .iter()
        .filter(|r| !snap_fixture_ids.contains(r.id.as_str()))
        .count();
    if extra_fixtures > 0 {
        return Err(AppError::Conflict(format!(
            "Cannot revert: {extra_fixtures} fixture(s) were linked to the promoted panel after cutover. Unlink or reassign them first."
        )));
    }

    let snap_pin_ids: HashSet<&str> = snapshot
        .panel_location_pins
        .iter()
        .map(|p| p.fixture_id.as_str())
        .collect();
    let current_target_pins =
        sqlx::query_as::<_, IdRow>("SELECT id FROM fixtures WHERE linked_panel_id = ?")
            .bind(&snapshot.target_panel_id)
            .fetch_all(&mut *conn)
            .await?;
    let extra_pins = current_target_pins
        .iter()
        .filter(|r| !snap_pin_ids.contains(r.id.as_str()))
        .count();
    if extra_pins > 0 {
        return Err(AppError::Conflict(format!(
            "Cannot revert: {extra_pins} panel location pin(s) were linked to the promoted panel after cutover. Unlink them first."
        )));
    }

    let snap_feeder_ids: HashSet<&str> = snapshot
        .upstream_feeder_breakers
        .iter()
        .map(|u| u.breaker_id.as_str())
        .collect();
    let current_target_feeders =
        sqlx::query_as::<_, IdRow>("SELECT id FROM breakers WHERE target_panel_id = ?")
            .bind(&snapshot.target_panel_id)
            .fetch_all(&mut *conn)
            .await?;
    let extra_feeders = current_target_feeders
        .iter()
        .filter(|r| !snap_feeder_ids.contains(r.id.as_str()))
        .count();
    if extra_feeders > 0 {
        return Err(AppError::Conflict(format!(
            "Cannot revert: {extra_feeders} upstream feeder breaker(s) were linked to the promoted panel after cutover. Unlink them first."
        )));
    }

    let now = Utc::now().to_rfc3339();

    sqlx::query("UPDATE panels SET status = ?, updated_at = ? WHERE id = ?")
        .bind(&snapshot.source_panel_prev_status)
        .bind(&now)
        .bind(&snapshot.source_panel_id)
        .execute(&mut *conn)
        .await?;

    sqlx::query("UPDATE panels SET status = ?, updated_at = ? WHERE id = ?")
        .bind(&snapshot.target_panel_prev_status)
        .bind(&now)
        .bind(&snapshot.target_panel_id)
        .execute(&mut *conn)
        .await?;

    for fb in &snapshot.fixture_breakers {
        sqlx::query("UPDATE fixtures SET breaker_id = ?, updated_at = ? WHERE id = ?")
            .bind(&fb.breaker_id)
            .bind(&now)
            .bind(&fb.fixture_id)
            .execute(&mut *conn)
            .await?;
    }

    for pin in &snapshot.panel_location_pins {
        sqlx::query("UPDATE fixtures SET linked_panel_id = ?, updated_at = ? WHERE id = ?")
            .bind(&pin.linked_panel_id)
            .bind(&now)
            .bind(&pin.fixture_id)
            .execute(&mut *conn)
            .await?;
    }

    for uf in &snapshot.upstream_feeder_breakers {
        sqlx::query("UPDATE breakers SET target_panel_id = ?, updated_at = ? WHERE id = ?")
            .bind(&uf.target_panel_id)
            .bind(&now)
            .bind(&uf.breaker_id)
            .execute(&mut *conn)
            .await?;
    }

    for added in &snapshot.added_target_subpanel_targets {
        sqlx::query("UPDATE breakers SET target_panel_id = NULL, updated_at = ? WHERE id = ?")
            .bind(&now)
            .bind(&added.breaker_id)
            .execute(&mut *conn)
            .await?;
    }

    for cleared in &snapshot.cleared_source_feeder_targets {
        sqlx::query("UPDATE breakers SET target_panel_id = ?, updated_at = ? WHERE id = ?")
            .bind(&cleared.target_panel_id)
            .bind(&now)
            .bind(&cleared.breaker_id)
            .execute(&mut *conn)
            .await?;
    }

    for (sib_id, prior_status) in &snapshot.cancelled_sibling_upgrade_ids {
        sqlx::query("UPDATE panel_upgrades SET status = ?, updated_at = ? WHERE id = ?")
            .bind(prior_status)
            .bind(&now)
            .bind(sib_id)
            .execute(&mut *conn)
            .await?;
    }

    sqlx::query(
        r#"
        UPDATE panel_upgrades
        SET status = ?, completed_at = NULL, pre_cutover_snapshot_json = NULL, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(restored_upgrade_status)
    .bind(&now)
    .bind(upgrade_id)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

async fn build_cutover_preview(
    pool: &SqlitePool,
    upgrade_id: &str,
) -> Result<CutoverPreviewDto, AppError> {
    let upgrade = fetch_upgrade_row(pool, upgrade_id).await?;
    let detail = fetch_upgrade_detail(pool, upgrade_id).await?;
    let source_fixtures = fetch_source_fixtures(pool, &upgrade.source_panel_id).await?;

    let override_rows = sqlx::query_as::<_, UpgradeFixtureOverrideRow>(
        "SELECT * FROM upgrade_fixture_overrides WHERE upgrade_id = ?",
    )
    .bind(upgrade_id)
    .fetch_all(pool)
    .await?;
    let overrides: HashMap<String, Option<String>> = override_rows
        .into_iter()
        .map(|o| (o.fixture_id, o.target_breaker_id))
        .collect();

    let analysis = compute_upgrade_analysis(
        &upgrade.status,
        &detail.source_panel,
        &detail.target_panel,
        &detail.mappings,
        &source_fixtures,
        &overrides,
    );

    let mut mappings_by_source: HashMap<&str, Vec<&UpgradeMappingDto>> = HashMap::new();
    for m in &detail.mappings {
        mappings_by_source
            .entry(m.source_breaker_id.as_str())
            .or_default()
            .push(m);
    }

    let mut fixtures_remapped = 0usize;
    let mut fixtures_unassigned = 0usize;
    for fx in &source_fixtures {
        let m_list = mappings_by_source
            .get(fx.breaker_id.as_str())
            .cloned()
            .unwrap_or_default();
        if m_list.iter().all(|m| m.action == "retire") {
            fixtures_unassigned += 1;
        } else if m_list.iter().any(|m| m.action == "split") || m_list.len() >= 2 {
            if overrides.get(&fx.fixture_id).cloned().flatten().is_some() {
                fixtures_remapped += 1;
            } else {
                fixtures_unassigned += 1;
            }
        } else if m_list.first().and_then(|m| m.target_breaker_id.as_ref()).is_some() {
            fixtures_remapped += 1;
        }
    }

    let panel_pins_remapped = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM fixtures WHERE linked_panel_id = ?",
    )
    .bind(&upgrade.source_panel_id)
    .fetch_one(pool)
    .await?
    .count as usize;

    let upstream_feeders_remapped = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM breakers WHERE target_panel_id = ?",
    )
    .bind(&upgrade.source_panel_id)
    .fetch_one(pool)
    .await?
    .count as usize;

    let downstream_subpanels_transferred = detail
        .source_panel
        .breakers
        .iter()
        .filter(|b| b.target_panel_id.is_some())
        .filter(|b| {
            mappings_by_source
                .get(b.id.as_str())
                .is_some_and(|ms| ms.iter().any(|m| m.target_breaker_id.is_some()))
        })
        .count();

    let sibling_drafts_cancelled = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM panel_upgrades WHERE source_panel_id = ? AND id != ? AND status IN ('draft', 'ready')",
    )
    .bind(&upgrade.source_panel_id)
    .bind(upgrade_id)
    .fetch_one(pool)
    .await?
    .count as usize;

    Ok(CutoverPreviewDto {
        upgrade_id: upgrade.id,
        can_cutover: analysis.blocking_errors.is_empty(),
        blocking_errors: analysis.blocking_errors,
        warnings: analysis.warnings,
        impact: CutoverImpactDto {
            fixtures_remapped,
            fixtures_unassigned,
            panel_pins_remapped,
            upstream_feeders_remapped,
            downstream_subpanels_transferred,
            sibling_drafts_cancelled,
        },
    })
}

async fn fetch_upgrade_row(pool: &SqlitePool, id: &str) -> Result<PanelUpgradeRow, AppError> {
    sqlx::query_as::<_, PanelUpgradeRow>("SELECT * FROM panel_upgrades WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Upgrade plan '{id}' not found")))
}

async fn fetch_source_fixtures(
    pool: &SqlitePool,
    source_panel_id: &str,
) -> Result<Vec<SourceFixtureRef>, AppError> {
    let mut conn = pool.acquire().await?;
    fetch_source_fixtures_conn(&mut conn, source_panel_id).await
}

async fn fetch_source_fixtures_conn(
    conn: &mut SqliteConnection,
    source_panel_id: &str,
) -> Result<Vec<SourceFixtureRef>, AppError> {
    let rows = sqlx::query_as::<_, SourceFixtureQueryRow>(
        r#"
        SELECT fx.id AS fixture_id, fx.name AS fixture_name, fl.name AS floor_name,
               r.name AS room_name, fx.breaker_id
        FROM fixtures fx
        JOIN floors fl ON fl.id = fx.floor_id
        LEFT JOIN rooms r ON r.id = fx.room_id
        JOIN breakers b ON b.id = fx.breaker_id
        WHERE b.panel_id = ?
        ORDER BY fl.level_order ASC, fx.name ASC
        "#,
    )
    .bind(source_panel_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| SourceFixtureRef {
            fixture_id: r.fixture_id,
            fixture_name: r.fixture_name,
            floor_name: r.floor_name,
            room_name: r.room_name,
            breaker_id: r.breaker_id,
        })
        .collect())
}

pub async fn fetch_upgrade_detail(
    pool: &SqlitePool,
    upgrade_id: &str,
) -> Result<UpgradeDetailDto, AppError> {
    let row = fetch_upgrade_row(pool, upgrade_id).await?;
    let source_panel = fetch_panel_detail(pool, &row.source_panel_id).await?;
    let target_panel = fetch_panel_detail(pool, &row.target_panel_id).await?;

    let mapping_rows = sqlx::query_as::<_, UpgradeMappingRow>(
        "SELECT * FROM upgrade_circuit_mappings WHERE upgrade_id = ? ORDER BY created_at ASC",
    )
    .bind(&row.id)
    .fetch_all(pool)
    .await?;

    let mappings: Vec<UpgradeMappingDto> = mapping_rows
        .into_iter()
        .map(|m| UpgradeMappingDto {
            id: m.id,
            upgrade_id: m.upgrade_id,
            source_breaker_id: m.source_breaker_id,
            target_breaker_id: m.target_breaker_id,
            action: m.action,
            cutover_notes: m.cutover_notes,
            created_at: m.created_at,
        })
        .collect();

    let source_fixtures = fetch_source_fixtures(pool, &row.source_panel_id).await?;
    let override_rows = sqlx::query_as::<_, UpgradeFixtureOverrideRow>(
        "SELECT * FROM upgrade_fixture_overrides WHERE upgrade_id = ?",
    )
    .bind(&row.id)
    .fetch_all(pool)
    .await?;
    let overrides: HashMap<String, Option<String>> = override_rows
        .into_iter()
        .map(|o| (o.fixture_id, o.target_breaker_id))
        .collect();

    let analysis = compute_upgrade_analysis(
        &row.status,
        &source_panel,
        &target_panel,
        &mappings,
        &source_fixtures,
        &overrides,
    );

    Ok(UpgradeDetailDto {
        id: row.id,
        name: row.name,
        status: row.status,
        target_date: row.target_date,
        electrician_notes: row.electrician_notes,
        checklist_json: row.checklist_json,
        has_revert_snapshot: row.pre_cutover_snapshot_json.is_some(),
        completed_at: row.completed_at,
        source_panel,
        target_panel,
        mappings,
        unmapped_source_breaker_ids: analysis.unmapped_source_breaker_ids,
        split_fixtures: analysis.split_fixtures,
        warnings: analysis.warnings,
        bom: analysis.bom,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn normalize_and_validate_checklist(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    let normalized = if trimmed.is_empty() {
        "{}".to_string()
    } else {
        trimmed.to_string()
    };
    validate_checklist_json(&normalized)?;
    Ok(normalized)
}
