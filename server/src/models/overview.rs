use serde::Serialize;
use sqlx::FromRow;

use crate::models::asset::AssetDto;
use crate::models::maintenance::MaintenanceTaskDto;
use crate::models::project::ProjectSummaryDto;

#[derive(Debug, Serialize)]
pub struct OverviewMaintenanceDto {
    pub active_count: i64,
    pub overdue_count: i64,
    pub due_soon_count: i64,
    pub overdue_tasks: Vec<MaintenanceTaskDto>,
    pub upcoming_tasks: Vec<MaintenanceTaskDto>,
}

#[derive(Debug, Serialize)]
pub struct OverviewProjectsDto {
    pub active_count: i64,
    pub total_budget_cents: i64,
    pub total_spent_cents: i64,
    pub active_projects: Vec<ProjectSummaryDto>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct OverviewAccessoryAlertDto {
    pub id: String,
    pub panel_id: String,
    pub panel_name: String,
    pub name: String,
    pub accessory_type: String,
    pub health_status: String,
    pub last_inspected_date: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OverviewElectricalDto {
    pub panel_count: i64,
    pub active_upgrade_count: i64,
    pub replace_accessories: Vec<OverviewAccessoryAlertDto>,
}

#[derive(Debug, Serialize)]
pub struct OverviewAssetsDto {
    pub active_count: i64,
    pub needs_repair_count: i64,
    pub expiring_warranties: Vec<AssetDto>,
}

#[derive(Debug, Serialize)]
pub struct OverviewResponseDto {
    pub today: String,
    pub maintenance: OverviewMaintenanceDto,
    pub projects: OverviewProjectsDto,
    pub assets: OverviewAssetsDto,
    pub electrical: OverviewElectricalDto,
}
