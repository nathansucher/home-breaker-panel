use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use chrono::{DateTime, Days, Duration as ChronoDuration, Utc};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
use serde::Serialize;
use serde_json::json;
use sqlx::{FromRow, SqlitePool};
use tokio::sync::Mutex;
use tokio::task::JoinSet;

use crate::error::AppError;

pub const VALID_CHANNEL_TYPES: &[&str] = &["ntfy", "pushover", "discord", "slack", "webhook"];

#[derive(Debug, Clone, FromRow)]
pub struct NotificationChannelRow {
    pub id: String,
    pub name: String,
    pub channel_type: String,
    pub endpoint_url: String,
    pub auth_token: String,
    pub user_key: String,
    pub is_enabled: i64,
    pub notify_overdue: i64,
    pub notify_due_soon_days: i64,
    pub notify_warranty_days: i64,
    pub notify_low_stock: i64,
    pub digest_interval_hours: i64,
    pub last_sent_at: Option<String>,
    pub last_status: String,
    pub last_error: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DigestCounts {
    pub overdue_tasks: i64,
    pub due_soon_tasks: i64,
    pub expiring_warranties: i64,
    pub low_stock_consumables: i64,
}

#[derive(Debug, Clone)]
pub struct DigestPayload {
    pub title: String,
    pub message: String,
    pub generated_at: String,
    pub counts: DigestCounts,
}

#[derive(Debug, FromRow)]
struct CountRow {
    count: i64,
}

#[derive(Debug, FromRow)]
struct NamedDateRow {
    name: String,
    date: Option<String>,
}

#[derive(Debug, FromRow)]
struct ConsumableAlertRow {
    name: String,
    quantity_on_hand: i64,
    reorder_threshold: i64,
}

#[derive(Debug, Serialize)]
pub struct DigestRunSummary {
    pub channels_checked: usize,
    pub channels_sent: usize,
    pub channels_skipped: usize,
    pub channels_failed: usize,
}

pub fn is_blocked_notification_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_link_local(),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return mapped.is_link_local();
            }
            if let Some(compat) = v6.to_ipv4()
                && compat.is_link_local()
            {
                return true;
            }
            // Block IPv6 link-local (fe80::/10) and AWS IPv6 IMDS (fd00:ec2::254).
            let aws_imds = Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254);
            (v6.segments()[0] & 0xffc0) == 0xfe80 || v6 == aws_imds
        }
    }
}

pub struct SafeDnsResolver;

impl Resolve for SafeDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .collect();
            for addr in &addrs {
                if is_blocked_notification_ip(addr.ip()) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "Resolved address is link-local or cloud metadata",
                    ))
                        as Box<dyn std::error::Error + Send + Sync>);
                }
            }
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

pub fn validate_notification_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 500 {
        return Err(AppError::BadRequest(
            "Notification endpoint URL is required and must be at most 500 characters".to_string(),
        ));
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| AppError::BadRequest("Invalid notification endpoint URL".to_string()))?;

    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err(AppError::BadRequest(
            "Notification endpoint URL must use http:// or https://".to_string(),
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::BadRequest(
            "Notification endpoint URL must not contain embedded credentials".to_string(),
        ));
    }
    let Some(host_str) = parsed.host_str() else {
        return Err(AppError::BadRequest(
            "Notification endpoint URL must include a host".to_string(),
        ));
    };
    let host_lower = host_str
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host_lower == "metadata.google.internal" || host_lower == "metadata.goog" {
        return Err(AppError::BadRequest(
            "Cloud metadata endpoints are not allowed".to_string(),
        ));
    }
    if let Ok(ip) = host_lower.parse::<IpAddr>()
        && is_blocked_notification_ip(ip)
    {
        return Err(AppError::BadRequest(
            "Link-local and metadata IP addresses are not allowed".to_string(),
        ));
    }

    Ok(trimmed.to_string())
}

fn truncate_chars(msg: &str, max_chars: usize) -> String {
    let mut chars = msg.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

fn truncate_err(msg: &str) -> String {
    truncate_chars(msg, 300)
}

pub async fn build_digest(
    pool: &SqlitePool,
    channel: &NotificationChannelRow,
) -> Result<Option<DigestPayload>, AppError> {
    let today_date = Utc::now().date_naive();
    let today = today_date.format("%Y-%m-%d").to_string();

    let mut sections: Vec<String> = Vec::new();
    let mut overdue_count = 0i64;
    let mut due_soon_count = 0i64;
    let mut warranty_count = 0i64;
    let mut low_stock_count = 0i64;

    if channel.notify_overdue != 0 {
        overdue_count = sqlx::query_as::<_, CountRow>(
            "SELECT COUNT(*) AS count FROM maintenance_tasks WHERE status = 'active' AND next_due_date IS NOT NULL AND next_due_date < ?",
        )
        .bind(&today)
        .fetch_one(pool)
        .await?
        .count;

        if overdue_count > 0 {
            let items = sqlx::query_as::<_, NamedDateRow>(
                "SELECT title AS name, next_due_date AS date FROM maintenance_tasks WHERE status = 'active' AND next_due_date IS NOT NULL AND next_due_date < ? ORDER BY next_due_date ASC LIMIT 5",
            )
            .bind(&today)
            .fetch_all(pool)
            .await?;
            let lines: Vec<String> = items
                .into_iter()
                .map(|r| format!("- {} (due {})", r.name, r.date.unwrap_or_default()))
                .collect();
            sections.push(format!("Overdue Maintenance ({overdue_count}):\n{}", lines.join("\n")));
        }
    }

    if channel.notify_due_soon_days > 0 {
        let cutoff = today_date
            .checked_add_days(Days::new(channel.notify_due_soon_days as u64))
            .unwrap_or(today_date)
            .format("%Y-%m-%d")
            .to_string();
        due_soon_count = sqlx::query_as::<_, CountRow>(
            "SELECT COUNT(*) AS count FROM maintenance_tasks WHERE status = 'active' AND next_due_date IS NOT NULL AND next_due_date >= ? AND next_due_date <= ?",
        )
        .bind(&today)
        .bind(&cutoff)
        .fetch_one(pool)
        .await?
        .count;

        if due_soon_count > 0 {
            let items = sqlx::query_as::<_, NamedDateRow>(
                "SELECT title AS name, next_due_date AS date FROM maintenance_tasks WHERE status = 'active' AND next_due_date IS NOT NULL AND next_due_date >= ? AND next_due_date <= ? ORDER BY next_due_date ASC LIMIT 5",
            )
            .bind(&today)
            .bind(&cutoff)
            .fetch_all(pool)
            .await?;
            let lines: Vec<String> = items
                .into_iter()
                .map(|r| format!("- {} (due {})", r.name, r.date.unwrap_or_default()))
                .collect();
            sections.push(format!(
                "Due Soon within {}d ({due_soon_count}):\n{}",
                channel.notify_due_soon_days,
                lines.join("\n")
            ));
        }
    }

    if channel.notify_warranty_days > 0 {
        let cutoff = today_date
            .checked_add_days(Days::new(channel.notify_warranty_days as u64))
            .unwrap_or(today_date)
            .format("%Y-%m-%d")
            .to_string();
        warranty_count = sqlx::query_as::<_, CountRow>(
            "SELECT COUNT(*) AS count FROM assets WHERE status != 'retired' AND warranty_expires_date IS NOT NULL AND warranty_expires_date >= ? AND warranty_expires_date <= ?",
        )
        .bind(&today)
        .bind(&cutoff)
        .fetch_one(pool)
        .await?
        .count;

        if warranty_count > 0 {
            let items = sqlx::query_as::<_, NamedDateRow>(
                "SELECT name, warranty_expires_date AS date FROM assets WHERE status != 'retired' AND warranty_expires_date IS NOT NULL AND warranty_expires_date >= ? AND warranty_expires_date <= ? ORDER BY warranty_expires_date ASC LIMIT 5",
            )
            .bind(&today)
            .bind(&cutoff)
            .fetch_all(pool)
            .await?;
            let lines: Vec<String> = items
                .into_iter()
                .map(|r| format!("- {} (expires {})", r.name, r.date.unwrap_or_default()))
                .collect();
            sections.push(format!(
                "Expiring Warranties within {}d ({warranty_count}):\n{}",
                channel.notify_warranty_days,
                lines.join("\n")
            ));
        }
    }

    if channel.notify_low_stock != 0 {
        low_stock_count = sqlx::query_as::<_, CountRow>(
            "SELECT COUNT(*) AS count FROM consumables WHERE quantity_on_hand <= reorder_threshold",
        )
        .fetch_one(pool)
        .await?
        .count;

        if low_stock_count > 0 {
            let items = sqlx::query_as::<_, ConsumableAlertRow>(
                "SELECT name, quantity_on_hand, reorder_threshold FROM consumables WHERE quantity_on_hand <= reorder_threshold ORDER BY quantity_on_hand ASC, LOWER(name) ASC LIMIT 5",
            )
            .fetch_all(pool)
            .await?;
            let lines: Vec<String> = items
                .into_iter()
                .map(|r| {
                    format!(
                        "- {} ({} on hand, reorder at {})",
                        r.name, r.quantity_on_hand, r.reorder_threshold
                    )
                })
                .collect();
            sections.push(format!(
                "Low-Stock Consumables ({low_stock_count}):\n{}",
                lines.join("\n")
            ));
        }
    }

    if sections.is_empty() {
        return Ok(None);
    }

    let total = overdue_count + due_soon_count + warranty_count + low_stock_count;
    Ok(Some(DigestPayload {
        title: format!("Home Ops Digest ({total} items)"),
        message: sections.join("\n\n"),
        generated_at: Utc::now().to_rfc3339(),
        counts: DigestCounts {
            overdue_tasks: overdue_count,
            due_soon_tasks: due_soon_count,
            expiring_warranties: warranty_count,
            low_stock_consumables: low_stock_count,
        },
    }))
}

pub async fn send_channel_notification(
    client: &reqwest::Client,
    channel: &NotificationChannelRow,
    digest: &DigestPayload,
) -> Result<(), String> {
    let mut headers = HeaderMap::new();
    let req = match channel.channel_type.as_str() {
        "ntfy" => {
            if let Ok(val) = HeaderValue::from_str(&digest.title) {
                headers.insert("Title", val);
            }
            if !channel.auth_token.is_empty()
                && let Ok(val) = HeaderValue::from_str(&format!("Bearer {}", channel.auth_token))
            {
                headers.insert(AUTHORIZATION, val);
            }
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            client
                .post(&channel.endpoint_url)
                .headers(headers)
                .body(digest.message.clone())
        }
        "pushover" => {
            let body = json!({
                "token": channel.auth_token,
                "user": channel.user_key,
                "title": digest.title,
                "message": digest.message,
            });
            client.post(&channel.endpoint_url).json(&body)
        }
        "discord" => {
            let content = truncate_chars(
                &format!("**{}**\n{}", digest.title, digest.message),
                1950,
            );
            client
                .post(&channel.endpoint_url)
                .json(&json!({ "content": content }))
        }
        "slack" => {
            let text = format!("*{}*\n{}", digest.title, digest.message);
            client
                .post(&channel.endpoint_url)
                .json(&json!({ "text": text }))
        }
        _ => {
            if !channel.auth_token.is_empty()
                && let Ok(val) = HeaderValue::from_str(&format!("Bearer {}", channel.auth_token))
            {
                headers.insert(AUTHORIZATION, val);
            }
            let body = json!({
                "event": "home_ops_digest",
                "title": digest.title,
                "message": digest.message,
                "generated_at": digest.generated_at,
                "counts": digest.counts,
            });
            client
                .post(&channel.endpoint_url)
                .headers(headers)
                .json(&body)
        }
    };

    let resp = req
        .send()
        .await
        .map_err(|e| truncate_err(&format!("HTTP request failed: {e}")))?;

    let status = resp.status();
    if status.is_success() {
        Ok(())
    } else {
        Err(format!("Endpoint returned HTTP {}", status.as_u16()))
    }
}

pub async fn record_channel_result(
    pool: &SqlitePool,
    channel_id: &str,
    result: &Result<(), String>,
    update_last_sent: bool,
) {
    let now = Utc::now().to_rfc3339();
    match result {
        Ok(()) => {
            if update_last_sent {
                let _ = sqlx::query(
                    "UPDATE notification_channels SET last_sent_at = ?, last_status = 'ok', last_error = '', updated_at = ? WHERE id = ?",
                )
                .bind(&now)
                .bind(&now)
                .bind(channel_id)
                .execute(pool)
                .await;
            } else {
                let _ = sqlx::query(
                    "UPDATE notification_channels SET last_status = 'ok', last_error = '', updated_at = ? WHERE id = ?",
                )
                .bind(&now)
                .bind(channel_id)
                .execute(pool)
                .await;
            }
        }
        Err(err) => {
            let clean = truncate_err(err);
            let _ = sqlx::query(
                "UPDATE notification_channels SET last_status = 'error', last_error = ?, updated_at = ? WHERE id = ?",
            )
            .bind(&clean)
            .bind(&now)
            .bind(channel_id)
            .execute(pool)
            .await;
        }
    }
}

pub async fn run_due_digests(
    pool: &SqlitePool,
    client: &reqwest::Client,
    digest_lock: &Mutex<()>,
    force_all: bool,
) -> DigestRunSummary {
    let _guard = digest_lock.lock().await;
    let channels = match sqlx::query_as::<_, NotificationChannelRow>(
        "SELECT * FROM notification_channels WHERE is_enabled = 1 ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await
    {
        Ok(list) => list,
        Err(err) => {
            tracing::error!(error = %err, "Failed loading notification channels for digest run");
            return DigestRunSummary {
                channels_checked: 0,
                channels_sent: 0,
                channels_skipped: 0,
                channels_failed: 0,
            };
        }
    };

    let now = Utc::now();
    let mut summary = DigestRunSummary {
        channels_checked: channels.len(),
        channels_sent: 0,
        channels_skipped: 0,
        channels_failed: 0,
    };

    let mut pending: Vec<(NotificationChannelRow, DigestPayload)> = Vec::new();
    for ch in channels {
        if !force_all
            && let Some(ref sent_raw) = ch.last_sent_at
            && let Ok(last_sent) = DateTime::parse_from_rfc3339(sent_raw)
        {
            let due_at =
                last_sent.with_timezone(&Utc) + ChronoDuration::hours(ch.digest_interval_hours);
            if now < due_at {
                summary.channels_skipped += 1;
                continue;
            }
        }

        let digest = match build_digest(pool, &ch).await {
            Ok(Some(d)) => d,
            Ok(None) => {
                summary.channels_skipped += 1;
                continue;
            }
            Err(err) => {
                tracing::error!(error = %err, channel_id = %ch.id, "Failed building notification digest");
                summary.channels_failed += 1;
                continue;
            }
        };

        pending.push((ch, digest));
    }

    let mut join_set = JoinSet::new();
    for (ch, digest) in pending {
        let client_clone = client.clone();
        join_set.spawn(async move {
            let result = send_channel_notification(&client_clone, &ch, &digest).await;
            (ch.id, result)
        });
    }

    while let Some(joined) = join_set.join_next().await {
        match joined {
            Ok((channel_id, result)) => {
                record_channel_result(pool, &channel_id, &result, true).await;
                match result {
                    Ok(()) => summary.channels_sent += 1,
                    Err(_) => summary.channels_failed += 1,
                }
            }
            Err(err) => {
                tracing::error!(error = %err, "Notification dispatch task panicked");
                summary.channels_failed += 1;
            }
        }
    }

    summary
}
