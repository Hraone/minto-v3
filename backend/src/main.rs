pub mod auth;
mod config;
mod database;
pub mod money;
pub mod source_accounts;
pub mod trip_accounting;
pub mod user_transaction;

use std::time::Duration;

use auth::{AuthenticatedUser, Authenticator, authentication_response, require_authenticated};
use axum::{
    Extension, Json, Router,
    body::Body,
    extract::State,
    http::{HeaderValue, Request, StatusCode, header::HeaderName},
    middleware,
    response::Response,
    routing::get,
};
use serde::Serialize;
use sqlx::PgPool;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    database: Option<PgPool>,
    readiness_timeout: Duration,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

#[derive(Serialize)]
struct ReadinessResponse {
    status: &'static str,
    service: &'static str,
    database: &'static str,
}

async fn trace_request(request: Request<Body>, next: middleware::Next) -> Response {
    let request_id = Uuid::new_v4();
    let method = request.method().clone();
    let started = std::time::Instant::now();
    let mut response = next.run(request).await;
    let status = response.status();
    if let Ok(value) = HeaderValue::from_str(&request_id.to_string()) {
        response
            .headers_mut()
            .insert(HeaderName::from_static("x-request-id"), value);
    }
    tracing::info!(
        request_id = %request_id,
        method = %method,
        status = status.as_u16(),
        elapsed_ms = started.elapsed().as_millis(),
        "http request completed"
    );
    response
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "minto-api",
    })
}

async fn readiness(State(state): State<AppState>) -> (StatusCode, Json<ReadinessResponse>) {
    let configured = state.database.is_some();
    let ready = database::is_ready(state.database.as_ref(), state.readiness_timeout).await;

    let (status, database_status, http_status) = if ready {
        ("ready", "ready", StatusCode::OK)
    } else if configured {
        ("not_ready", "unavailable", StatusCode::SERVICE_UNAVAILABLE)
    } else {
        (
            "not_ready",
            "not_configured",
            StatusCode::SERVICE_UNAVAILABLE,
        )
    };

    (
        http_status,
        Json(ReadinessResponse {
            status,
            service: "minto-api",
            database: database_status,
        }),
    )
}

async fn current_user(Extension(user): Extension<AuthenticatedUser>) -> Json<serde_json::Value> {
    Json(authentication_response(&user))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let config = config::AppConfig::from_env()?;
    let host = config.host;
    let port = config.port;
    let authenticator = config
        .auth
        .map(|auth| Authenticator::new(auth.issuer, auth.jwks_url, auth.legacy_hs256_secret));
    let (database, readiness_timeout) = match config.database {
        Some(database_config) => {
            let timeout = database_config.acquire_timeout;
            (Some(database::create_pool(database_config)), timeout)
        }
        None => (None, Duration::from_secs(3)),
    };

    let authenticated_routes = Router::new()
        .route("/api/v1/me", get(current_user))
        .route_layer(middleware::from_fn_with_state(
            authenticator.clone(),
            require_authenticated,
        ));

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/health", get(health))
        .route("/ready", get(readiness))
        .route("/api/v1/ready", get(readiness))
        .merge(authenticated_routes)
        .with_state(AppState {
            database,
            readiness_timeout,
        })
        .layer(middleware::from_fn(trace_request));

    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    let address = listener.local_addr()?;
    tracing::info!(%address, "Minto API listening");

    axum::serve(listener, app).await?;
    Ok(())
}
