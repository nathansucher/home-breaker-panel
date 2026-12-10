pub mod auth;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod models;
pub mod routes;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post, put};
use axum::Router;
use sqlx::SqlitePool;
use tokio::sync::Semaphore;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::auth::csrf::csrf_middleware;
use crate::auth::rate_limit::RateLimiter;
use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Config,
    pub rate_limiter: Arc<RateLimiter>,
    pub hash_semaphore: Arc<Semaphore>,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: Config) -> Self {
        Self::with_rate_limit(pool, config, 5, Duration::from_secs(60))
    }

    pub fn with_rate_limit(
        pool: SqlitePool,
        config: Config,
        max_attempts: usize,
        window: Duration,
    ) -> Self {
        Self {
            pool,
            config,
            rate_limiter: Arc::new(RateLimiter::new(max_attempts, window)),
            hash_semaphore: Arc::new(Semaphore::new(4)),
        }
    }
}

pub fn build_router(state: AppState) -> Router {
    let api_router = Router::new()
        .route("/health", get(routes::health::health))
        .route("/auth/status", get(routes::auth::status))
        .route("/auth/setup", post(routes::auth::setup))
        .route("/auth/login", post(routes::auth::login))
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/password", post(routes::auth::change_password))
        .route(
            "/panels",
            get(routes::panels::list).post(routes::panels::create),
        )
        .route(
            "/panels/{id}",
            get(routes::panels::get)
                .put(routes::panels::update)
                .delete(routes::panels::delete),
        )
        .route(
            "/panels/{id}/photo",
            post(routes::panels::upload_photo).delete(routes::panels::delete_photo),
        )
        .route("/panels/{id}/breakers", post(routes::breakers::create))
        .route(
            "/breakers/{id}",
            put(routes::breakers::update).delete(routes::breakers::delete),
        )
        .route(
            "/panels/{id}/accessories",
            post(routes::accessories::create),
        )
        .route(
            "/accessories/{id}",
            put(routes::accessories::update).delete(routes::accessories::delete),
        )
        .route(
            "/floors",
            get(routes::floors::list).post(routes::floors::create),
        )
        .route(
            "/floors/{id}",
            get(routes::floors::get)
                .put(routes::floors::update)
                .delete(routes::floors::delete),
        )
        .route(
            "/floors/{id}/background",
            post(routes::floors::upload_background).delete(routes::floors::delete_background),
        )
        .route("/floors/{id}/rooms", post(routes::rooms::create))
        .route(
            "/rooms/{id}",
            put(routes::rooms::update).delete(routes::rooms::delete),
        )
        .route("/floors/{id}/fixtures", post(routes::fixtures::create))
        .route(
            "/fixtures/{id}",
            put(routes::fixtures::update).delete(routes::fixtures::delete),
        )
        .route("/search", get(routes::search::search))
        .route("/backup/export", get(routes::backup::export))
        .route("/backup/import", post(routes::backup::import))
        .route(
            "/upgrades",
            get(routes::upgrades::list).post(routes::upgrades::create),
        )
        .route(
            "/upgrades/{id}",
            get(routes::upgrades::get)
                .put(routes::upgrades::update)
                .delete(routes::upgrades::delete),
        )
        .route(
            "/upgrades/{id}/mappings",
            put(routes::upgrades::upsert_mappings),
        )
        .route(
            "/upgrades/{id}/mappings/{source_breaker_id}",
            axum::routing::delete(routes::upgrades::delete_source_mapping),
        )
        .route(
            "/upgrades/{id}/fixture-overrides",
            put(routes::upgrades::upsert_fixture_overrides),
        )
        .route(
            "/upgrades/{id}/carry-over-accessory",
            post(routes::upgrades::carry_over_accessory),
        )
        .route(
            "/upgrades/{id}/cutover-preview",
            get(routes::upgrades::cutover_preview),
        )
        .route(
            "/upgrades/{id}/cutover",
            post(routes::upgrades::execute_cutover),
        )
        .route(
            "/upgrades/{id}/revert",
            post(routes::upgrades::revert_cutover),
        )
        .route("/uploads/{filename}", get(routes::uploads::serve))
        .layer(middleware::from_fn(csrf_middleware));

    let mut router = Router::new()
        .nest("/api", api_router)
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024))
        .layer(RequestBodyLimitLayer::new(50 * 1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state.clone());

    let static_dir = &state.config.static_dir;
    if static_dir.is_dir() {
        let index_file = static_dir.join("index.html");
        let serve_dir = ServeDir::new(static_dir).fallback(ServeFile::new(index_file));
        router = router.fallback_service(serve_dir);
    }

    router
}
