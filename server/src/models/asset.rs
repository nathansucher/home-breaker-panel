use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub const VALID_ASSET_CATEGORIES: &[&str] = &[
    "hvac",
    "plumbing",
    "appliance",
    "electrical",
    "exterior",
    "network",
    "safety",
    "tool",
    "other",
];

pub const VALID_ASSET_STATUSES: &[&str] = &["active", "needs_repair", "retired"];

pub const VALID_SPEC_TYPES: &[&str] = &[
    "paint",
    "flooring",
    "tile",
    "lighting",
    "filter",
    "window",
    "hardware",
    "other",
];

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct AssetDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub status: String,
    pub manufacturer: String,
    pub model_number: String,
    pub serial_number: String,
    pub purchase_date: Option<String>,
    pub install_date: Option<String>,
    pub purchase_price_cents: Option<i64>,
    pub warranty_expires_date: Option<String>,
    pub expected_lifespan_years: Option<i64>,
    pub photo_path: Option<String>,
    pub floor_id: Option<String>,
    pub floor_name: Option<String>,
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub fixture_id: Option<String>,
    pub fixture_name: Option<String>,
    pub panel_id: Option<String>,
    pub panel_name: Option<String>,
    pub notes: String,
    pub document_count: i64,
    pub maintenance_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct AssetListQuery {
    pub category: Option<String>,
    pub status: Option<String>,
    pub room_id: Option<String>,
    pub panel_id: Option<String>,
}

fn default_asset_category() -> String {
    "other".to_string()
}

fn default_asset_status() -> String {
    "active".to_string()
}

#[derive(Debug, Deserialize)]
pub struct UpsertAssetPayload {
    pub name: String,
    #[serde(default = "default_asset_category")]
    pub category: String,
    #[serde(default = "default_asset_status")]
    pub status: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub model_number: String,
    #[serde(default)]
    pub serial_number: String,
    pub purchase_date: Option<String>,
    pub install_date: Option<String>,
    pub purchase_price_cents: Option<i64>,
    pub warranty_expires_date: Option<String>,
    pub expected_lifespan_years: Option<i64>,
    pub floor_id: Option<String>,
    pub room_id: Option<String>,
    pub fixture_id: Option<String>,
    pub panel_id: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct RoomSpecDto {
    pub id: String,
    pub room_id: String,
    pub room_name: String,
    pub floor_id: String,
    pub floor_name: String,
    pub spec_type: String,
    pub label: String,
    pub brand: String,
    pub color_name: String,
    pub color_hex: Option<String>,
    pub finish_or_sku: String,
    pub dimensions_or_qty: String,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct RoomSpecListQuery {
    pub room_id: Option<String>,
    pub spec_type: Option<String>,
}

fn default_spec_type() -> String {
    "other".to_string()
}

#[derive(Debug, Deserialize)]
pub struct UpsertRoomSpecPayload {
    pub room_id: String,
    #[serde(default = "default_spec_type")]
    pub spec_type: String,
    pub label: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub color_name: String,
    pub color_hex: Option<String>,
    #[serde(default)]
    pub finish_or_sku: String,
    #[serde(default)]
    pub dimensions_or_qty: String,
    #[serde(default)]
    pub notes: String,
}
