use std::path::Path;

use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::error::AppError;

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024; // 10 MB

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectedImage {
    pub extension: &'static str,
    pub content_type: &'static str,
}

#[derive(Debug, FromRow)]
struct RefCountRow {
    count: i64,
}

pub fn detect_image_magic(bytes: &[u8]) -> Result<DetectedImage, AppError> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Uploaded file is empty".to_string()));
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::BadRequest(format!(
            "Uploaded file exceeds maximum size of {} MB",
            MAX_UPLOAD_BYTES / (1024 * 1024)
        )));
    }

    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Ok(DetectedImage {
            extension: "png",
            content_type: "image/png",
        });
    }

    // JPEG: FF D8 FF
    if bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF] {
        return Ok(DetectedImage {
            extension: "jpg",
            content_type: "image/jpeg",
        });
    }

    // WebP: "RIFF" + 4 bytes + "WEBP"
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(DetectedImage {
            extension: "webp",
            content_type: "image/webp",
        });
    }

    Err(AppError::BadRequest(
        "Unsupported file format. Only PNG, JPEG, and WebP raster images are allowed.".to_string(),
    ))
}

pub fn sanitize_filename(name: &str) -> Result<&str, AppError> {
    if name.is_empty()
        || name.starts_with('.')
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
    {
        return Err(AppError::BadRequest("Invalid filename".to_string()));
    }

    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AppError::BadRequest("Invalid filename".to_string()));
    }

    Ok(name)
}

pub async fn save_validated_image(uploads_dir: &Path, bytes: &[u8]) -> Result<String, AppError> {
    let detected = detect_image_magic(bytes)?;
    tokio::fs::create_dir_all(uploads_dir)
        .await
        .map_err(AppError::internal)?;

    let filename = format!("{}.{}", Uuid::new_v4(), detected.extension);
    let dest = uploads_dir.join(&filename);
    tokio::fs::write(&dest, bytes)
        .await
        .map_err(AppError::internal)?;

    Ok(filename)
}

pub async fn cleanup_upload_if_unreferenced(
    pool: &SqlitePool,
    uploads_dir: &Path,
    filename: &str,
) {
    let Ok(safe_name) = sanitize_filename(filename) else {
        return;
    };

    let panel_refs = sqlx::query_as::<_, RefCountRow>(
        "SELECT COUNT(*) AS count FROM panels WHERE photo_path = ?",
    )
    .bind(safe_name)
    .fetch_one(pool)
    .await
    .map(|r| r.count)
    .unwrap_or(1);

    let floor_refs = sqlx::query_as::<_, RefCountRow>(
        "SELECT COUNT(*) AS count FROM floors WHERE background_image = ?",
    )
    .bind(safe_name)
    .fetch_one(pool)
    .await
    .map(|r| r.count)
    .unwrap_or(1);

    if panel_refs == 0 && floor_refs == 0 {
        let path = uploads_dir.join(safe_name);
        if let Err(err) = tokio::fs::remove_file(&path).await
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %err, file = %path.display(), "Failed to remove orphaned upload");
        }
    }
}
