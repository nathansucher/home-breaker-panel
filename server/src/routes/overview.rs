use axum::extract::{Query, State};
use axum::Json;
use chrono::{Days, Utc};
use serde::Deserialize;
use sqlx::FromRow;

use crate::auth::AuthSession;
use crate::domain::maintenance_schedule::validate_iso_date;
use crate::error::AppError;
use crate::models::asset::AssetDto;
use crate::models::maintenance::MaintenanceTaskDto;
use crate::models::overview::{
    OverviewAccessoryAlertDto, OverviewAssetsDto, OverviewElectricalDto, OverviewMaintenanceDto,
    OverviewProjectsDto, OverviewResponseDto,
};
use crate::models::project::ProjectSummaryDto;
use crate::AppState;

#[derive(Debug, FromRow)]
struct CountRow {
    count: i64,
}

#[derive(Debug, FromRow)]
struct BudgetRow {
    total_budget_cents: i64,
    total_spent_cents: i64,
}

#[derive(Debug, Deserialize)]
pub struct OverviewQuery {
    pub today: Option<String>,
}

pub async fn get_overview(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<OverviewQuery>,
) -> Result<Json<OverviewResponseDto>, AppError> {
    let today_date = match query.today.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => validate_iso_date(raw, "today")?,
        None => Utc::now().date_naive(),
    };
    let today = today_date.format("%Y-%m-%d").to_string();
    let soon_date = today_date
        .checked_add_days(Days::new(14))
        .unwrap_or(today_date)
        .format("%Y-%m-%d")
        .to_string();

    let active_maint = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM maintenance_tasks WHERE status = 'active'",
    )
    .fetch_one(&state.pool)
    .await?
    .count;

    let overdue_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM maintenance_tasks WHERE status = 'active' AND next_due_date IS NOT NULL AND next_due_date < ?",
    )
    .bind(&today)
    .fetch_one(&state.pool)
    .await?
    .count;

    let due_soon_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM maintenance_tasks WHERE status = 'active' AND next_due_date IS NOT NULL AND next_due_date >= ? AND next_due_date <= ?",
    )
    .bind(&today)
    .bind(&soon_date)
    .fetch_one(&state.pool)
    .await?
    .count;

    let overdue_tasks = sqlx::query_as::<_, MaintenanceTaskDto>(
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
        WHERE t.status = 'active' AND t.next_due_date IS NOT NULL AND t.next_due_date < ?
        ORDER BY t.next_due_date ASC
        LIMIT 8
        "#,
    )
    .bind(&today)
    .fetch_all(&state.pool)
    .await?;

    let upcoming_tasks = sqlx::query_as::<_, MaintenanceTaskDto>(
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
        WHERE t.status = 'active' AND t.next_due_date IS NOT NULL AND t.next_due_date >= ? AND t.next_due_date <= ?
        ORDER BY t.next_due_date ASC
        LIMIT 8
        "#,
    )
    .bind(&today)
    .bind(&soon_date)
    .fetch_all(&state.pool)
    .await?;

    let active_projects_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM projects WHERE status IN ('planning', 'in_progress', 'on_hold')",
    )
    .fetch_one(&state.pool)
    .await?
    .count;

    let budget_totals = sqlx::query_as::<_, BudgetRow>(
        r#"
        SELECT
            COALESCE(SUM(COALESCE(p.budget_cents, 0)), 0) AS total_budget_cents,
            COALESCE((
                SELECT SUM(pe.amount_cents)
                FROM project_expenses pe
                JOIN projects p2 ON p2.id = pe.project_id
                WHERE p2.status IN ('planning', 'in_progress', 'on_hold')
                  AND pe.status IN ('purchased', 'ordered')
            ), 0) AS total_spent_cents
        FROM projects p
        WHERE p.status IN ('planning', 'in_progress', 'on_hold')
        "#,
    )
    .fetch_one(&state.pool)
    .await?;

    let active_projects = sqlx::query_as::<_, ProjectSummaryDto>(
        r#"
        SELECT
            p.id, p.title, p.description, p.category, p.status, p.priority,
            p.budget_cents, p.target_start_date, p.target_end_date, p.completed_at,
            p.contractor_name, p.contractor_contact, p.permit_number, p.permit_status,
            p.floor_id, fl.name AS floor_name,
            p.room_id, r.name AS room_name,
            p.panel_upgrade_id, pu.name AS panel_upgrade_name,
            p.notes,
            (SELECT COUNT(*) FROM project_tasks pt WHERE pt.project_id = p.id) AS task_count,
            (SELECT COUNT(*) FROM project_tasks pt WHERE pt.project_id = p.id AND pt.is_completed = 1) AS completed_task_count,
            COALESCE((SELECT SUM(pe.amount_cents) FROM project_expenses pe WHERE pe.project_id = p.id AND pe.status IN ('purchased', 'ordered')), 0) AS spent_cents,
            COALESCE((SELECT SUM(pe.amount_cents) FROM project_expenses pe WHERE pe.project_id = p.id AND pe.status = 'planned'), 0) AS planned_cents,
            COALESCE((SELECT SUM(pe.amount_cents) FROM project_expenses pe WHERE pe.project_id = p.id AND pe.status = 'quoted'), 0) AS quoted_cents,
            (SELECT COUNT(*) FROM project_photos pp WHERE pp.project_id = p.id) AS photo_count,
            p.created_at, p.updated_at
        FROM projects p
        LEFT JOIN floors fl ON fl.id = p.floor_id
        LEFT JOIN rooms r ON r.id = p.room_id
        LEFT JOIN panel_upgrades pu ON pu.id = p.panel_upgrade_id
        WHERE p.status IN ('planning', 'in_progress', 'on_hold')
        ORDER BY CASE p.status WHEN 'in_progress' THEN 0 WHEN 'planning' THEN 1 ELSE 2 END ASC,
                 p.updated_at DESC
        LIMIT 6
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let panel_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM panels WHERE status = 'active'",
    )
    .fetch_one(&state.pool)
    .await?
    .count;

    let active_upgrade_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM panel_upgrades WHERE status IN ('draft', 'ready')",
    )
    .fetch_one(&state.pool)
    .await?
    .count;

    let replace_accessories = sqlx::query_as::<_, OverviewAccessoryAlertDto>(
        r#"
        SELECT pa.id, pa.panel_id, p.name AS panel_name, pa.name,
               pa.accessory_type, pa.health_status, pa.last_inspected_date
        FROM panel_accessories pa
        JOIN panels p ON p.id = pa.panel_id
        WHERE pa.health_status = 'replace' AND p.status = 'active'
        ORDER BY p.name ASC, pa.name ASC
        LIMIT 10
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let warranty_cutoff = today_date
        .checked_add_days(Days::new(60))
        .unwrap_or(today_date)
        .format("%Y-%m-%d")
        .to_string();

    let active_assets_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM assets WHERE status != 'retired'",
    )
    .fetch_one(&state.pool)
    .await?
    .count;

    let needs_repair_count = sqlx::query_as::<_, CountRow>(
        "SELECT COUNT(*) AS count FROM assets WHERE status = 'needs_repair'",
    )
    .fetch_one(&state.pool)
    .await?
    .count;

    let expiring_warranties = sqlx::query_as::<_, AssetDto>(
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
        WHERE a.status != 'retired'
          AND a.warranty_expires_date IS NOT NULL
          AND a.warranty_expires_date >= ?
          AND a.warranty_expires_date <= ?
        ORDER BY a.warranty_expires_date ASC
        LIMIT 8
        "#,
    )
    .bind(&today)
    .bind(&warranty_cutoff)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(OverviewResponseDto {
        today,
        maintenance: OverviewMaintenanceDto {
            active_count: active_maint,
            overdue_count,
            due_soon_count,
            overdue_tasks,
            upcoming_tasks,
        },
        projects: OverviewProjectsDto {
            active_count: active_projects_count,
            total_budget_cents: budget_totals.total_budget_cents,
            total_spent_cents: budget_totals.total_spent_cents,
            active_projects,
        },
        assets: OverviewAssetsDto {
            active_count: active_assets_count,
            needs_repair_count,
            expiring_warranties,
        },
        electrical: OverviewElectricalDto {
            panel_count,
            active_upgrade_count,
            replace_accessories,
        },
    }))
}
