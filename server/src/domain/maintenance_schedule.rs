use chrono::{Datelike, Days, Months, NaiveDate};

use crate::error::AppError;
use crate::models::maintenance::MaintenanceTaskDto;

pub const VALID_MAINTENANCE_CATEGORIES: &[&str] = &[
    "hvac",
    "plumbing",
    "electrical",
    "exterior",
    "appliance",
    "safety",
    "yard",
    "general",
];

pub const VALID_PRIORITIES: &[&str] = &["low", "normal", "high"];
pub const VALID_MAINTENANCE_STATUSES: &[&str] = &["active", "paused", "archived"];
pub const VALID_SCHEDULE_TYPES: &[&str] = &["interval", "seasonal", "one_time"];
pub const VALID_INTERVAL_UNITS: &[&str] = &["days", "weeks", "months", "years"];
pub const VALID_ANCHOR_MODES: &[&str] = &["completion", "schedule"];

pub fn validate_iso_date(raw: &str, field: &str) -> Result<NaiveDate, AppError> {
    let trimmed = raw.trim();
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest(format!("{field} must be a valid date in YYYY-MM-DD format"))
    })
}

pub fn validate_enum(value: &str, allowed: &[&str], field: &str) -> Result<(), AppError> {
    if !allowed.contains(&value) {
        return Err(AppError::BadRequest(format!(
            "Invalid {field} '{value}'. Expected one of: {}",
            allowed.join(", ")
        )));
    }
    Ok(())
}

fn add_interval(date: NaiveDate, value: i64, unit: &str) -> Option<NaiveDate> {
    if value <= 0 {
        return None;
    }
    match unit {
        "days" => {
            let days = u64::try_from(value).ok()?;
            date.checked_add_days(Days::new(days))
        }
        "weeks" => {
            let days = u64::try_from(value.checked_mul(7)?).ok()?;
            date.checked_add_days(Days::new(days))
        }
        "months" => {
            let months = u32::try_from(value).ok()?;
            date.checked_add_months(Months::new(months))
        }
        "years" => {
            let months = u32::try_from(value.checked_mul(12)?).ok()?;
            date.checked_add_months(Months::new(months))
        }
        _ => None,
    }
}

pub fn compute_next_due_date(
    schedule_type: &str,
    interval_value: Option<i64>,
    interval_unit: Option<&str>,
    anchor_mode: &str,
    current_due: Option<&str>,
    completed_date: NaiveDate,
) -> Option<String> {
    if schedule_type == "one_time" {
        return None;
    }
    let val = interval_value?;
    let unit = interval_unit?;
    if val <= 0 {
        return None;
    }

    let next = if anchor_mode == "schedule"
        && let Some(due_str) = current_due
        && let Ok(due_date) = NaiveDate::parse_from_str(due_str.trim(), "%Y-%m-%d")
    {
        // Compute multiples k >= 1 from the original due_date so month-end dates never drift
        // and large overdue gaps resolve in O(1) without hitting an iteration cap.
        let initial_k: i64 = if completed_date < due_date {
            1
        } else {
            match unit {
                "days" => {
                    let diff_days = (completed_date - due_date).num_days();
                    diff_days / val + 1
                }
                "weeks" => {
                    let diff_days = (completed_date - due_date).num_days();
                    let step_days = val.checked_mul(7)?;
                    diff_days / step_days + 1
                }
                "months" => {
                    let diff_months = (completed_date.year() - due_date.year()) as i64 * 12
                        + (completed_date.month() as i64 - due_date.month() as i64);
                    (diff_months / val).max(1)
                }
                "years" => {
                    let step_months = val.checked_mul(12)?;
                    let diff_months = (completed_date.year() - due_date.year()) as i64 * 12
                        + (completed_date.month() as i64 - due_date.month() as i64);
                    (diff_months / step_months).max(1)
                }
                _ => return None,
            }
        };

        let mut k = initial_k;
        let mut candidate = add_interval(due_date, val.checked_mul(k)?, unit)?;
        while candidate <= completed_date {
            k = k.checked_add(1)?;
            candidate = add_interval(due_date, val.checked_mul(k)?, unit)?;
        }
        candidate
    } else {
        add_interval(completed_date, val, unit)?
    };

    Some(next.format("%Y-%m-%d").to_string())
}

fn escape_ics_text(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
        .replace('\r', "\\n")
}

pub fn build_ics_calendar(tasks: &[MaintenanceTaskDto], dtstamp_utc: &str) -> String {
    let mut lines: Vec<String> = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//Home Ops//Maintenance Schedule//EN".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        "X-WR-CALNAME:Home Ops Maintenance".to_string(),
    ];

    for task in tasks {
        if task.status != "active" {
            continue;
        }
        let Some(ref due_str) = task.next_due_date else {
            continue;
        };
        let Ok(due) = NaiveDate::parse_from_str(due_str.trim(), "%Y-%m-%d") else {
            continue;
        };
        let Some(end_date) = due.checked_add_days(Days::new(1)) else {
            continue;
        };

        let mut desc_parts: Vec<String> = Vec::new();
        if !task.description.trim().is_empty() {
            desc_parts.push(task.description.trim().to_string());
        }
        if !task.consumables_notes.trim().is_empty() {
            desc_parts.push(format!("Supplies: {}", task.consumables_notes.trim()));
        }
        if let Some(ref room) = task.room_name {
            desc_parts.push(format!("Room: {room}"));
        }
        if let Some(ref panel) = task.panel_name {
            desc_parts.push(format!("Panel: {panel}"));
        }

        let safe_id: String = task.id.chars().filter(|c| !c.is_control()).collect();
        let uid = format!("{}@home-ops", escape_ics_text(&safe_id));
        lines.push("BEGIN:VEVENT".to_string());
        lines.push(format!("UID:{uid}"));
        lines.push(format!("DTSTAMP:{dtstamp_utc}"));
        lines.push(format!("DTSTART;VALUE=DATE:{}", due.format("%Y%m%d")));
        lines.push(format!("DTEND;VALUE=DATE:{}", end_date.format("%Y%m%d")));
        lines.push(format!("SUMMARY:{}", escape_ics_text(&task.title)));
        if !desc_parts.is_empty() {
            lines.push(format!(
                "DESCRIPTION:{}",
                escape_ics_text(&desc_parts.join("\n"))
            ));
        }
        lines.push(format!("CATEGORIES:{}", escape_ics_text(&task.category)));
        lines.push("END:VEVENT".to_string());
    }

    lines.push("END:VCALENDAR".to_string());
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}
