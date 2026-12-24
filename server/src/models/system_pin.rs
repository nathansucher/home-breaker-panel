use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::models::vendor::VendorDto;

pub const VALID_SYSTEM_LAYERS: &[&str] = &["plumbing", "hvac", "network", "safety"];

pub const VALID_PIN_TYPES: &[&str] = &[
    "water_shutoff",
    "water_valve",
    "water_heater",
    "sump_pump",
    "hose_bib",
    "cleanout",
    "gas_shutoff",
    "furnace",
    "ac_condenser",
    "thermostat",
    "air_return",
    "network_rack",
    "access_point",
    "ethernet_drop",
    "camera",
    "fiber_coax_entry",
    "fire_extinguisher",
    "first_aid",
    "radon_fan",
    "egress",
    "other",
];

pub const VALID_TIMELINE_EVENT_TYPES: &[&str] =
    &["maintenance", "project", "upgrade", "asset", "document"];

pub fn pin_type_allowed_for_layer(layer: &str, pin_type: &str) -> bool {
    if pin_type == "other" {
        return true;
    }
    match layer {
        "plumbing" => matches!(
            pin_type,
            "water_shutoff" | "water_valve" | "water_heater" | "sump_pump" | "hose_bib" | "cleanout"
        ),
        "hvac" => matches!(
            pin_type,
            "gas_shutoff" | "furnace" | "ac_condenser" | "thermostat" | "air_return"
        ),
        "network" => matches!(
            pin_type,
            "network_rack" | "access_point" | "ethernet_drop" | "camera" | "fiber_coax_entry"
        ),
        "safety" => matches!(
            pin_type,
            "fire_extinguisher" | "first_aid" | "radon_fan" | "egress"
        ),
        _ => false,
    }
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SystemPinDto {
    pub id: String,
    pub floor_id: String,
    pub floor_name: String,
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub asset_id: Option<String>,
    pub asset_name: Option<String>,
    pub system_layer: String,
    pub pin_type: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub is_emergency_shutoff: bool,
    pub photo_path: Option<String>,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct SystemPinListQuery {
    pub floor_id: Option<String>,
    pub system_layer: Option<String>,
    pub emergency_only: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertSystemPinPayload {
    pub room_id: Option<String>,
    pub asset_id: Option<String>,
    pub system_layer: String,
    pub pin_type: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub is_emergency_shutoff: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub auto_resolve_room: Option<bool>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct EmergencyPanelDto {
    pub id: String,
    pub name: String,
    pub location: String,
    pub panel_role: String,
    pub main_amperage: Option<i64>,
    pub voltage: String,
    pub photo_path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EmergencySheetDto {
    pub shutoff_pins: Vec<SystemPinDto>,
    pub main_panels: Vec<EmergencyPanelDto>,
    pub emergency_vendors: Vec<VendorDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineEventDto {
    pub id: String,
    pub event_type: String,
    pub date: String,
    pub title: String,
    pub subtitle: String,
    pub cost_cents: Option<i64>,
    pub target_kind: String,
    pub target_id: String,
}

#[derive(Debug, Deserialize)]
pub struct TimelineQuery {
    pub event_type: Option<String>,
    pub year: Option<String>,
}
