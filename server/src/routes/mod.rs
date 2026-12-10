pub mod accessories;
pub mod auth;
pub mod backup;
pub mod breakers;
pub mod fixtures;
pub mod floors;
pub mod health;
pub mod panels;
pub mod rooms;
pub mod search;
pub mod upgrades;
pub mod uploads;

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
) -> Result<Vec<u8>, AppError> {
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart payload: {e}")))?
    {
        if field.name() == Some(field_name) {
            let data = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading upload: {e}")))?;
            return Ok(data.to_vec());
        }
    }

    Err(AppError::BadRequest(format!(
        "Missing '{field_name}' field"
    )))
}
