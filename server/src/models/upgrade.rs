use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::models::panel::{AccessoryDto, PanelDetailDto, UpsertPanelPayload};

#[derive(Debug, Clone, FromRow)]
pub struct PanelUpgradeRow {
    pub id: String,
    pub name: String,
    pub source_panel_id: String,
    pub target_panel_id: String,
    pub status: String,
    pub target_date: Option<String>,
    pub electrician_notes: String,
    pub checklist_json: String,
    pub pre_cutover_snapshot_json: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct UpgradeMappingRow {
    pub id: String,
    pub upgrade_id: String,
    pub source_breaker_id: String,
    pub target_breaker_id: Option<String>,
    pub action: String,
    pub cutover_notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct UpgradeFixtureOverrideRow {
    pub upgrade_id: String,
    pub fixture_id: String,
    pub target_breaker_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpgradeSummaryDto {
    pub id: String,
    pub name: String,
    pub source_panel_id: String,
    pub source_panel_name: String,
    pub target_panel_id: String,
    pub target_panel_name: String,
    pub status: String,
    pub target_date: Option<String>,
    pub total_source_breakers: usize,
    pub mapped_source_breakers: usize,
    pub unmapped_source_breakers: usize,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpgradeMappingDto {
    pub id: String,
    pub upgrade_id: String,
    pub source_breaker_id: String,
    pub target_breaker_id: Option<String>,
    pub action: String,
    pub cutover_notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpgradeWarning {
    pub severity: String, // "warning" | "info"
    pub code: String,
    pub source_breaker_id: Option<String>,
    pub target_breaker_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BomBreakerGroup {
    pub poles: i64,
    pub amperage: Option<i64>,
    pub protection_type: String,
    pub device_role: String,
    pub quantity: usize,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BomDto {
    pub target_panel_name: String,
    pub target_manufacturer: String,
    pub target_model_number: String,
    pub main_amperage: Option<i64>,
    pub total_slots: i64,
    pub plug_on_neutral: bool,
    pub breaker_groups: Vec<BomBreakerGroup>,
    pub filler_plate_count: usize,
    pub spare_breaker_count: usize,
    pub new_accessories: Vec<AccessoryDto>,
    pub carried_over_accessories: Vec<AccessoryDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitFixtureItem {
    pub fixture_id: String,
    pub fixture_name: String,
    pub floor_name: String,
    pub room_name: Option<String>,
    pub source_breaker_id: String,
    pub source_breaker_label: String,
    pub candidate_target_breaker_ids: Vec<String>,
    pub assigned_target_breaker_id: Option<String>,
    pub is_explicitly_set: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CutoverImpactDto {
    pub fixtures_remapped: usize,
    pub fixtures_unassigned: usize,
    pub panel_pins_remapped: usize,
    pub upstream_feeders_remapped: usize,
    pub downstream_subpanels_transferred: usize,
    pub sibling_drafts_cancelled: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CutoverPreviewDto {
    pub upgrade_id: String,
    pub can_cutover: bool,
    pub blocking_errors: Vec<String>,
    pub warnings: Vec<UpgradeWarning>,
    pub impact: CutoverImpactDto,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpgradeDetailDto {
    pub id: String,
    pub name: String,
    pub status: String,
    pub target_date: Option<String>,
    pub electrician_notes: String,
    pub checklist_json: String,
    pub has_revert_snapshot: bool,
    pub completed_at: Option<String>,
    pub source_panel: PanelDetailDto,
    pub target_panel: PanelDetailDto,
    pub mappings: Vec<UpgradeMappingDto>,
    pub unmapped_source_breaker_ids: Vec<String>,
    pub split_fixtures: Vec<SplitFixtureItem>,
    pub warnings: Vec<UpgradeWarning>,
    pub bom: BomDto,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixtureBreakerSnapshot {
    pub fixture_id: String,
    pub breaker_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelPinSnapshot {
    pub fixture_id: String,
    pub linked_panel_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpstreamFeederSnapshot {
    pub breaker_id: String,
    pub target_panel_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreCutoverSnapshot {
    pub source_panel_id: String,
    pub source_panel_prev_status: String,
    pub target_panel_id: String,
    pub target_panel_prev_status: String,
    #[serde(default)]
    pub upgrade_prev_status: Option<String>,
    pub fixture_breakers: Vec<FixtureBreakerSnapshot>,
    pub panel_location_pins: Vec<PanelPinSnapshot>,
    pub upstream_feeder_breakers: Vec<UpstreamFeederSnapshot>,
    pub cleared_source_feeder_targets: Vec<UpstreamFeederSnapshot>,
    pub added_target_subpanel_targets: Vec<UpstreamFeederSnapshot>,
    pub cancelled_sibling_upgrade_ids: Vec<(String, String)>, // (upgrade_id, prior_status)
}

#[derive(Debug, Deserialize)]
pub struct CreateUpgradePayload {
    pub name: String,
    pub source_panel_id: String,
    pub target_date: Option<String>,
    #[serde(default)]
    pub electrician_notes: String,
    #[serde(default = "default_checklist")]
    pub checklist_json: String,
    pub target_panel: UpsertPanelPayload,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUpgradePayload {
    pub name: String,
    pub status: String,
    pub target_date: Option<String>,
    #[serde(default)]
    pub electrician_notes: String,
    #[serde(default = "default_checklist")]
    pub checklist_json: String,
}

#[derive(Debug, Deserialize)]
pub struct MappingEntryInput {
    pub source_breaker_id: String,
    pub target_breaker_id: Option<String>,
    pub action: String, // "move" | "split" | "merge" | "retire"
    #[serde(default)]
    pub cutover_notes: String,
}

#[derive(Debug, Deserialize)]
pub struct UpsertMappingsPayload {
    pub mappings: Vec<MappingEntryInput>,
}

#[derive(Debug, Deserialize)]
pub struct FixtureOverrideInput {
    pub fixture_id: String,
    pub target_breaker_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertFixtureOverridesPayload {
    pub overrides: Vec<FixtureOverrideInput>,
}

#[derive(Debug, Deserialize)]
pub struct CarryOverAccessoryPayload {
    pub source_accessory_id: String,
    pub target_breaker_id: Option<String>,
}

fn default_checklist() -> String {
    "{}".to_string()
}
