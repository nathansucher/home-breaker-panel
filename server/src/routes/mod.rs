pub mod accessories;
pub mod assets;
pub mod auth;
pub mod backup;
pub mod breakers;
pub mod consumables;
pub mod documents;
pub mod fixtures;
pub mod floors;
pub mod health;
pub mod maintenance;
pub mod notifications;
pub mod outlet_accessories;
pub mod overview;
pub mod panels;
pub mod projects;
pub mod rooms;
pub mod search;
pub mod shares;
pub mod system_pins;
pub mod upgrades;
pub mod uploads;
pub mod users;
pub mod vendors;

use axum::extract::Multipart;
use serde::Serialize;

use crate::error::AppError;

#[derive(Serialize)]
pub struct OkResponse {
    pub ok: bool,
}

pub fn normalize_opt(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub async fn extract_multipart_file(
    mut multipart: Multipart,
    field_name: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, AppError> {
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart payload: {e}")))?
    {
        if field.name() == Some(field_name) {
            let mut out = Vec::new();
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading upload: {e}")))?
            {
                if out.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(AppError::BadRequest(format!(
                        "Uploaded file exceeds maximum allowed size of {max_bytes} bytes"
                    )));
                }
                out.extend_from_slice(&chunk);
            }
            return Ok(out);
        }
    }

    Err(AppError::BadRequest(format!(
        "Missing '{field_name}' field"
    )))
}
