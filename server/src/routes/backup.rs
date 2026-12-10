use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};

use axum::body::Body;
use axum::extract::{Multipart, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::auth::AuthSession;
use crate::domain::slot_validation::{
    validate_breaker_placement, validate_panel_config, BreakerPlacementInput,
    PanelValidationConfig, SlotClaim,
};
use crate::domain::upload_safety::{detect_image_magic, sanitize_filename, MAX_UPLOAD_BYTES};
use crate::error::AppError;
use crate::routes::extract_multipart_file;
use crate::AppState;

pub const BACKUP_SCHEMA_VERSION: u32 = 1;
const MAX_BACKUP_JSON_BYTES: usize = 10 * 1024 * 1024;
const MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES: usize = 100 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    pub format: Option<String>,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupPanel {
    pub id: String,
    pub name: String,
    pub location: String,
    pub status: String,
    pub panel_role: String,
    pub bus_type: String,
    pub breaker_style: String,
    pub column_layout: String,
    pub phase_layout: String,
    pub plug_on_neutral: i64,
    pub total_slots: i64,
    pub split_upper_slots: Option<i64>,
    pub main_amperage: Option<i64>,
    pub voltage: String,
    pub manufacturer: String,
    pub model_number: String,
    pub photo_path: Option<String>,
    pub notes: String,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupBreaker {
    pub id: String,
    pub panel_id: String,
    pub bus_section: String,
    pub handle_tie_group: Option<String>,
    pub poles: i64,
    pub amperage: Option<i64>,
    pub circuit_voltage: Option<String>,
    pub wire_gauge: Option<String>,
    pub conductor_material: String,
    pub is_grounded: String,
    pub is_generator_backed: i64,
    pub protection_type: String,
    pub device_role: String,
    pub target_panel_id: Option<String>,
    pub label: String,
    pub category: String,
    pub color: String,
    pub is_on: i64,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupBreakerSlot {
    pub breaker_id: String,
    pub panel_id: String,
    pub slot_number: i64,
    pub half_slot: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupAccessory {
    pub id: String,
    pub panel_id: String,
    pub breaker_id: Option<String>,
    pub source_accessory_id: Option<String>,
    pub accessory_type: String,
    pub name: String,
    pub manufacturer: String,
    pub model_number: String,
    pub install_date: Option<String>,
    pub health_status: String,
    pub last_inspected_date: Option<String>,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupFloor {
    pub id: String,
    pub name: String,
    pub level_order: i64,
    pub canvas_width: i64,
    pub canvas_height: i64,
    pub background_image: Option<String>,
    pub background_opacity: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupRoom {
    pub id: String,
    pub floor_id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub points_json: Option<String>,
    pub color: String,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupFixture {
    pub id: String,
    pub floor_id: String,
    pub room_id: Option<String>,
    pub breaker_id: Option<String>,
    pub protected_by_fixture_id: Option<String>,
    pub linked_panel_id: Option<String>,
    pub name: String,
    pub fixture_type: String,
    pub x: f64,
    pub y: f64,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupPanelUpgrade {
    pub id: String,
    pub name: String,
    pub source_panel_id: String,
    pub target_panel_id: String,
    pub status: String,
    pub target_date: Option<String>,
    pub electrician_notes: String,
    pub checklist_json: String,
    pub pre_cutover_snapshot_json: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupUpgradeMapping {
    pub id: String,
    pub upgrade_id: String,
    pub source_breaker_id: String,
    pub target_breaker_id: Option<String>,
    pub action: String,
    pub cutover_notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct BackupUpgradeFixtureOverride {
    pub upgrade_id: String,
    pub fixture_id: String,
    pub target_breaker_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupDocument {
    pub schema_version: u32,
    pub exported_at: String,
    pub panels: Vec<BackupPanel>,
    pub breakers: Vec<BackupBreaker>,
    pub breaker_slots: Vec<BackupBreakerSlot>,
    pub panel_accessories: Vec<BackupAccessory>,
    pub floors: Vec<BackupFloor>,
    pub rooms: Vec<BackupRoom>,
    pub fixtures: Vec<BackupFixture>,
    #[serde(default)]
    pub panel_upgrades: Vec<BackupPanelUpgrade>,
    #[serde(default)]
    pub upgrade_circuit_mappings: Vec<BackupUpgradeMapping>,
    #[serde(default)]
    pub upgrade_fixture_overrides: Vec<BackupUpgradeFixtureOverride>,
}

#[derive(Debug, Serialize)]
pub struct BackupCounts {
    pub panels: usize,
    pub breakers: usize,
    pub accessories: usize,
    pub floors: usize,
    pub rooms: usize,
    pub fixtures: usize,
    pub upgrades: usize,
    pub uploads_restored: usize,
}

#[derive(Debug, Serialize)]
pub struct BackupImportResponse {
    pub ok: bool,
    pub counts: BackupCounts,
}

pub async fn export(
    State(state): State<AppState>,
    _session: AuthSession,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let format = query.format.as_deref().unwrap_or("zip");
    if !matches!(format, "zip" | "json") {
        return Err(AppError::BadRequest(format!(
            "Unsupported backup format '{format}': expected 'zip' or 'json'"
        )));
    }

    let mut conn = state.pool.acquire().await?;
    sqlx::query("BEGIN DEFERRED").execute(&mut *conn).await?;

    let doc_res: Result<BackupDocument, sqlx::Error> = async {
        Ok(BackupDocument {
            schema_version: BACKUP_SCHEMA_VERSION,
            exported_at: Utc::now().to_rfc3339(),
            panels: sqlx::query_as::<_, BackupPanel>(
                "SELECT * FROM panels ORDER BY sort_order ASC, created_at ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            breakers: sqlx::query_as::<_, BackupBreaker>(
                "SELECT * FROM breakers ORDER BY created_at ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            breaker_slots: sqlx::query_as::<_, BackupBreakerSlot>(
                "SELECT * FROM breaker_slots ORDER BY panel_id ASC, slot_number ASC, half_slot ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            panel_accessories: sqlx::query_as::<_, BackupAccessory>(
                "SELECT * FROM panel_accessories ORDER BY created_at ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            floors: sqlx::query_as::<_, BackupFloor>(
                "SELECT * FROM floors ORDER BY level_order ASC, created_at ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            rooms: sqlx::query_as::<_, BackupRoom>("SELECT * FROM rooms ORDER BY created_at ASC")
                .fetch_all(&mut *conn)
                .await?,
            fixtures: sqlx::query_as::<_, BackupFixture>(
                "SELECT * FROM fixtures ORDER BY created_at ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            panel_upgrades: sqlx::query_as::<_, BackupPanelUpgrade>(
                "SELECT * FROM panel_upgrades ORDER BY created_at ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            upgrade_circuit_mappings: sqlx::query_as::<_, BackupUpgradeMapping>(
                "SELECT * FROM upgrade_circuit_mappings ORDER BY created_at ASC",
            )
            .fetch_all(&mut *conn)
            .await?,
            upgrade_fixture_overrides: sqlx::query_as::<_, BackupUpgradeFixtureOverride>(
                "SELECT * FROM upgrade_fixture_overrides",
            )
            .fetch_all(&mut *conn)
            .await?,
        })
    }
    .await;

    let _ = sqlx::query("COMMIT").execute(&mut *conn).await;
    drop(conn);
    let doc = doc_res?;

    let json_bytes = serde_json::to_vec_pretty(&doc).map_err(AppError::internal)?;

    if format == "json" {
        let mut resp = Response::builder()
            .status(StatusCode::OK)
            .body(Body::from(json_bytes))
            .map_err(AppError::internal)?;
        resp.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/json; charset=utf-8"),
        );
        resp.headers_mut().insert(
            CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment; filename=\"home-breaker-panel-backup.json\""),
        );
        return Ok(resp);
    }

    // Collect unique referenced upload filenames
    let mut filenames: HashSet<String> = HashSet::new();
    for p in &doc.panels {
        if let Some(ref f) = p.photo_path {
            filenames.insert(f.clone());
        }
    }
    for f in &doc.floors {
        if let Some(ref bg) = f.background_image {
            filenames.insert(bg.clone());
        }
    }

    let mut upload_blobs: Vec<(String, Vec<u8>)> = Vec::new();
    for fname in filenames {
        if let Ok(safe) = sanitize_filename(&fname) {
            let path = state.config.uploads_dir().join(safe);
            if let Ok(bytes) = tokio::fs::read(&path).await {
                upload_blobs.push((safe.to_string(), bytes));
            }
        }
    }

    let cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("backup.json", opts)
        .map_err(AppError::internal)?;
    zip.write_all(&json_bytes).map_err(AppError::internal)?;

    for (name, bytes) in upload_blobs {
        zip.start_file(format!("uploads/{name}"), opts)
            .map_err(AppError::internal)?;
        zip.write_all(&bytes).map_err(AppError::internal)?;
    }

    let archive_bytes = zip.finish().map_err(AppError::internal)?.into_inner();

    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .body(Body::from(archive_bytes))
        .map_err(AppError::internal)?;
    resp.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    resp.headers_mut().insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"home-breaker-panel-backup.zip\""),
    );
    Ok(resp)
}

pub async fn import(
    State(state): State<AppState>,
    _session: AuthSession,
    headers: HeaderMap,
    multipart: Multipart,
) -> Result<Json<BackupImportResponse>, AppError> {
    let ct = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let raw_bytes: Vec<u8> = if ct.starts_with("multipart/form-data") {
        extract_multipart_file(multipart, "file").await?
    } else {
        return Err(AppError::BadRequest(
            "Upload backup as multipart/form-data with field 'file'".to_string(),
        ));
    };

    let (doc, upload_files) = parse_and_validate_backup_bytes(&raw_bytes)?;
    validate_backup_domain(&doc)?;

    let mut conn = state.pool.acquire().await?;
    sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await?;

    if let Err(err) = apply_backup_inside_tx(&mut conn, &doc).await {
        let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
        return Err(err);
    }

    sqlx::query("COMMIT").execute(&mut *conn).await?;
    drop(conn);

    // Sync uploads directory on disk
    let uploads_dir = state.config.uploads_dir();
    tokio::fs::create_dir_all(&uploads_dir)
        .await
        .map_err(AppError::internal)?;

    let mut restored_names: HashSet<String> = HashSet::new();
    for (fname, bytes) in &upload_files {
        let dest = uploads_dir.join(fname);
        tokio::fs::write(&dest, bytes)
            .await
            .map_err(AppError::internal)?;
        restored_names.insert(fname.clone());
    }

    // Also keep any existing referenced files if JSON-only import was used
    for p in &doc.panels {
        if let Some(ref f) = p.photo_path {
            restored_names.insert(f.clone());
        }
    }
    for f in &doc.floors {
        if let Some(ref bg) = f.background_image {
            restored_names.insert(bg.clone());
        }
    }

    if let Ok(mut rd) = tokio::fs::read_dir(&uploads_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            if let Some(name) = entry.file_name().to_str()
                && !restored_names.contains(name)
            {
                let _ = tokio::fs::remove_file(entry.path()).await;
            }
        }
    }

    Ok(Json(BackupImportResponse {
        ok: true,
        counts: BackupCounts {
            panels: doc.panels.len(),
            breakers: doc.breakers.len(),
            accessories: doc.panel_accessories.len(),
            floors: doc.floors.len(),
            rooms: doc.rooms.len(),
            fixtures: doc.fixtures.len(),
            upgrades: doc.panel_upgrades.len(),
            uploads_restored: upload_files.len(),
        },
    }))
}

type BackupArchiveData = (BackupDocument, Vec<(String, Vec<u8>)>);

fn parse_and_validate_backup_bytes(bytes: &[u8]) -> Result<BackupArchiveData, AppError> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Backup file is empty".to_string()));
    }

    // Detect ZIP archive via PK\x03\x04 magic header
    if bytes.len() >= 4 && bytes[..4] == [0x50, 0x4B, 0x03, 0x04] {
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| AppError::BadRequest(format!("Invalid ZIP archive: {e}")))?;

        let mut backup_json: Option<Vec<u8>> = None;
        let mut uploads: Vec<(String, Vec<u8>)> = Vec::new();
        let mut total_uncompressed: usize = 0;

        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| AppError::BadRequest(format!("Corrupt ZIP entry: {e}")))?;
            if entry.is_dir() {
                continue;
            }
            let entry_name = entry
                .name()
                .map_err(|e| AppError::BadRequest(format!("Invalid ZIP entry name: {e}")))?
                .into_owned();

            let (is_json, upload_safe_name, max_entry_bytes) = if entry_name == "backup.json" {
                (true, None, MAX_BACKUP_JSON_BYTES)
            } else if let Some(raw_fname) = entry_name.strip_prefix("uploads/") {
                let safe = sanitize_filename(raw_fname)?.to_string();
                (false, Some(safe), MAX_UPLOAD_BYTES)
            } else {
                continue;
            };

            let mut buf = Vec::new();
            entry
                .take((max_entry_bytes + 1) as u64)
                .read_to_end(&mut buf)
                .map_err(|e| AppError::BadRequest(format!("Failed reading ZIP entry: {e}")))?;
            if buf.len() > max_entry_bytes {
                return Err(AppError::BadRequest(format!(
                    "ZIP entry '{entry_name}' exceeds maximum uncompressed size"
                )));
            }

            total_uncompressed = total_uncompressed.saturating_add(buf.len());
            if total_uncompressed > MAX_BACKUP_TOTAL_UNCOMPRESSED_BYTES {
                return Err(AppError::BadRequest(
                    "ZIP backup exceeds maximum total uncompressed size".to_string(),
                ));
            }

            if is_json {
                backup_json = Some(buf);
            } else if let Some(safe) = upload_safe_name {
                detect_image_magic(&buf)?;
                uploads.push((safe, buf));
            }
        }

        let json_bytes = backup_json.ok_or_else(|| {
            AppError::BadRequest("ZIP backup is missing 'backup.json'".to_string())
        })?;
        let doc: BackupDocument = serde_json::from_slice(&json_bytes)
            .map_err(|e| AppError::BadRequest(format!("Invalid backup.json: {e}")))?;
        Ok((doc, uploads))
    } else {
        let doc: BackupDocument = serde_json::from_slice(bytes)
            .map_err(|e| AppError::BadRequest(format!("Invalid JSON backup: {e}")))?;
        Ok((doc, Vec::new()))
    }
}

fn validate_backup_domain(doc: &BackupDocument) -> Result<(), AppError> {
    if doc.schema_version != BACKUP_SCHEMA_VERSION {
        return Err(AppError::BadRequest(format!(
            "Unsupported backup schema_version {} (expected {})",
            doc.schema_version, BACKUP_SCHEMA_VERSION
        )));
    }

    let mut panel_cfgs: HashMap<&str, PanelValidationConfig> = HashMap::new();
    for p in &doc.panels {
        let cfg = PanelValidationConfig {
            status: p.status.clone(),
            panel_role: p.panel_role.clone(),
            bus_type: p.bus_type.clone(),
            breaker_style: p.breaker_style.clone(),
            column_layout: p.column_layout.clone(),
            phase_layout: p.phase_layout.clone(),
            total_slots: p.total_slots,
            split_upper_slots: p.split_upper_slots,
        };
        validate_panel_config(&cfg)?;
        panel_cfgs.insert(p.id.as_str(), cfg);
    }

    let breaker_panel_ids: HashMap<&str, &str> = doc
        .breakers
        .iter()
        .map(|b| (b.id.as_str(), b.panel_id.as_str()))
        .collect();

    let mut slots_by_breaker: HashMap<&str, Vec<SlotClaim>> = HashMap::new();
    for s in &doc.breaker_slots {
        let Some(&owner_panel_id) = breaker_panel_ids.get(s.breaker_id.as_str()) else {
            return Err(AppError::BadRequest(format!(
                "Breaker slot references missing breaker '{}'",
                s.breaker_id
            )));
        };
        if s.panel_id != owner_panel_id {
            return Err(AppError::BadRequest(format!(
                "Breaker slot for '{}' has panel_id '{}' but breaker belongs to panel '{}'",
                s.breaker_id, s.panel_id, owner_panel_id
            )));
        }
        slots_by_breaker
            .entry(s.breaker_id.as_str())
            .or_default()
            .push(SlotClaim {
                slot_number: s.slot_number,
                half_slot: s.half_slot.clone(),
            });
    }

    let mut breakers_by_panel: HashMap<&str, Vec<BreakerPlacementInput>> = HashMap::new();
    let mut subpanel_edges: HashMap<&str, Vec<&str>> = HashMap::new();
    for b in &doc.breakers {
        let Some(cfg) = panel_cfgs.get(b.panel_id.as_str()) else {
            return Err(AppError::BadRequest(format!(
                "Breaker '{}' references missing panel '{}'",
                b.id, b.panel_id
            )));
        };
        if let Some(ref tid) = b.target_panel_id {
            if !panel_cfgs.contains_key(tid.as_str()) {
                return Err(AppError::BadRequest(format!(
                    "Breaker '{}' references missing target panel '{}'",
                    b.id, tid
                )));
            }
            subpanel_edges
                .entry(b.panel_id.as_str())
                .or_default()
                .push(tid.as_str());
        }
        let input = BreakerPlacementInput {
            id: Some(b.id.clone()),
            bus_section: b.bus_section.clone(),
            handle_tie_group: b.handle_tie_group.clone(),
            poles: b.poles,
            amperage: b.amperage,
            circuit_voltage: b.circuit_voltage.clone(),
            wire_gauge: b.wire_gauge.clone(),
            conductor_material: b.conductor_material.clone(),
            is_grounded: b.is_grounded.clone(),
            protection_type: b.protection_type.clone(),
            device_role: b.device_role.clone(),
            label: b.label.clone(),
            slots: slots_by_breaker
                .get(b.id.as_str())
                .cloned()
                .unwrap_or_default(),
        };

        let existing = breakers_by_panel.entry(b.panel_id.as_str()).or_default();
        validate_breaker_placement(cfg, &input, existing, None)?;
        existing.push(input);
    }

    // Check subpanel feeder cycles
    for &start in subpanel_edges.keys() {
        let mut visited: HashSet<&str> = HashSet::new();
        let mut stack: Vec<&str> = subpanel_edges.get(start).cloned().unwrap_or_default();
        while let Some(curr) = stack.pop() {
            if curr == start {
                return Err(AppError::BadRequest(
                    "Backup contains a subpanel feeder cycle".to_string(),
                ));
            }
            if visited.insert(curr)
                && let Some(nexts) = subpanel_edges.get(curr)
            {
                stack.extend(nexts.iter().copied());
            }
        }
    }

    // Validate fixtures: active panel links and acyclic GFCI chains
    let gfci_parent: HashMap<&str, Option<&str>> = doc
        .fixtures
        .iter()
        .map(|fx| (fx.id.as_str(), fx.protected_by_fixture_id.as_deref()))
        .collect();

    for fx in &doc.fixtures {
        if let Some(ref bid) = fx.breaker_id {
            let Some(&pid) = breaker_panel_ids.get(bid.as_str()) else {
                return Err(AppError::BadRequest(format!(
                    "Fixture '{}' references missing breaker '{}'",
                    fx.id, bid
                )));
            };
            if panel_cfgs.get(pid).is_some_and(|cfg| cfg.status != "active") {
                return Err(AppError::BadRequest(format!(
                    "Fixture '{}' links to breaker '{}' on non-active panel '{}'",
                    fx.id, bid, pid
                )));
            }
        }
        if let Some(ref pid) = fx.linked_panel_id {
            let Some(cfg) = panel_cfgs.get(pid.as_str()) else {
                return Err(AppError::BadRequest(format!(
                    "Fixture '{}' references missing linked panel '{}'",
                    fx.id, pid
                )));
            };
            if cfg.status != "active" {
                return Err(AppError::BadRequest(format!(
                    "Fixture '{}' links to non-active panel '{}'",
                    fx.id, pid
                )));
            }
        }
        let mut seen: HashSet<&str> = HashSet::from([fx.id.as_str()]);
        let mut curr = fx.protected_by_fixture_id.as_deref();
        while let Some(next_id) = curr {
            if !seen.insert(next_id) {
                return Err(AppError::BadRequest(format!(
                    "Backup contains a GFCI protection chain cycle involving fixture '{}'",
                    fx.id
                )));
            }
            curr = gfci_parent.get(next_id).copied().flatten();
        }
    }

    Ok(())
}

async fn apply_backup_inside_tx(
    conn: &mut SqliteConnection,
    doc: &BackupDocument,
) -> Result<(), AppError> {
    // Delete domain tables in reverse dependency order (keep auth_user and auth_sessions)
    for stmt in [
        "DELETE FROM upgrade_fixture_overrides",
        "DELETE FROM upgrade_circuit_mappings",
        "DELETE FROM panel_upgrades",
        "DELETE FROM fixtures",
        "DELETE FROM rooms",
        "DELETE FROM floors",
        "DELETE FROM panel_accessories",
        "DELETE FROM breaker_slots",
        "DELETE FROM breakers",
        "DELETE FROM panels",
    ] {
        sqlx::query(stmt).execute(&mut *conn).await?;
    }

    // 1. Panels
    for p in &doc.panels {
        sqlx::query(
            r#"
            INSERT INTO panels (
                id, name, location, status, panel_role, bus_type, breaker_style,
                column_layout, phase_layout, plug_on_neutral, total_slots, split_upper_slots,
                main_amperage, voltage, manufacturer, model_number, photo_path, notes,
                sort_order, created_at, updated_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&p.id)
        .bind(&p.name)
        .bind(&p.location)
        .bind(&p.status)
        .bind(&p.panel_role)
        .bind(&p.bus_type)
        .bind(&p.breaker_style)
        .bind(&p.column_layout)
        .bind(&p.phase_layout)
        .bind(p.plug_on_neutral)
        .bind(p.total_slots)
        .bind(p.split_upper_slots)
        .bind(p.main_amperage)
        .bind(&p.voltage)
        .bind(&p.manufacturer)
        .bind(&p.model_number)
        .bind(&p.photo_path)
        .bind(&p.notes)
        .bind(p.sort_order)
        .bind(&p.created_at)
        .bind(&p.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid panel row '{}': {e}", p.id)))?;
    }

    // 2. Breakers & breaker_slots
    for b in &doc.breakers {
        sqlx::query(
            r#"
            INSERT INTO breakers (
                id, panel_id, bus_section, handle_tie_group, poles, amperage,
                circuit_voltage, wire_gauge, conductor_material, is_grounded,
                is_generator_backed, protection_type, device_role, target_panel_id,
                label, category, color, is_on, notes, created_at, updated_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&b.id)
        .bind(&b.panel_id)
        .bind(&b.bus_section)
        .bind(&b.handle_tie_group)
        .bind(b.poles)
        .bind(b.amperage)
        .bind(&b.circuit_voltage)
        .bind(&b.wire_gauge)
        .bind(&b.conductor_material)
        .bind(&b.is_grounded)
        .bind(b.is_generator_backed)
        .bind(&b.protection_type)
        .bind(&b.device_role)
        .bind(&b.target_panel_id)
        .bind(&b.label)
        .bind(&b.category)
        .bind(&b.color)
        .bind(b.is_on)
        .bind(&b.notes)
        .bind(&b.created_at)
        .bind(&b.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid breaker row '{}': {e}", b.id)))?;
    }

    for s in &doc.breaker_slots {
        sqlx::query(
            "INSERT INTO breaker_slots (breaker_id, panel_id, slot_number, half_slot) VALUES (?, ?, ?, ?)",
        )
        .bind(&s.breaker_id)
        .bind(&s.panel_id)
        .bind(s.slot_number)
        .bind(&s.half_slot)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid breaker_slot row: {e}")))?;
    }

    // 3. Accessories (two-pass for self-referential source_accessory_id)
    for a in &doc.panel_accessories {
        sqlx::query(
            r#"
            INSERT INTO panel_accessories (
                id, panel_id, breaker_id, source_accessory_id, accessory_type, name,
                manufacturer, model_number, install_date, health_status,
                last_inspected_date, notes, created_at, updated_at
            )
            VALUES (?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&a.id)
        .bind(&a.panel_id)
        .bind(&a.breaker_id)
        .bind(&a.accessory_type)
        .bind(&a.name)
        .bind(&a.manufacturer)
        .bind(&a.model_number)
        .bind(&a.install_date)
        .bind(&a.health_status)
        .bind(&a.last_inspected_date)
        .bind(&a.notes)
        .bind(&a.created_at)
        .bind(&a.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid accessory row '{}': {e}", a.id)))?;
    }
    for a in &doc.panel_accessories {
        if let Some(ref src) = a.source_accessory_id {
            sqlx::query("UPDATE panel_accessories SET source_accessory_id = ? WHERE id = ?")
                .bind(src)
                .bind(&a.id)
                .execute(&mut *conn)
                .await
                .map_err(|e| AppError::BadRequest(format!("Invalid source_accessory_id: {e}")))?;
        }
    }

    // 4. Floors, Rooms, Fixtures (two-pass for self-referential protected_by_fixture_id)
    for f in &doc.floors {
        sqlx::query(
            r#"
            INSERT INTO floors (
                id, name, level_order, canvas_width, canvas_height,
                background_image, background_opacity, created_at, updated_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&f.id)
        .bind(&f.name)
        .bind(f.level_order)
        .bind(f.canvas_width)
        .bind(f.canvas_height)
        .bind(&f.background_image)
        .bind(f.background_opacity)
        .bind(&f.created_at)
        .bind(&f.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid floor row '{}': {e}", f.id)))?;
    }

    for r in &doc.rooms {
        sqlx::query(
            r#"
            INSERT INTO rooms (
                id, floor_id, name, x, y, width, height, points_json,
                color, notes, created_at, updated_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&r.id)
        .bind(&r.floor_id)
        .bind(&r.name)
        .bind(r.x)
        .bind(r.y)
        .bind(r.width)
        .bind(r.height)
        .bind(&r.points_json)
        .bind(&r.color)
        .bind(&r.notes)
        .bind(&r.created_at)
        .bind(&r.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid room row '{}': {e}", r.id)))?;
    }

    for fx in &doc.fixtures {
        sqlx::query(
            r#"
            INSERT INTO fixtures (
                id, floor_id, room_id, breaker_id, protected_by_fixture_id, linked_panel_id,
                name, fixture_type, x, y, notes, created_at, updated_at
            )
            VALUES (?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&fx.id)
        .bind(&fx.floor_id)
        .bind(&fx.room_id)
        .bind(&fx.breaker_id)
        .bind(&fx.linked_panel_id)
        .bind(&fx.name)
        .bind(&fx.fixture_type)
        .bind(fx.x)
        .bind(fx.y)
        .bind(&fx.notes)
        .bind(&fx.created_at)
        .bind(&fx.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid fixture row '{}': {e}", fx.id)))?;
    }
    for fx in &doc.fixtures {
        if let Some(ref prot) = fx.protected_by_fixture_id {
            sqlx::query("UPDATE fixtures SET protected_by_fixture_id = ? WHERE id = ?")
                .bind(prot)
                .bind(&fx.id)
                .execute(&mut *conn)
                .await
                .map_err(|e| {
                    AppError::BadRequest(format!("Invalid protected_by_fixture_id: {e}"))
                })?;
        }
    }

    // 5. Panel Upgrades, Mappings, Fixture Overrides
    for u in &doc.panel_upgrades {
        sqlx::query(
            r#"
            INSERT INTO panel_upgrades (
                id, name, source_panel_id, target_panel_id, status, target_date,
                electrician_notes, checklist_json, pre_cutover_snapshot_json,
                completed_at, created_at, updated_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&u.id)
        .bind(&u.name)
        .bind(&u.source_panel_id)
        .bind(&u.target_panel_id)
        .bind(&u.status)
        .bind(&u.target_date)
        .bind(&u.electrician_notes)
        .bind(&u.checklist_json)
        .bind(&u.pre_cutover_snapshot_json)
        .bind(&u.completed_at)
        .bind(&u.created_at)
        .bind(&u.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid upgrade row '{}': {e}", u.id)))?;
    }

    for m in &doc.upgrade_circuit_mappings {
        sqlx::query(
            r#"
            INSERT INTO upgrade_circuit_mappings (
                id, upgrade_id, source_breaker_id, target_breaker_id,
                action, cutover_notes, created_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&m.id)
        .bind(&m.upgrade_id)
        .bind(&m.source_breaker_id)
        .bind(&m.target_breaker_id)
        .bind(&m.action)
        .bind(&m.cutover_notes)
        .bind(&m.created_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid mapping row '{}': {e}", m.id)))?;
    }

    for o in &doc.upgrade_fixture_overrides {
        sqlx::query(
            "INSERT INTO upgrade_fixture_overrides (upgrade_id, fixture_id, target_breaker_id) VALUES (?, ?, ?)",
        )
        .bind(&o.upgrade_id)
        .bind(&o.fixture_id)
        .bind(&o.target_breaker_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid fixture override row: {e}")))?;
    }

    Ok(())
}
