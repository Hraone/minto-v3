pub mod auth;
mod budget_routes;
mod card_loan_routes;
mod card_payment_routes;
mod config;
mod dashboard_routes;
mod database;
pub mod money;
pub mod net_worth;
pub mod source_accounts;
mod source_routes;
mod source_write;
mod transaction_delete;
mod transaction_routes;
mod transaction_write;
mod transfer_routes;
pub mod user_transaction;

use std::time::Duration;

use auth::{AuthenticatedUser, Authenticator, authentication_response, require_authenticated};
use axum::routing::patch;
use axum::{Extension, Json, Router, extract::State, http::StatusCode, middleware, routing::get};
use serde::Serialize;
use sqlx::PgPool;
use tracing_subscriber::EnvFilter;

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
        .route(
            "/api/v1/sources",
            get(source_routes::source_balances).post(source_write::create_source),
        )
        .route(
            "/api/v1/sources/{source_id}/identifier",
            patch(source_write::update_source_identifier),
        )
        .route(
            "/api/v1/sources/{source_id}/card-cycle",
            patch(source_write::update_card_cycle),
        )
        .route(
            "/api/v1/sources/balances",
            get(source_routes::source_balances),
        )
        .route(
            "/api/v1/transactions",
            get(transaction_routes::list_transactions).post(transaction_write::create_transaction),
        )
        .route(
            "/api/v1/transactions/{entry_id}",
            axum::routing::delete(transaction_delete::delete_transaction),
        )
        .route(
            "/api/v1/transfers",
            axum::routing::post(transfer_routes::create_transfer),
        )
        .route(
            "/api/v1/card-payments",
            axum::routing::post(card_payment_routes::create_card_payment),
        )
        .route(
            "/api/v1/sources/{source_id}/cc-loan",
            axum::routing::put(card_loan_routes::save_card_loan)
                .delete(card_loan_routes::remove_card_loan),
        )
        .route("/api/v1/dashboard", get(dashboard_routes::get_dashboard))
        .route(
            "/api/v1/budgets",
            get(budget_routes::list_budgets).post(budget_routes::upsert_budget),
        )
        .route(
            "/api/v1/budgets/{budget_id}",
            axum::routing::delete(budget_routes::delete_budget),
        )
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
        });

    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    let address = listener.local_addr()?;
    tracing::info!(%address, "Minto API listening");

    axum::serve(listener, app).await?;
    Ok(())
}
