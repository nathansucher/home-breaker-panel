use std::collections::BTreeMap;
use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Path, State};
use axum::http::{Extensions, HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::auth::rate_limit::extract_client_ip;
use crate::auth::{generate_session_token, hash_token, AuthSession};
use crate::domain::maintenance_schedule::validate_enum;
use crate::domain::validation::{validate_max_len, MAX_NAME_LEN};
use crate::error::AppError;
use crate::routes::OkResponse;
use crate::AppState;

const VALID_SHARE_SCOPES: &[&str] = &["emergency", "contractor"];

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct ShareLinkDto {
    pub id: String,
    pub label: String,
    pub scope: String,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
    pub last_used_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateShareLinkPayload {
    pub label: String,
    #[serde(default = "default_scope")]
    pub scope: String,
    pub expires_in_days: Option<i64>,
}

fn default_scope() -> String {
    "emergency".to_string()
}

#[derive(Debug, Serialize)]
pub struct CreatedShareLinkResponse {
    pub link: ShareLinkDto,
    pub token: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PublicShutoffPinDto {
    pub id: String,
    pub name: String,
    pub floor_name: String,
    pub room_name: Option<String>,
    pub system_layer: String,
    pub pin_type: String,
    pub notes: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PublicPanelSummaryDto {
    pub id: String,
    pub name: String,
    pub location: String,
    pub panel_role: String,
    pub main_amperage: Option<i64>,
    pub voltage: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PublicVendorDto {
    pub id: String,
    pub name: String,
    pub trade: String,
    pub phone: String,
    pub email: String,
    pub license_number: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicBreakerDto {
    pub label: String,
    pub slots_summary: String,
    pub amperage: Option<i64>,
    pub poles: i64,
    pub category: String,
    pub protection_type: String,
    pub is_generator_backed: bool,
    pub is_on: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicContractorPanelDto {
    pub id: String,
    pub name: String,
    pub location: String,
    pub panel_role: String,
    pub main_amperage: Option<i64>,
    pub voltage: String,
    pub breakers: Vec<PublicBreakerDto>,
}

#[derive(Debug, Serialize)]
pub struct PublicShareDto {
    pub label: String,
    pub scope: String,
    pub expires_at: Option<String>,
    pub shutoff_pins: Vec<PublicShutoffPinDto>,
    pub main_panels: Vec<PublicPanelSummaryDto>,
    pub emergency_vendors: Vec<PublicVendorDto>,
    pub panels: Vec<PublicContractorPanelDto>,
}

#[derive(Debug, FromRow)]
struct ShareLookupRow {
    id: String,
    label: String,
    scope: String,
    expires_at: Option<String>,
}

#[derive(Debug, FromRow)]
struct RawBreakerRow {
    id: String,
    panel_id: String,
    label: String,
    amperage: Option<i64>,
    poles: i64,
    category: String,
    protection_type: String,
    is_generator_backed: i64,
    is_on: i64,
}

#[derive(Debug, FromRow)]
struct RawSlotRow {
    breaker_id: String,
    slot_number: i64,
    half_slot: String,
}

pub async fn list_share_links(
    State(state): State<AppState>,
    _session: AuthSession,
) -> Result<Json<Vec<ShareLinkDto>>, AppError> {
    let items = sqlx::query_as::<_, ShareLinkDto>(
        r#"
        SELECT id, label, scope, expires_at, revoked_at, last_used_at, created_at, updated_at
        FROM share_links
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(items))
}

pub async fn create_share_link(
    State(state): State<AppState>,
    _session: AuthSession,
    Json(payload): Json<CreateShareLinkPayload>,
) -> Result<(StatusCode, Json<CreatedShareLinkResponse>), AppError> {
    let label = payload.label.trim();
    if label.is_empty() {
        return Err(AppError::BadRequest("Share link label is required".to_string()));
    }
    validate_max_len(label, MAX_NAME_LEN, "Share link label")?;
    validate_enum(&payload.scope, VALID_SHARE_SCOPES, "scope")?;

    let now = Utc::now();
    let expires_at = match payload.expires_in_days {
        Some(days) => {
            if !(1..=365).contains(&days) {
                return Err(AppError::BadRequest(
                    "expires_in_days must be between 1 and 365".to_string(),
                ));
            }
            Some((now + ChronoDuration::days(days)).to_rfc3339())
        }
        None => None,
    };

    let id = Uuid::new_v4().to_string();
    let token = generate_session_token();
    let token_hash = hash_token(&token);
    let now_str = now.to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO share_links (id, label, token_hash, scope, expires_at, revoked_at, last_used_at, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, NULL, NULL, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(label)
    .bind(&token_hash)
    .bind(&payload.scope)
    .bind(&expires_at)
    .bind(&now_str)
    .bind(&now_str)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(CreatedShareLinkResponse {
            link: ShareLinkDto {
                id,
                label: label.to_string(),
                scope: payload.scope,
                expires_at,
                revoked_at: None,
                last_used_at: None,
                created_at: now_str.clone(),
                updated_at: now_str,
            },
            token,
        }),
    ))
}

pub async fn delete_share_link(
    State(state): State<AppState>,
    _session: AuthSession,
    Path(id): Path<String>,
) -> Result<Json<OkResponse>, AppError> {
    let res = sqlx::query("DELETE FROM share_links WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Share link '{id}' not found")));
    }
    Ok(Json(OkResponse { ok: true }))
}

fn format_slots_summary(slots: &BTreeMap<i64, Vec<String>>) -> String {
    slots
        .iter()
        .map(|(num, halves)| {
            if halves.len() >= 2 {
                format!("{num}")
            } else {
                format!("{num}{}", halves.first().map(String::as_str).unwrap_or(""))
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub async fn get_public_share(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Result<Json<PublicShareDto>, AppError> {
    let ip = extract_client_ip(
        &headers,
        extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0),
        state.config.trust_proxy,
    );
    if let Err(retry_after) = state
        .share_rate_limiter
        .check_and_record(&format!("share:{ip}"))
    {
        return Err(AppError::TooManyRequests(format!(
            "Too many requests. Try again in {retry_after} seconds."
        )));
    }

    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(AppError::NotFound("Share link not found or expired".to_string()));
    }
    let token_hash = hash_token(trimmed);
    let link = sqlx::query_as::<_, ShareLookupRow>(
        r#"
        SELECT id, label, scope, expires_at
        FROM share_links
        WHERE token_hash = ? AND revoked_at IS NULL
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Share link not found or expired".to_string()))?;

    if let Some(ref exp) = link.expires_at {
        let parsed = DateTime::parse_from_rfc3339(exp)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now() - ChronoDuration::seconds(1));
        if parsed <= Utc::now() {
            return Err(AppError::NotFound("Share link not found or expired".to_string()));
        }
    }

    let now_str = Utc::now().to_rfc3339();
    let _ = sqlx::query("UPDATE share_links SET last_used_at = ?, updated_at = ? WHERE id = ?")
        .bind(&now_str)
        .bind(&now_str)
        .bind(&link.id)
        .execute(&state.pool)
        .await;

    let shutoff_pins = sqlx::query_as::<_, PublicShutoffPinDto>(
        r#"
        SELECT sp.id, sp.name, fl.name AS floor_name, r.name AS room_name,
               sp.system_layer, sp.pin_type, sp.notes
        FROM system_pins sp
        JOIN floors fl ON fl.id = sp.floor_id
        LEFT JOIN rooms r ON r.id = sp.room_id
        WHERE sp.is_emergency_shutoff = 1
        ORDER BY sp.system_layer ASC, fl.level_order ASC, sp.name ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let main_panels = sqlx::query_as::<_, PublicPanelSummaryDto>(
        r#"
        SELECT id, name, location, panel_role, main_amperage, voltage
        FROM panels
        WHERE status = 'active' AND panel_role IN ('main_service', 'meter_main')
        ORDER BY sort_order ASC, name ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let emergency_vendors = sqlx::query_as::<_, PublicVendorDto>(
        r#"
        SELECT id, name, trade, phone, email, license_number
        FROM vendors
        WHERE trade IN ('electrical', 'plumbing', 'hvac', 'roofing')
        ORDER BY trade ASC, name ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut panels = Vec::new();
    if link.scope == "contractor" {
        let active_panels = sqlx::query_as::<_, PublicPanelSummaryDto>(
            r#"
            SELECT id, name, location, panel_role, main_amperage, voltage
            FROM panels
            WHERE status = 'active'
            ORDER BY sort_order ASC, name ASC
            "#,
        )
        .fetch_all(&state.pool)
        .await?;

        let raw_breakers = sqlx::query_as::<_, RawBreakerRow>(
            r#"
            SELECT b.id, b.panel_id, b.label, b.amperage, b.poles, b.category,
                   b.protection_type, b.is_generator_backed, b.is_on
            FROM breakers b
            JOIN panels p ON p.id = b.panel_id
            WHERE p.status = 'active'
            ORDER BY b.label ASC
            "#,
        )
        .fetch_all(&state.pool)
        .await?;

        let raw_slots = sqlx::query_as::<_, RawSlotRow>(
            r#"
            SELECT bs.breaker_id, bs.slot_number, bs.half_slot
            FROM breaker_slots bs
            JOIN breakers b ON b.id = bs.breaker_id
            JOIN panels p ON p.id = b.panel_id
            WHERE p.status = 'active'
            ORDER BY bs.slot_number ASC, bs.half_slot ASC
            "#,
        )
        .fetch_all(&state.pool)
        .await?;

        let mut slots_by_breaker: BTreeMap<String, BTreeMap<i64, Vec<String>>> = BTreeMap::new();
        for s in raw_slots {
            slots_by_breaker
                .entry(s.breaker_id)
                .or_default()
                .entry(s.slot_number)
                .or_default()
                .push(s.half_slot);
        }

        type KeyedBreaker = ((i64, String, String), PublicBreakerDto);
        let mut breakers_by_panel: BTreeMap<String, Vec<KeyedBreaker>> = BTreeMap::new();
        for b in raw_breakers {
            let slot_map = slots_by_breaker.get(&b.id);
            let slots_summary = slot_map.map(format_slots_summary).unwrap_or_default();
            let sort_key = slot_map
                .and_then(|m| {
                    m.iter().next().map(|(num, halves)| {
                        (*num, halves.first().cloned().unwrap_or_default(), b.label.clone())
                    })
                })
                .unwrap_or((i64::MAX, String::new(), b.label.clone()));
            breakers_by_panel
                .entry(b.panel_id)
                .or_default()
                .push((
                    sort_key,
                    PublicBreakerDto {
                        label: b.label,
                        slots_summary,
                        amperage: b.amperage,
                        poles: b.poles,
                        category: b.category,
                        protection_type: b.protection_type,
                        is_generator_backed: b.is_generator_backed != 0,
                        is_on: b.is_on != 0,
                    },
                ));
        }

        for p in active_panels {
            let mut keyed_breakers = breakers_by_panel.remove(&p.id).unwrap_or_default();
            keyed_breakers.sort_by(|a, b| a.0.cmp(&b.0));
            let breakers = keyed_breakers.into_iter().map(|(_, dto)| dto).collect();
            panels.push(PublicContractorPanelDto {
                id: p.id,
                name: p.name,
                location: p.location,
                panel_role: p.panel_role,
                main_amperage: p.main_amperage,
                voltage: p.voltage,
                breakers,
            });
        }
    }

    Ok(Json(PublicShareDto {
        label: link.label,
        scope: link.scope,
        expires_at: link.expires_at,
        shutoff_pins,
        main_panels,
        emergency_vendors,
        panels,
    }))
}
