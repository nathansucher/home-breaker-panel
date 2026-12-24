use axum::body::Body;
use axum::extract::{Multipart, Path as AxumPath, Query, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use sqlx::{FromRow, SqliteConnection};
use uuid::Uuid;

use crate::auth::AuthSession;
use crate::domain::maintenance_schedule::validate_enum;
use crate::domain::upload_safety::{
    cleanup_upload_if_unreferenced, detect_document_magic, ensure_not_symlink,
    sanitize_download_filename, sanitize_filename, write_bytes_safely, MAX_UPLOAD_BYTES,
};
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN, MAX_NOTES_LEN};
use crate::error::AppError;
use crate::models::document::{
    DocumentDto, DocumentListQuery, UpdateDocumentPayload, VALID_DOC_TYPES,
};
use crate::routes::{normalize_opt, OkResponse};
use crate::AppState;

const DOCUMENT_BY_ID_SQL: &str = r#"
SELECT
    d.id, d.title, d.doc_type, d.file_path, d.original_filename,
    d.mime_type, d.file_size_bytes,
    d.asset_id, a.name AS asset_name,
    d.project_id, pr.title AS project_title,
    d.room_id, r.name AS room_name,
    d.panel_id, p.name AS panel_name,
    d.vendor_id, v.name AS vendor_name,
    d.notes, d.created_at, d.updated_at
FROM documents d
LEFT JOIN assets a ON a.id = d.asset_id
LEFT JOIN projects pr ON pr.id = d.project_id
LEFT JOIN rooms r ON r.id = d.room_id
LEFT JOIN panels p ON p.id = d.panel_id
LEFT JOIN vendors v ON v.id = d.vendor_id
WHERE d.id = ?
"#;

#[derive(Debug, FromRow)]
struct ExistsRow {
    #[allow(dead_code)]
    id: String,
}

#[derive(Debug, FromRow)]
struct DocFileRow {
    file_path: String,
    original_filename: String,
}

#[derive(Debug, Deserialize)]
pub struct DownloadQuery {
    pub inline: Option<String>,
}

async fn ensure_ref(
    conn: &mut SqliteConnection,
    table: &str,
    id: &str,
    label: &str,
) -> Result<(), AppError> {
    let sql = match table {
        "assets" => "SELECT id FROM assets WHERE id = ?",
        "projects" => "SELECT id FROM projects WHERE id = ?",
        "rooms" => "SELECT id FROM rooms WHERE id = ?",
        "panels" => "SELECT id FROM panels WHERE id = ?",
        "vendors" => "SELECT id FROM vendors WHERE id = ?",
        _ => return Err(AppError::BadRequest("Invalid reference table".to_string())),
    };
    let found = sqlx::query_as::<_, ExistsRow>(sql)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    if found.is_none() {
        return Err(AppError::BadRequest(format!("{label} '{id}' not found")));
    }
    Ok(())
}

async fn validate_doc_links(
    conn: &mut SqliteConnection,
    asset_id: Option<&str>,
    project_id: Option<&str>,
    room_id: Option<&str>,
    panel_id: Option<&str>,
    vendor_id: Option<&str>,
) -> Result<(), AppError> {
    if let Some(id) = asset_id {
        ensure_ref(conn, "assets", id, "Asset").await?;
    }
    if let Some(id) = project_id {
        ensure_ref(conn, "projects", id, "Project").await?;
    }
    if let Some(id) = room_id {
        ensure_ref(conn, "rooms", id, "Room").await?;
    }
    if let Some(id) = panel_id {
        ensure_ref(conn, "panels", id, "Panel").await?;
    }
    if let Some(id) = vendor_id {
        ensure_ref(conn, "vendors", id, "Vendor").await?;
    }
    Ok(())
}

pub async fn list_documents(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<DocumentListQuery>,
) -> Result<Json<Vec<DocumentDto>>, AppError> {
    let doc_type = normalize_opt(query.doc_type.as_deref());
    if let Some(ref dt) = doc_type {
        validate_enum(dt, VALID_DOC_TYPES, "doc_type")?;
    }

    let items = sqlx::query_as::<_, DocumentDto>(
        r#"
        SELECT
            d.id, d.title, d.doc_type, d.file_path, d.original_filename,
            d.mime_type, d.file_size_bytes,
            d.asset_id, a.name AS asset_name,
            d.project_id, pr.title AS project_title,
            d.room_id, r.name AS room_name,
            d.panel_id, p.name AS panel_name,
            d.vendor_id, v.name AS vendor_name,
            d.notes, d.created_at, d.updated_at
        FROM documents d
        LEFT JOIN assets a ON a.id = d.asset_id
        LEFT JOIN projects pr ON pr.id = d.project_id
        LEFT JOIN rooms r ON r.id = d.room_id
        LEFT JOIN panels p ON p.id = d.panel_id
        LEFT JOIN vendors v ON v.id = d.vendor_id
        WHERE (?1 IS NULL OR d.doc_type = ?1)
          AND (?2 IS NULL OR d.asset_id = ?2)
          AND (?3 IS NULL OR d.project_id = ?3)
          AND (?4 IS NULL OR d.room_id = ?4)
          AND (?5 IS NULL OR d.panel_id = ?5)
          AND (?6 IS NULL OR d.vendor_id = ?6)
        ORDER BY d.created_at DESC
        "#,
    )
    .bind(doc_type)
    .bind(normalize_opt(query.asset_id.as_deref()))
    .bind(normalize_opt(query.project_id.as_deref()))
    .bind(normalize_opt(query.room_id.as_deref()))
    .bind(normalize_opt(query.panel_id.as_deref()))
    .bind(normalize_opt(query.vendor_id.as_deref()))
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(items))
}

pub async fn upload_document(
    State(state): State<AppState>,
    _session: AuthSession,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<DocumentDto>), AppError> {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut original_filename = String::new();
    let mut title = String::new();
    let mut doc_type = "other".to_string();
    let mut asset_id: Option<String> = None;
    let mut project_id: Option<String> = None;
    let mut room_id: Option<String> = None;
    let mut panel_id: Option<String> = None;
    let mut vendor_id: Option<String> = None;
    let mut notes = String::new();

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart payload: {e}")))?
    {
        match field.name() {
            Some("file") => {
                if let Some(fname) = field.file_name() {
                    original_filename = fname.to_string();
                }
                let mut out = Vec::new();
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Failed reading upload: {e}")))?
                {
                    if out.len().saturating_add(chunk.len()) > MAX_UPLOAD_BYTES {
                        return Err(AppError::BadRequest(format!(
                            "Uploaded file exceeds maximum allowed size of {MAX_UPLOAD_BYTES} bytes"
                        )));
                    }
                    out.extend_from_slice(&chunk);
                }
                file_bytes = Some(out);
            }
            Some("title") => {
                title = field
                    .text()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Invalid title field: {e}")))?
                    .trim()
                    .to_string();
            }
            Some("doc_type") => {
                let text = field
                    .text()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Invalid doc_type field: {e}")))?;
                if !text.trim().is_empty() {
                    doc_type = text.trim().to_string();
                }
            }
            Some("asset_id") => {
                asset_id = normalize_opt(Some(
                    field
                        .text()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("Invalid asset_id: {e}")))?
                        .as_str(),
                ));
            }
            Some("project_id") => {
                project_id = normalize_opt(Some(
                    field
                        .text()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("Invalid project_id: {e}")))?
                        .as_str(),
                ));
            }
            Some("room_id") => {
                room_id = normalize_opt(Some(
                    field
                        .text()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("Invalid room_id: {e}")))?
                        .as_str(),
                ));
            }
            Some("panel_id") => {
                panel_id = normalize_opt(Some(
                    field
                        .text()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("Invalid panel_id: {e}")))?
                        .as_str(),
                ));
            }
            Some("vendor_id") => {
                vendor_id = normalize_opt(Some(
                    field
                        .text()
                        .await
                        .map_err(|e| AppError::BadRequest(format!("Invalid vendor_id: {e}")))?
                        .as_str(),
                ));
            }
            Some("notes") => {
                notes = field
                    .text()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Invalid notes field: {e}")))?
                    .trim()
                    .to_string();
            }
            _ => {}
        }
    }

    let bytes = file_bytes
        .ok_or_else(|| AppError::BadRequest("Missing 'file' field".to_string()))?;
    let detected = detect_document_magic(&bytes)?;
    let safe_orig = sanitize_download_filename(&original_filename, detected.extension);

    if title.is_empty() {
        title = safe_orig.clone();
    }
    validate_max_len(&title, MAX_NAME_LEN, "Document title")?;
    validate_max_len(&notes, MAX_NOTES_LEN, "Notes")?;
    validate_enum(&doc_type, VALID_DOC_TYPES, "doc_type")?;

    let _guard = state.backup_lock.lock().await;
    let mut conn = state.pool.acquire().await?;
    validate_doc_links(
        &mut conn,
        asset_id.as_deref(),
        project_id.as_deref(),
        room_id.as_deref(),
        panel_id.as_deref(),
        vendor_id.as_deref(),
    )
    .await?;

    let uploads_dir = state.config.uploads_dir();
    tokio::fs::create_dir_all(&uploads_dir)
        .await
        .map_err(AppError::internal)?;
    let filename = format!("doc-{}.{}", Uuid::new_v4(), detected.extension);
    write_bytes_safely(&uploads_dir.join(&filename), &bytes).await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        r#"
        INSERT INTO documents (
            id, title, doc_type, file_path, original_filename, mime_type,
            file_size_bytes, asset_id, project_id, room_id, panel_id,
            vendor_id, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&title)
    .bind(&doc_type)
    .bind(&filename)
    .bind(&safe_orig)
    .bind(detected.content_type)
    .bind(bytes.len() as i64)
    .bind(asset_id)
    .bind(project_id)
    .bind(room_id)
    .bind(panel_id)
    .bind(vendor_id)
    .bind(&notes)
    .bind(&now)
    .bind(&now)
    .execute(&mut *conn)
    .await;

    if let Err(err) = res {
        let _ = tokio::fs::remove_file(uploads_dir.join(&filename)).await;
        return Err(err.into());
    }

    let doc = sqlx::query_as::<_, DocumentDto>(DOCUMENT_BY_ID_SQL)
        .bind(&id)
        .fetch_one(&mut *conn)
        .await?;
    Ok((StatusCode::CREATED, Json(doc)))
}

pub async fn update_document(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<UpdateDocumentPayload>,
) -> Result<Json<DocumentDto>, AppError> {
    let title = payload.title.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest("Document title is required".to_string()));
    }
    validate_max_len(title, MAX_NAME_LEN, "Document title")?;
    validate_max_len(&payload.notes, MAX_NOTES_LEN, "Notes")?;
    validate_enum(&payload.doc_type, VALID_DOC_TYPES, "doc_type")?;

    let asset_id = normalize_opt(payload.asset_id.as_deref());
    let project_id = normalize_opt(payload.project_id.as_deref());
    let room_id = normalize_opt(payload.room_id.as_deref());
    let panel_id = normalize_opt(payload.panel_id.as_deref());
    let vendor_id = normalize_opt(payload.vendor_id.as_deref());

    let mut conn = state.pool.acquire().await?;
    let existing = sqlx::query_as::<_, ExistsRow>("SELECT id FROM documents WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *conn)
        .await?;
    if existing.is_none() {
        return Err(AppError::NotFound(format!("Document '{id}' not found")));
    }

    validate_doc_links(
        &mut conn,
        asset_id.as_deref(),
        project_id.as_deref(),
        room_id.as_deref(),
        panel_id.as_deref(),
        vendor_id.as_deref(),
    )
    .await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE documents
        SET title = ?, doc_type = ?, asset_id = ?, project_id = ?,
            room_id = ?, panel_id = ?, vendor_id = ?, notes = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(title)
    .bind(&payload.doc_type)
    .bind(asset_id)
    .bind(project_id)
    .bind(room_id)
    .bind(panel_id)
    .bind(vendor_id)
    .bind(payload.notes.trim())
    .bind(&now)
    .bind(&id)
    .execute(&mut *conn)
    .await?;

    let doc = sqlx::query_as::<_, DocumentDto>(DOCUMENT_BY_ID_SQL)
        .bind(&id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(Json(doc))
}

pub async fn delete_document(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<OkResponse>, AppError> {
    let _guard = state.backup_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let existing = sqlx::query_as::<_, DocFileRow>(
        "SELECT file_path, original_filename FROM documents WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Document '{id}' not found")))?;

    sqlx::query("DELETE FROM documents WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    cleanup_upload_if_unreferenced(
        &state.pool,
        &state.config.uploads_dir(),
        &existing.file_path,
    )
    .await;

    Ok(Json(OkResponse { ok: true }))
}

pub async fn download_document(
    State(state): State<AppState>,
    _session: AuthSession,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<DownloadQuery>,
) -> Result<Response, AppError> {
    let row = sqlx::query_as::<_, DocFileRow>(
        "SELECT file_path, original_filename FROM documents WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Document '{id}' not found")))?;

    let safe_name = sanitize_filename(&row.file_path)?;
    let full_path = state.config.uploads_dir().join(safe_name);
    ensure_not_symlink(&full_path).await?;
    let bytes = match tokio::fs::read(&full_path).await {
        Ok(b) => b,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::NotFound("Document file not found".to_string()));
        }
        Err(err) => return Err(AppError::internal(err)),
    };

    let detected = detect_document_magic(&bytes)?;
    let download_name = sanitize_download_filename(&row.original_filename, detected.extension);
    let disposition_kind = if query.inline.as_deref() == Some("1") {
        "inline"
    } else {
        "attachment"
    };
    let disposition_val = format!("{disposition_kind}; filename=\"{download_name}\"");

    let mut response = Response::builder()
        .status(StatusCode::OK)
        .body(Body::from(bytes))
        .map_err(AppError::internal)?;

    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(detected.content_type));
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    let csp_value = if query.inline.as_deref() == Some("1")
        && detected.content_type == "application/pdf"
    {
        "default-src 'none'; frame-ancestors 'none'"
    } else {
        "default-src 'none'; sandbox"
    };
    headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(csp_value));
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    if let Ok(hv) = HeaderValue::from_str(&disposition_val) {
        headers.insert(CONTENT_DISPOSITION, hv);
    }

    Ok(response)
}
