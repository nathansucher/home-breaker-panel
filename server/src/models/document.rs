use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub const VALID_DOC_TYPES: &[&str] = &[
    "manual",
    "receipt",
    "warranty",
    "permit",
    "inspection",
    "insurance",
    "quote",
    "other",
];

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct DocumentDto {
    pub id: String,
    pub title: String,
    pub doc_type: String,
    pub file_path: String,
    pub original_filename: String,
    pub mime_type: String,
    pub file_size_bytes: i64,
    pub asset_id: Option<String>,
    pub asset_name: Option<String>,
    pub project_id: Option<String>,
    pub project_title: Option<String>,
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub panel_id: Option<String>,
    pub panel_name: Option<String>,
    pub vendor_id: Option<String>,
    pub vendor_name: Option<String>,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct DocumentListQuery {
    pub doc_type: Option<String>,
    pub asset_id: Option<String>,
    pub project_id: Option<String>,
    pub room_id: Option<String>,
    pub panel_id: Option<String>,
    pub vendor_id: Option<String>,
}

fn default_doc_type() -> String {
    "other".to_string()
}

#[derive(Debug, Deserialize)]
pub struct UpdateDocumentPayload {
    pub title: String,
    #[serde(default = "default_doc_type")]
    pub doc_type: String,
    pub asset_id: Option<String>,
    pub project_id: Option<String>,
    pub room_id: Option<String>,
    pub panel_id: Option<String>,
    pub vendor_id: Option<String>,
    #[serde(default)]
    pub notes: String,
}
