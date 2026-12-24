pub mod csrf;
pub mod rate_limit;

use std::sync::Arc;

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use rand::rngs::SysRng;
use rand::TryRng;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::HeaderMap;
use axum_extra::extract::cookie::CookieJar;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, SqlitePool};
use tokio::sync::Semaphore;

use crate::config::{Config, CookieSecureMode};
use crate::error::AppError;
use crate::AppState;

pub const SESSION_COOKIE_NAME: &str = "hbp_session";
pub const SESSION_HOURS_DEFAULT: i64 = 24;
pub const SESSION_DAYS_REMEMBER: i64 = 30;
pub const MIN_PASSWORD_LEN: usize = 8;
pub const MAX_PASSWORD_LEN: usize = 1024;
pub const MAX_USERNAME_LEN: usize = 64;
pub const MAX_ACTIVE_SESSIONS: i64 = 20;
pub const VALID_USER_ROLES: &[&str] = &["admin", "member", "viewer"];

#[derive(Debug, Clone)]
pub struct AuthSession {
    pub user_id: i64,
    pub account_id: String,
    pub is_owner: bool,
    pub username: String,
    pub role: String,
    pub token_hash: String,
}

#[derive(Debug, FromRow)]
struct SessionLookupRow {
    user_id: i64,
    username: String,
    expires_at: String,
}

#[derive(Debug, FromRow)]
struct HouseholdSessionLookupRow {
    user_id: String,
    username: String,
    role: String,
    expires_at: String,
}

#[derive(Debug, FromRow)]
struct UserCountRow {
    count: i64,
}

impl FromRequestParts<AppState> for AuthSession {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar
            .get(SESSION_COOKIE_NAME)
            .map(|c| c.value().trim().to_string())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| AppError::Unauthorized("Authentication required".to_string()))?;

        lookup_session(&state.pool, &token)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Invalid or expired session".to_string()))
    }
}

pub async fn lookup_optional_session(
    headers: &HeaderMap,
    pool: &SqlitePool,
) -> Result<Option<AuthSession>, AppError> {
    let jar = CookieJar::from_headers(headers);
    let Some(token) = jar
        .get(SESSION_COOKIE_NAME)
        .map(|c| c.value().trim().to_string())
        .filter(|v| !v.is_empty())
    else {
        return Ok(None);
    };

    lookup_session(pool, &token).await
}

async fn lookup_session(pool: &SqlitePool, raw_token: &str) -> Result<Option<AuthSession>, AppError> {
    let token_hash = hash_token(raw_token);
    if let Some(row) = sqlx::query_as::<_, SessionLookupRow>(
        r#"
        SELECT s.user_id, u.username, s.expires_at
        FROM auth_sessions s
        JOIN auth_user u ON u.id = s.user_id
        WHERE s.token_hash = ?
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?
    {
        let expires_at = DateTime::parse_from_rfc3339(&row.expires_at)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now() - ChronoDuration::seconds(1));

        if expires_at <= Utc::now() {
            let _ = sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
                .bind(&token_hash)
                .execute(pool)
                .await;
            return Ok(None);
        }

        return Ok(Some(AuthSession {
            user_id: row.user_id,
            account_id: "owner".to_string(),
            is_owner: true,
            username: row.username,
            role: "admin".to_string(),
            token_hash,
        }));
    }

    let Some(row) = sqlx::query_as::<_, HouseholdSessionLookupRow>(
        r#"
        SELECT s.user_id, u.username, u.role, s.expires_at
        FROM household_sessions s
        JOIN household_users u ON u.id = s.user_id
        WHERE s.token_hash = ? AND u.is_active = 1
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };

    let expires_at = DateTime::parse_from_rfc3339(&row.expires_at)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now() - ChronoDuration::seconds(1));

    if expires_at <= Utc::now() {
        let _ = sqlx::query("DELETE FROM household_sessions WHERE token_hash = ?")
            .bind(&token_hash)
            .execute(pool)
            .await;
        return Ok(None);
    }

    Ok(Some(AuthSession {
        user_id: 0,
        account_id: row.user_id,
        is_owner: false,
        username: row.username,
        role: row.role,
        token_hash,
    }))
}

pub async fn hash_password(
    password: String,
    semaphore: Arc<Semaphore>,
) -> Result<String, AppError> {
    let _permit = semaphore
        .acquire_owned()
        .await
        .map_err(|e| AppError::Internal(Box::new(e)))?;

    tokio::task::spawn_blocking(move || {
        let argon2 = Argon2::default();
        argon2
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
            .map_err(|e| {
                tracing::error!(error = %e, "Argon2 password hashing failed");
                AppError::internal(e)
            })
    })
    .await
    .map_err(AppError::internal)?
}

pub async fn verify_password(
    password: String,
    password_hash: String,
    semaphore: Arc<Semaphore>,
) -> Result<bool, AppError> {
    let _permit = semaphore
        .acquire_owned()
        .await
        .map_err(|e| AppError::Internal(Box::new(e)))?;

    tokio::task::spawn_blocking(move || {
        let parsed = match PasswordHash::new(&password_hash) {
            Ok(h) => h,
            Err(_) => return false,
        };
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
    .await
    .map_err(AppError::internal)
}

pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    SysRng
        .try_fill_bytes(&mut bytes)
        .expect("OS CSPRNG failed to generate session token");
    hex::encode(bytes)
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub async fn create_session(
    pool: &SqlitePool,
    user_id: i64,
    remember_me: bool,
) -> Result<(String, i64), AppError> {
    let token = generate_session_token();
    let token_hash = hash_token(&token);
    let now = Utc::now();
    let duration = if remember_me {
        ChronoDuration::days(SESSION_DAYS_REMEMBER)
    } else {
        ChronoDuration::hours(SESSION_HOURS_DEFAULT)
    };
    let expires_at = (now + duration).to_rfc3339();
    let created_at = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO auth_sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&token_hash)
    .bind(user_id)
    .bind(&expires_at)
    .bind(&created_at)
    .execute(pool)
    .await?;

    // Cap active sessions per user to prevent unbounded table growth.
    let _ = sqlx::query(
        r#"
        DELETE FROM auth_sessions
        WHERE user_id = ?
          AND token_hash NOT IN (
              SELECT token_hash FROM auth_sessions
              WHERE user_id = ?
              ORDER BY created_at DESC
              LIMIT ?
          )
        "#,
    )
    .bind(user_id)
    .bind(user_id)
    .bind(MAX_ACTIVE_SESSIONS)
    .execute(pool)
    .await;

    Ok((token, duration.num_seconds()))
}

pub async fn insert_session_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: i64,
    duration: ChronoDuration,
) -> Result<(String, i64), AppError> {
    let token = generate_session_token();
    let token_hash = hash_token(&token);
    let now = Utc::now();
    let expires_at = (now + duration).to_rfc3339();
    let created_at = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO auth_sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&token_hash)
    .bind(user_id)
    .bind(&expires_at)
    .bind(&created_at)
    .execute(&mut **tx)
    .await?;

    Ok((token, duration.num_seconds()))
}

pub async fn create_household_session(
    pool: &SqlitePool,
    user_id: &str,
    remember_me: bool,
) -> Result<(String, i64), AppError> {
    let token = generate_session_token();
    let token_hash = hash_token(&token);
    let now = Utc::now();
    let duration = if remember_me {
        ChronoDuration::days(SESSION_DAYS_REMEMBER)
    } else {
        ChronoDuration::hours(SESSION_HOURS_DEFAULT)
    };
    let expires_at = (now + duration).to_rfc3339();
    let created_at = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO household_sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&token_hash)
    .bind(user_id)
    .bind(&expires_at)
    .bind(&created_at)
    .execute(pool)
    .await?;

    let _ = sqlx::query(
        r#"
        DELETE FROM household_sessions
        WHERE user_id = ?
          AND token_hash NOT IN (
              SELECT token_hash FROM household_sessions
              WHERE user_id = ?
              ORDER BY created_at DESC
              LIMIT ?
          )
        "#,
    )
    .bind(user_id)
    .bind(user_id)
    .bind(MAX_ACTIVE_SESSIONS)
    .execute(pool)
    .await;

    Ok((token, duration.num_seconds()))
}

pub async fn insert_household_session_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: &str,
    duration: ChronoDuration,
) -> Result<(String, i64), AppError> {
    let token = generate_session_token();
    let token_hash = hash_token(&token);
    let now = Utc::now();
    let expires_at = (now + duration).to_rfc3339();
    let created_at = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO household_sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&token_hash)
    .bind(user_id)
    .bind(&expires_at)
    .bind(&created_at)
    .execute(&mut **tx)
    .await?;

    Ok((token, duration.num_seconds()))
}

pub async fn prune_expired_sessions(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let now = Utc::now().to_rfc3339();
    let res_owner = sqlx::query("DELETE FROM auth_sessions WHERE expires_at <= ?")
        .bind(&now)
        .execute(pool)
        .await?;
    let res_household = sqlx::query("DELETE FROM household_sessions WHERE expires_at <= ?")
        .bind(&now)
        .execute(pool)
        .await?;
    Ok(res_owner.rows_affected() + res_household.rows_affected())
}

pub async fn seed_initial_user_if_configured(
    pool: &SqlitePool,
    config: &Config,
    semaphore: Arc<Semaphore>,
) -> Result<(), AppError> {
    let count_row = sqlx::query_as::<_, UserCountRow>("SELECT COUNT(*) AS count FROM auth_user")
        .fetch_one(pool)
        .await?;

    match (&config.app_username, &config.app_password) {
        (Some(username), Some(password)) => {
            if count_row.count > 0 {
                tracing::warn!(
                    "APP_USERNAME/APP_PASSWORD are set, but auth_user is already initialized; keeping existing credentials"
                );
                return Ok(());
            }

            let clean_user = validate_username(username)?;
            validate_password(password)?;
            let password_hash = hash_password(password.clone(), semaphore).await?;
            let now = Utc::now().to_rfc3339();

            sqlx::query(
                "INSERT INTO auth_user (id, username, password_hash, created_at, updated_at) VALUES (1, ?, ?, ?, ?)",
            )
            .bind(&clean_user)
            .bind(&password_hash)
            .bind(&now)
            .bind(&now)
            .execute(pool)
            .await?;

            tracing::info!(username = %clean_user, "Seeded initial auth_user from environment variables");
        }
        (Some(_), None) | (None, Some(_)) => {
            if count_row.count == 0 {
                return Err(AppError::BadRequest(
                    "Both APP_USERNAME and APP_PASSWORD (or APP_PASSWORD_FILE) must be set together when auth_user is uninitialized".to_string(),
                ));
            }
        }
        (None, None) => {}
    }

    Ok(())
}

pub fn validate_username(username: &str) -> Result<String, AppError> {
    let trimmed = username.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_USERNAME_LEN {
        return Err(AppError::BadRequest(format!(
            "Username must be between 1 and {MAX_USERNAME_LEN} characters"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn validate_password(password: &str) -> Result<(), AppError> {
    if password.len() < MIN_PASSWORD_LEN {
        return Err(AppError::BadRequest(format!(
            "Password must be at least {MIN_PASSWORD_LEN} characters"
        )));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::BadRequest(format!(
            "Password must be at most {MAX_PASSWORD_LEN} characters"
        )));
    }
    Ok(())
}

pub fn should_set_secure_cookie(
    mode: CookieSecureMode,
    headers: &HeaderMap,
    trust_proxy: bool,
) -> bool {
    match mode {
        CookieSecureMode::True => true,
        CookieSecureMode::False => false,
        CookieSecureMode::Auto => {
            if !trust_proxy {
                return false;
            }
            headers
                .get("x-forwarded-proto")
                .and_then(|v| v.to_str().ok())
                .map(|proto| {
                    proto
                        .split(',')
                        .next()
                        .map(str::trim)
                        .is_some_and(|p| p.eq_ignore_ascii_case("https"))
                })
                .unwrap_or(false)
        }
    }
}

pub fn build_session_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    let secure_part = if secure { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age_secs}{secure_part}"
    )
}

pub fn clear_session_cookie(secure: bool) -> String {
    let secure_part = if secure { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{secure_part}"
    )
}
