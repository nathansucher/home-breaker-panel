use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct MaintenanceTaskRow {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub priority: String,
    pub status: String,
    pub schedule_type: String,
    pub interval_value: Option<i64>,
    pub interval_unit: Option<String>,
    pub anchor_mode: String,
    pub next_due_date: Option<String>,
    pub last_completed_at: Option<String>,
    pub estimated_minutes: Option<i64>,
    pub estimated_cost_cents: Option<i64>,
    pub consumables_notes: String,
    pub floor_id: Option<String>,
    pub room_id: Option<String>,
    pub fixture_id: Option<String>,
    pub panel_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct MaintenanceTaskDto {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub priority: String,
    pub status: String,
    pub schedule_type: String,
    pub interval_value: Option<i64>,
    pub interval_unit: Option<String>,
    pub anchor_mode: String,
    pub next_due_date: Option<String>,
    pub last_completed_at: Option<String>,
    pub estimated_minutes: Option<i64>,
    pub estimated_cost_cents: Option<i64>,
    pub consumables_notes: String,
    pub floor_id: Option<String>,
    pub floor_name: Option<String>,
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub fixture_id: Option<String>,
    pub fixture_name: Option<String>,
    pub panel_id: Option<String>,
    pub panel_name: Option<String>,
    pub asset_id: Option<String>,
    pub asset_name: Option<String>,
    pub log_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct MaintenanceLogDto {
    pub id: String,
    pub task_id: String,
    pub completed_at: String,
    pub performed_by: String,
    pub actual_cost_cents: Option<i64>,
    pub duration_minutes: Option<i64>,
    pub notes: String,
    pub photo_path: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct MaintenanceTaskDetailDto {
    pub task: MaintenanceTaskDto,
    pub logs: Vec<MaintenanceLogDto>,
}

#[derive(Debug, Serialize)]
pub struct CompleteMaintenanceResponse {
    pub task: MaintenanceTaskDto,
    pub log: MaintenanceLogDto,
}

#[derive(Debug, Deserialize)]
pub struct MaintenanceListQuery {
    pub status: Option<String>,
    pub category: Option<String>,
    pub room_id: Option<String>,
    pub panel_id: Option<String>,
}

fn default_category() -> String {
    "general".to_string()
}

fn default_priority() -> String {
    "normal".to_string()
}

fn default_status() -> String {
    "active".to_string()
}

fn default_schedule_type() -> String {
    "interval".to_string()
}

fn default_anchor_mode() -> String {
    "completion".to_string()
}

#[derive(Debug, Deserialize)]
pub struct UpsertMaintenanceTaskPayload {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default = "default_schedule_type")]
    pub schedule_type: String,
    pub interval_value: Option<i64>,
    pub interval_unit: Option<String>,
    #[serde(default = "default_anchor_mode")]
    pub anchor_mode: String,
    pub next_due_date: Option<String>,
    pub estimated_minutes: Option<i64>,
    pub estimated_cost_cents: Option<i64>,
    #[serde(default)]
    pub consumables_notes: String,
    pub floor_id: Option<String>,
    pub room_id: Option<String>,
    pub fixture_id: Option<String>,
    pub panel_id: Option<String>,
    pub asset_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CompleteMaintenancePayload {
    pub completed_at: Option<String>,
    #[serde(default)]
    pub performed_by: String,
    pub actual_cost_cents: Option<i64>,
    pub duration_minutes: Option<i64>,
    #[serde(default)]
    pub notes: String,
}
