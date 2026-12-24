use std::path::Path;

use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::error::AppError;

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024; // 10 MB
pub const MAX_FILENAME_LEN: usize = 128;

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
        || name.len() > MAX_FILENAME_LEN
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

pub fn validate_image_filename_extension(
    name: &str,
    detected: DetectedImage,
) -> Result<(), AppError> {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let matches = match detected.extension {
        "png" => ext == "png",
        "jpg" => ext == "jpg" || ext == "jpeg",
        "webp" => ext == "webp",
        _ => false,
    };

    if !matches {
        return Err(AppError::BadRequest(
            "Filename extension does not match detected image type".to_string(),
        ));
    }
    Ok(())
}

pub fn detect_document_magic(bytes: &[u8]) -> Result<DetectedImage, AppError> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Uploaded file is empty".to_string()));
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::BadRequest(format!(
            "Uploaded file exceeds maximum size of {} MB",
            MAX_UPLOAD_BYTES / (1024 * 1024)
        )));
    }

    // PDF: "%PDF-"
    if bytes.len() >= 5 && &bytes[..5] == b"%PDF-" {
        return Ok(DetectedImage {
            extension: "pdf",
            content_type: "application/pdf",
        });
    }

    detect_image_magic(bytes).map_err(|_| {
        AppError::BadRequest(
            "Unsupported file format. Only PDF, PNG, JPEG, and WebP files are allowed.".to_string(),
        )
    })
}

pub fn validate_document_filename_extension(
    name: &str,
    detected: DetectedImage,
) -> Result<(), AppError> {
    if detected.extension == "pdf" {
        let ext = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "pdf" {
            return Err(AppError::BadRequest(
                "Filename extension does not match detected PDF file type".to_string(),
            ));
        }
        return Ok(());
    }
    validate_image_filename_extension(name, detected)
}

pub fn sanitize_download_filename(raw: &str, fallback_ext: &str) -> String {
    let ext_clean: String = fallback_ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    let ext = if ext_clean.is_empty() {
        "bin".to_string()
    } else {
        ext_clean
    };

    // Restrict to printable ASCII minus HeaderValue/path delimiters so Content-Disposition
    // is always valid ASCII and never panics on UTF-8 boundaries.
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            c.is_ascii()
                && !c.is_ascii_control()
                && !matches!(c, '"' | '\\' | '/' | ':' | ';' | '<' | '>' | '|' | '?' | '*')
        })
        .collect();
    let trimmed = cleaned.trim();

    let stem_raw = match trimmed.rsplit_once('.') {
        Some((prefix, suffix))
            if matches!(
                suffix.to_ascii_lowercase().as_str(),
                "pdf" | "png" | "jpg" | "jpeg" | "webp"
            ) =>
        {
            prefix
        }
        _ => trimmed,
    };

    let max_stem = 160usize.saturating_sub(ext.len() + 1);
    let truncated = &stem_raw[..stem_raw.len().min(max_stem)];
    let stem = truncated.trim().trim_matches('.');
    let final_stem = if stem.is_empty() { "document" } else { stem };

    format!("{final_stem}.{ext}")
}

pub async fn ensure_not_symlink(path: &Path) -> Result<(), AppError> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(meta) if meta.file_type().is_symlink() => Err(AppError::BadRequest(
            "Refusing to operate on symbolic link".to_string(),
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(AppError::internal(err)),
    }
}

pub async fn write_bytes_safely(dest: &Path, bytes: &[u8]) -> Result<(), AppError> {
    ensure_not_symlink(dest).await?;
    let parent = dest
        .parent()
        .ok_or_else(|| AppError::BadRequest("Invalid upload destination".to_string()))?;
    ensure_not_symlink(parent).await?;
    let tmp_name = format!(".tmp-{}", Uuid::new_v4());
    let tmp_path = parent.join(tmp_name);
    tokio::fs::write(&tmp_path, bytes)
        .await
        .map_err(AppError::internal)?;
    if let Err(err) = tokio::fs::rename(&tmp_path, dest).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(AppError::internal(err));
    }
    Ok(())
}

pub async fn save_validated_image(uploads_dir: &Path, bytes: &[u8]) -> Result<String, AppError> {
    let detected = detect_image_magic(bytes)?;
    tokio::fs::create_dir_all(uploads_dir)
        .await
        .map_err(AppError::internal)?;

    let filename = format!("{}.{}", Uuid::new_v4(), detected.extension);
    let dest = uploads_dir.join(&filename);
    write_bytes_safely(&dest, bytes).await?;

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

    let maintenance_refs = sqlx::query_as::<_, RefCountRow>(
        "SELECT COUNT(*) AS count FROM maintenance_logs WHERE photo_path = ?",
    )
    .bind(safe_name)
    .fetch_one(pool)
    .await
    .map(|r| r.count)
    .unwrap_or(1);

    let project_refs = sqlx::query_as::<_, RefCountRow>(
        "SELECT COUNT(*) AS count FROM project_photos WHERE file_path = ?",
    )
    .bind(safe_name)
    .fetch_one(pool)
    .await
    .map(|r| r.count)
    .unwrap_or(1);

    let asset_refs = sqlx::query_as::<_, RefCountRow>(
        "SELECT COUNT(*) AS count FROM assets WHERE photo_path = ?",
    )
    .bind(safe_name)
    .fetch_one(pool)
    .await
    .map(|r| r.count)
    .unwrap_or(1);

    let document_refs = sqlx::query_as::<_, RefCountRow>(
        "SELECT COUNT(*) AS count FROM documents WHERE file_path = ?",
    )
    .bind(safe_name)
    .fetch_one(pool)
    .await
    .map(|r| r.count)
    .unwrap_or(1);

    let system_pin_refs = sqlx::query_as::<_, RefCountRow>(
        "SELECT COUNT(*) AS count FROM system_pins WHERE photo_path = ?",
    )
    .bind(safe_name)
    .fetch_one(pool)
    .await
    .map(|r| r.count)
    .unwrap_or(1);

    if panel_refs == 0
        && floor_refs == 0
        && maintenance_refs == 0
        && project_refs == 0
        && asset_refs == 0
        && document_refs == 0
        && system_pin_refs == 0
    {
        let path = uploads_dir.join(safe_name);
        if let Err(err) = tokio::fs::remove_file(&path).await
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %err, file = %path.display(), "Failed to remove orphaned upload");
        }
    }
}
