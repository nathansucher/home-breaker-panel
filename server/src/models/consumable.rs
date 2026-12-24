use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub const VALID_CONSUMABLE_CATEGORIES: &[&str] = &[
    "hvac_filter",
    "light_bulb",
    "battery",
    "water_filter",
    "salt_chemical",
    "belt_part",
    "other",
];

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct ConsumableRow {
    pub id: String,
    pub name: String,
    pub category: String,
    pub part_spec: String,
    pub brand: String,
    pub quantity_on_hand: i64,
    pub reorder_threshold: i64,
    pub unit_cost_cents: Option<i64>,
    pub purchase_url: String,
    pub asset_id: Option<String>,
    pub asset_name: Option<String>,
    pub maintenance_task_id: Option<String>,
    pub maintenance_task_title: Option<String>,
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub last_restocked_at: Option<String>,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConsumableDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub part_spec: String,
    pub brand: String,
    pub quantity_on_hand: i64,
    pub reorder_threshold: i64,
    pub is_low_stock: bool,
    pub unit_cost_cents: Option<i64>,
    pub purchase_url: String,
    pub asset_id: Option<String>,
    pub asset_name: Option<String>,
    pub maintenance_task_id: Option<String>,
    pub maintenance_task_title: Option<String>,
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub last_restocked_at: Option<String>,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

impl From<ConsumableRow> for ConsumableDto {
    fn from(r: ConsumableRow) -> Self {
        let is_low_stock = r.quantity_on_hand <= r.reorder_threshold;
        Self {
            id: r.id,
            name: r.name,
            category: r.category,
            part_spec: r.part_spec,
            brand: r.brand,
            quantity_on_hand: r.quantity_on_hand,
            reorder_threshold: r.reorder_threshold,
            is_low_stock,
            unit_cost_cents: r.unit_cost_cents,
            purchase_url: r.purchase_url,
            asset_id: r.asset_id,
            asset_name: r.asset_name,
            maintenance_task_id: r.maintenance_task_id,
            maintenance_task_title: r.maintenance_task_title,
            room_id: r.room_id,
            room_name: r.room_name,
            last_restocked_at: r.last_restocked_at,
            notes: r.notes,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ConsumableListQuery {
    pub category: Option<String>,
    pub low_stock: Option<String>,
    pub asset_id: Option<String>,
    pub maintenance_task_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertConsumablePayload {
    pub name: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub part_spec: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub quantity_on_hand: i64,
    #[serde(default = "default_reorder")]
    pub reorder_threshold: i64,
    pub unit_cost_cents: Option<i64>,
    #[serde(default)]
    pub purchase_url: String,
    pub asset_id: Option<String>,
    pub maintenance_task_id: Option<String>,
    pub room_id: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub struct AdjustConsumablePayload {
    pub delta: i64,
}

fn default_category() -> String {
    "other".to_string()
}

fn default_reorder() -> i64 {
    1
}
