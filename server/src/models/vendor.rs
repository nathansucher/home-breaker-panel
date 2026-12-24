use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub const VALID_VENDOR_TRADES: &[&str] = &[
    "electrical",
    "plumbing",
    "hvac",
    "roofing",
    "general_contractor",
    "landscaping",
    "appliance",
    "handyman",
    "inspector",
    "other",
];

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct VendorDto {
    pub id: String,
    pub name: String,
    pub trade: String,
    pub phone: String,
    pub email: String,
    pub website: String,
    pub license_number: String,
    pub notes: String,
    pub document_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct VendorListQuery {
    pub trade: Option<String>,
}

fn default_trade() -> String {
    "other".to_string()
}

#[derive(Debug, Deserialize)]
pub struct UpsertVendorPayload {
    pub name: String,
    #[serde(default = "default_trade")]
    pub trade: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub website: String,
    #[serde(default)]
    pub license_number: String,
    #[serde(default)]
    pub notes: String,
}
