use std::net::SocketAddr;

use axum::extract::{ConnectInfo, State};
use axum::http::header::SET_COOKIE;
use axum::http::{Extensions, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use axum_extra::extract::cookie::CookieJar;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::auth::rate_limit::extract_client_ip;
use crate::auth::{
    build_session_cookie, clear_session_cookie, create_session, hash_password, hash_token,
    insert_session_in_tx, lookup_optional_session, prune_expired_sessions,
    should_set_secure_cookie, validate_password, validate_username, verify_password, AuthSession,
    MAX_PASSWORD_LEN, SESSION_COOKIE_NAME, SESSION_DAYS_REMEMBER, SESSION_HOURS_DEFAULT,
};
use crate::error::AppError;
use crate::routes::OkResponse;
use crate::AppState;

#[derive(Debug, FromRow)]
struct AuthUserRow {
    id: i64,
    username: String,
    password_hash: String,
}

#[derive(Debug, FromRow)]
struct UserCountRow {
    count: i64,
}

#[derive(Debug, FromRow)]
struct SessionExpiryRow {
    expires_at: String,
}

#[derive(Serialize)]
pub struct AuthStatusResponse {
    pub initialized: bool,
    pub authenticated: bool,
    pub username: Option<String>,
    pub version: Option<&'static str>,
}

#[derive(Deserialize)]
pub struct SetupRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub remember_me: bool,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub remember_me: bool,
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Serialize)]
pub struct AuthUserResponse {
    pub authenticated: bool,
    pub username: String,
}

pub async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AuthStatusResponse>, AppError> {
    let count_row = sqlx::query_as::<_, UserCountRow>("SELECT COUNT(*) AS count FROM auth_user")
        .fetch_one(&state.pool)
        .await?;
    let initialized = count_row.count > 0;

    if !initialized {
        return Ok(Json(AuthStatusResponse {
            initialized: false,
            authenticated: false,
            username: None,
            version: None,
        }));
    }

    let session = lookup_optional_session(&headers, &state.pool).await?;
    Ok(Json(AuthStatusResponse {
        initialized: true,
        authenticated: session.is_some(),
        version: session.as_ref().map(|_| env!("CARGO_PKG_VERSION")),
        username: session.map(|s| s.username),
    }))
}

pub async fn setup(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(payload): Json<SetupRequest>,
) -> Result<impl IntoResponse, AppError> {
    let ip = extract_client_ip(
        &headers,
        extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0),
        state.config.trust_proxy,
    );
    if let Err(retry_after) = state.rate_limiter.check_and_record(&format!("setup:{ip}")) {
        return Err(AppError::TooManyRequests(format!(
            "Too many attempts. Try again in {retry_after} seconds."
        )));
    }

    let count_row = sqlx::query_as::<_, UserCountRow>("SELECT COUNT(*) AS count FROM auth_user")
        .fetch_one(&state.pool)
        .await?;
    if count_row.count > 0 {
        return Err(AppError::Conflict(
            "Application is already initialized".to_string(),
        ));
    }

    let username = validate_username(&payload.username)?;
    validate_password(&payload.password)?;

    let password_hash = hash_password(payload.password, state.hash_semaphore.clone()).await?;
    let now = Utc::now().to_rfc3339();

    let insert_res = sqlx::query(
        "INSERT INTO auth_user (id, username, password_hash, created_at, updated_at) VALUES (1, ?, ?, ?, ?)",
    )
    .bind(&username)
    .bind(&password_hash)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await;

    if let Err(err) = insert_res {
        if let sqlx::Error::Database(db_err) = &err
            && db_err.is_unique_violation()
        {
            return Err(AppError::Conflict(
                "Application is already initialized".to_string(),
            ));
        }
        return Err(err.into());
    }

    let (token, max_age_secs) = create_session(&state.pool, 1, payload.remember_me).await?;
    let secure = should_set_secure_cookie(
        state.config.cookie_secure,
        &headers,
        state.config.trust_proxy,
    );
    let cookie_header = build_session_cookie(&token, max_age_secs, secure);

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie_header).map_err(AppError::internal)?,
    );

    Ok((
        StatusCode::OK,
        resp_headers,
        Json(AuthUserResponse {
            authenticated: true,
            username,
        }),
    ))
}

pub async fn login(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<impl IntoResponse, AppError> {
    let ip = extract_client_ip(
        &headers,
        extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0),
        state.config.trust_proxy,
    );
    if let Err(retry_after) = state.rate_limiter.check_and_record(&format!("login:{ip}")) {
        return Err(AppError::TooManyRequests(format!(
            "Too many login attempts. Try again in {retry_after} seconds."
        )));
    }

    let _ = prune_expired_sessions(&state.pool).await;

    let user = sqlx::query_as::<_, AuthUserRow>(
        "SELECT id, username, password_hash FROM auth_user WHERE id = 1",
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::BadRequest("Initial setup is required".to_string()))?;

    let valid_user = payload.username.trim() == user.username;
    if payload.password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::Unauthorized(
            "Invalid username or password".to_string(),
        ));
    }
    let valid_pass = verify_password(
        payload.password,
        user.password_hash,
        state.hash_semaphore.clone(),
    )
    .await?;

    if !(valid_user && valid_pass) {
        return Err(AppError::Unauthorized(
            "Invalid username or password".to_string(),
        ));
    }

    let (token, max_age_secs) = create_session(&state.pool, user.id, payload.remember_me).await?;
    let secure = should_set_secure_cookie(
        state.config.cookie_secure,
        &headers,
        state.config.trust_proxy,
    );
    let cookie_header = build_session_cookie(&token, max_age_secs, secure);

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie_header).map_err(AppError::internal)?,
    );

    Ok((
        StatusCode::OK,
        resp_headers,
        Json(AuthUserResponse {
            authenticated: true,
            username: user.username,
        }),
    ))
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    let jar = CookieJar::from_headers(&headers);
    if let Some(cookie) = jar.get(SESSION_COOKIE_NAME) {
        let token_hash = hash_token(cookie.value().trim());
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
            .bind(&token_hash)
            .execute(&state.pool)
            .await?;
    }

    let secure = should_set_secure_cookie(
        state.config.cookie_secure,
        &headers,
        state.config.trust_proxy,
    );
    let cookie_header = clear_session_cookie(secure);

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie_header).map_err(AppError::internal)?,
    );

    Ok((StatusCode::OK, resp_headers, Json(OkResponse { ok: true })))
}

pub async fn change_password(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    session: AuthSession,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<impl IntoResponse, AppError> {
    let ip = extract_client_ip(
        &headers,
        extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0),
        state.config.trust_proxy,
    );
    if let Err(retry_after) = state
        .rate_limiter
        .check_and_record(&format!("change_password:{ip}"))
    {
        return Err(AppError::TooManyRequests(format!(
            "Too many password change attempts. Try again in {retry_after} seconds."
        )));
    }

    if payload.current_password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::Unauthorized(
            "Current password is incorrect".to_string(),
        ));
    }

    let user = sqlx::query_as::<_, AuthUserRow>(
        "SELECT id, username, password_hash FROM auth_user WHERE id = ?",
    )
    .bind(session.user_id)
    .fetch_one(&state.pool)
    .await?;

    let valid_current = verify_password(
        payload.current_password,
        user.password_hash,
        state.hash_semaphore.clone(),
    )
    .await?;

    if !valid_current {
        return Err(AppError::Unauthorized(
            "Current password is incorrect".to_string(),
        ));
    }

    validate_password(&payload.new_password)?;
    let new_hash = hash_password(payload.new_password, state.hash_semaphore.clone()).await?;
    let now = Utc::now();
    let now_str = now.to_rfc3339();

    let mut tx = state.pool.begin().await?;

    let prev_duration = sqlx::query_as::<_, SessionExpiryRow>(
        "SELECT expires_at FROM auth_sessions WHERE token_hash = ?",
    )
    .bind(&session.token_hash)
    .fetch_optional(&mut *tx)
    .await?
    .and_then(|row| DateTime::parse_from_rfc3339(&row.expires_at).ok())
    .map(|dt| {
        let rem = dt.with_timezone(&Utc) - now;
        let min_dur = ChronoDuration::hours(SESSION_HOURS_DEFAULT);
        let max_dur = ChronoDuration::days(SESSION_DAYS_REMEMBER);
        if rem < min_dur {
            min_dur
        } else if rem > max_dur {
            max_dur
        } else {
            rem
        }
    })
    .unwrap_or_else(|| ChronoDuration::hours(SESSION_HOURS_DEFAULT));

    sqlx::query("UPDATE auth_user SET password_hash = ?, updated_at = ? WHERE id = ?")
        .bind(&new_hash)
        .bind(&now_str)
        .bind(session.user_id)
        .execute(&mut *tx)
        .await?;

    // Rotate the caller's session token and revoke all active sessions for security.
    sqlx::query("DELETE FROM auth_sessions WHERE user_id = ?")
        .bind(session.user_id)
        .execute(&mut *tx)
        .await?;

    let (new_token, max_age_secs) =
        insert_session_in_tx(&mut tx, session.user_id, prev_duration).await?;

    tx.commit().await?;

    let secure = should_set_secure_cookie(
        state.config.cookie_secure,
        &headers,
        state.config.trust_proxy,
    );
    let cookie_header = build_session_cookie(&new_token, max_age_secs, secure);
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie_header).map_err(AppError::internal)?,
    );

    Ok((StatusCode::OK, resp_headers, Json(OkResponse { ok: true })))
}
