use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::AppError;
use crate::AppState;

pub async fn csrf_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let is_mutating = matches!(
        method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );

    if is_mutating && !passes_csrf_check(req.headers(), state.config.trust_proxy) {
        return AppError::Forbidden(
            "CSRF check failed: missing X-Requested-With or matching Origin header".to_string(),
        )
        .into_response();
    }

    next.run(req).await
}

fn passes_csrf_check(headers: &HeaderMap, trust_proxy: bool) -> bool {
    if let Some(xrw) = headers.get("x-requested-with").and_then(|v| v.to_str().ok())
        && !xrw.trim().is_empty()
    {
        return true;
    }

    if let Some(origin) = headers.get("origin").and_then(|v| v.to_str().ok())
        && let Some(origin_authority) = extract_authority(origin)
    {
        let host = if trust_proxy {
            headers.get("x-forwarded-host").or_else(|| headers.get("host"))
        } else {
            headers.get("host")
        }
        .and_then(|v| v.to_str().ok())
        .map(str::trim);

        if let Some(host_val) = host
            && origin_authority.eq_ignore_ascii_case(host_val)
        {
            return true;
        }
    }

    false
}

fn extract_authority(origin: &str) -> Option<&str> {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))?;
    let authority = rest.split('/').next()?.trim();
    if authority.is_empty() {
        None
    } else {
        Some(authority)
    }
}
