use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::net::TcpListener;
use tokio::signal;
use tokio::sync::Semaphore;
use tracing_subscriber::EnvFilter;

use home_breaker_panel::auth::{
    hash_password, prune_expired_sessions, seed_initial_user_if_configured, validate_password,
    validate_username,
};
use home_breaker_panel::config::Config;
use home_breaker_panel::{build_router, db, AppState};

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();

    if args.get(1).map(String::as_str) == Some("--healthcheck") {
        let config = Config::from_env();
        return run_healthcheck(config.port);
    }

    if args.get(1).map(String::as_str) == Some("reset-password") {
        if args.len() != 4 {
            eprintln!("Usage: home-breaker-panel reset-password <username> <new_password>");
            return ExitCode::from(2);
        }
        let config = Config::from_env();
        return match run_reset_password(&config, &args[2], &args[3]).await {
            Ok(()) => {
                println!("Password updated and existing sessions cleared.");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("Failed to reset password: {err}");
                ExitCode::FAILURE
            }
        };
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("home_breaker_panel=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env();

    if let Err(err) = tokio::fs::create_dir_all(config.uploads_dir()).await {
        tracing::error!(error = %err, dir = %config.uploads_dir().display(), "Failed to create data directory");
        return ExitCode::FAILURE;
    }

    let pool = match db::init_pool(&config.db_path()).await {
        Ok(pool) => pool,
        Err(err) => {
            tracing::error!(error = %err, path = %config.db_path().display(), "Failed to initialize SQLite database");
            return ExitCode::FAILURE;
        }
    };

    let state = AppState::new(pool, config.clone());

    if let Err(err) = seed_initial_user_if_configured(
        &state.pool,
        &state.config,
        state.hash_semaphore.clone(),
    )
    .await
    {
        tracing::error!(error = %err, "Failed to seed initial user");
        return ExitCode::FAILURE;
    }

    match prune_expired_sessions(&state.pool).await {
        Ok(removed) if removed > 0 => {
            tracing::info!(removed, "Pruned expired sessions on startup");
        }
        Ok(_) => {}
        Err(err) => tracing::warn!(error = %err, "Failed to prune expired sessions on startup"),
    }

    let addr: SocketAddr = match format!("{}:{}", config.host, config.port).parse() {
        Ok(addr) => addr,
        Err(err) => {
            tracing::error!(error = %err, "Invalid bind address");
            return ExitCode::FAILURE;
        }
    };

    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(err) => {
            tracing::error!(error = %err, %addr, "Failed to bind TCP listener");
            return ExitCode::FAILURE;
        }
    };

    tracing::info!(%addr, data_dir = %config.data_dir.display(), "Home Breaker Panel server listening");

    let app = build_router(state);
    if let Err(err) = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        tracing::error!(error = %err, "Server exited with error");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn run_healthcheck(port: u16) -> ExitCode {
    let addr: SocketAddr = match format!("127.0.0.1:{port}").parse() {
        Ok(a) => a,
        Err(_) => return ExitCode::FAILURE,
    };

    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(3)) else {
        return ExitCode::FAILURE;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let req = format!(
        "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return ExitCode::FAILURE;
    }

    let mut buf = [0u8; 256];
    let Ok(n) = stream.read(&mut buf) else {
        return ExitCode::FAILURE;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    if head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200") {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

async fn run_reset_password(
    config: &Config,
    raw_username: &str,
    raw_password: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(config.uploads_dir())
        .map_err(|e| format!("create data dir: {e}"))?;

    let pool = db::init_pool(&config.db_path())
        .await
        .map_err(|e| format!("init db: {e}"))?;

    let username = validate_username(raw_username).map_err(|e| e.to_string())?;
    validate_password(raw_password).map_err(|e| e.to_string())?;

    let semaphore = Arc::new(Semaphore::new(1));
    let password_hash = hash_password(raw_password.to_string(), semaphore)
        .await
        .map_err(|e| e.to_string())?;
    let now = Utc::now().to_rfc3339();

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query(
        r#"
        INSERT INTO auth_user (id, username, password_hash, created_at, updated_at)
        VALUES (1, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
            username = excluded.username,
            password_hash = excluded.password_hash,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(&username)
    .bind(&password_hash)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;

    sqlx::query("DELETE FROM auth_sessions")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sigterm) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            sigterm.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
