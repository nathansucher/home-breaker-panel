use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::auth::{
    hash_password, validate_password, validate_username, AuthSession, VALID_USER_ROLES,
};
use crate::domain::maintenance_schedule::validate_enum;
use crate::error::AppError;
use crate::routes::OkResponse;
use crate::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct UserDto {
    pub id: String,
    pub username: String,
    pub role: String,
    pub is_active: bool,
    pub is_owner: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, FromRow)]
struct OwnerRow {
    username: String,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, FromRow)]
struct HouseholdUserRow {
    id: String,
    username: String,
    role: String,
    is_active: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, FromRow)]
struct ExistsRow {
    #[allow(dead_code)]
    id: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserPayload {
    pub username: String,
    pub password: String,
    #[serde(default = "default_member_role")]
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserPayload {
    pub role: Option<String>,
    pub is_active: Option<bool>,
    pub password: Option<String>,
}

fn default_member_role() -> String {
    "member".to_string()
}

pub async fn list_users(
    State(state): State<AppState>,
    _session: AuthSession,
) -> Result<Json<Vec<UserDto>>, AppError> {
    let mut users = Vec::new();
    if let Some(owner) = sqlx::query_as::<_, OwnerRow>(
        "SELECT username, created_at, updated_at FROM auth_user WHERE id = 1",
    )
    .fetch_optional(&state.pool)
    .await?
    {
        users.push(UserDto {
            id: "owner".to_string(),
            username: owner.username,
            role: "admin".to_string(),
            is_active: true,
            is_owner: true,
            created_at: owner.created_at,
            updated_at: owner.updated_at,
        });
    }

    let rows = sqlx::query_as::<_, HouseholdUserRow>(
        "SELECT id, username, role, is_active, created_at, updated_at FROM household_users ORDER BY LOWER(username) ASC",
    )
    .fetch_all(&state.pool)
    .await?;

    for r in rows {
        users.push(UserDto {
            id: r.id,
            username: r.username,
            role: r.role,
            is_active: r.is_active != 0,
            is_owner: false,
            created_at: r.created_at,
            updated_at: r.updated_at,
        });
    }

    Ok(Json(users))
}

pub async fn create_user(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<CreateUserPayload>,
) -> Result<(StatusCode, Json<UserDto>), AppError> {
    let username = validate_username(&payload.username)?;
    validate_password(&payload.password)?;
    validate_enum(&payload.role, VALID_USER_ROLES, "role")?;

    let owner_conflict = sqlx::query_as::<_, ExistsRow>(
        "SELECT CAST(id AS TEXT) AS id FROM auth_user WHERE LOWER(username) = LOWER(?)",
    )
    .bind(&username)
    .fetch_optional(&state.pool)
    .await?;
    if owner_conflict.is_some() {
        return Err(AppError::Conflict(format!(
            "Username '{username}' is already taken"
        )));
    }

    let existing = sqlx::query_as::<_, ExistsRow>(
        "SELECT id FROM household_users WHERE LOWER(username) = LOWER(?)",
    )
    .bind(&username)
    .fetch_optional(&state.pool)
    .await?;
    if existing.is_some() {
        return Err(AppError::Conflict(format!(
            "Username '{username}' is already taken"
        )));
    }

    let password_hash = hash_password(payload.password, state.hash_semaphore.clone()).await?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    let res = sqlx::query(
        r#"
        INSERT INTO household_users (id, username, password_hash, role, is_active, created_at, updated_at)
        VALUES (?, ?, ?, ?, 1, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&username)
    .bind(&password_hash)
    .bind(&payload.role)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await;

    if let Err(err) = res {
        if let sqlx::Error::Database(db_err) = &err
            && db_err.is_unique_violation()
        {
            return Err(AppError::Conflict(format!(
                "Username '{username}' is already taken"
            )));
        }
        return Err(err.into());
    }

    Ok((
        StatusCode::CREATED,
        Json(UserDto {
            id,
            username,
            role: payload.role,
            is_active: true,
            is_owner: false,
            created_at: now.clone(),
            updated_at: now,
        }),
    ))
}

pub async fn update_user(
    State(state): State<AppState>,
    session: AuthSession,
    Path(id): Path<String>,
    Json(payload): Json<UpdateUserPayload>,
) -> Result<Json<UserDto>, AppError> {
    if id == "owner" {
        return Err(AppError::BadRequest(
            "The primary owner account cannot be modified here".to_string(),
        ));
    }

    let existing = sqlx::query_as::<_, HouseholdUserRow>(
        "SELECT id, username, role, is_active, created_at, updated_at FROM household_users WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("User '{id}' not found")))?;

    let next_role = match payload.role.as_deref() {
        Some(r) => {
            validate_enum(r, VALID_USER_ROLES, "role")?;
            r.to_string()
        }
        None => existing.role.clone(),
    };
    let next_active = payload.is_active.unwrap_or(existing.is_active != 0);

    if session.account_id == id && (next_role != "admin" || !next_active) {
        return Err(AppError::BadRequest(
            "You cannot demote or deactivate your own active admin account".to_string(),
        ));
    }

    let new_hash = match payload.password.as_deref() {
        Some(pw) if !pw.is_empty() => {
            validate_password(pw)?;
            Some(hash_password(pw.to_string(), state.hash_semaphore.clone()).await?)
        }
        _ => None,
    };

    let revoke_sessions =
        !next_active || next_role != existing.role || new_hash.is_some();
    let now = Utc::now().to_rfc3339();

    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    if let Some(ref hash) = new_hash {
        sqlx::query(
            "UPDATE household_users SET role = ?, is_active = ?, password_hash = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&next_role)
        .bind(if next_active { 1i64 } else { 0i64 })
        .bind(hash)
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE household_users SET role = ?, is_active = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&next_role)
        .bind(if next_active { 1i64 } else { 0i64 })
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    }

    if revoke_sessions {
        sqlx::query("DELETE FROM household_sessions WHERE user_id = ?")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    Ok(Json(UserDto {
        id: existing.id,
        username: existing.username,
        role: next_role,
        is_active: next_active,
        is_owner: false,
        created_at: existing.created_at,
        updated_at: now,
    }))
}

pub async fn delete_user(
    State(state): State<AppState>,
    session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    if id == "owner" {
        return Err(AppError::BadRequest(
            "The primary owner account cannot be deleted".to_string(),
        ));
    }
    if session.account_id == id {
        return Err(AppError::BadRequest(
            "You cannot delete your own active account".to_string(),
        ));
    }

    let res = sqlx::query("DELETE FROM household_users WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("User '{id}' not found")));
    }

    Ok(Json(OkResponse { ok: true }))
}
