use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;

use crate::auth::AuthSession;
use crate::domain::upload_safety::{detect_image_magic, ensure_not_symlink, sanitize_filename};
use crate::error::AppError;
use crate::AppState;

pub async fn serve(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(filename): Path<String>,
) -> Result<Response, AppError> {
    let safe_name = sanitize_filename(&filename)?;
    let full_path = state.config.uploads_dir().join(safe_name);
    ensure_not_symlink(&full_path).await?;

    let bytes = match tokio::fs::read(&full_path).await {
        Ok(b) => b,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::NotFound("Image not found".to_string()));
        }
        Err(err) => return Err(AppError::internal(err)),
    };

    let detected = detect_image_magic(&bytes)?;

    let mut response = Response::builder()
        .status(StatusCode::OK)
        .body(Body::from(bytes))
        .map_err(AppError::internal)?;

    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(detected.content_type));
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );

    Ok(response)
}
