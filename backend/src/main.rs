use axum::{routing::get, Json, Router};
use serde::Serialize;
use std::env;
use tracing_subscriber::EnvFilter;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "minto-api",
    })
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_owned());
    let port = env::var("PORT")
        .unwrap_or_else(|_| "3000".to_owned())
        .parse::<u16>()
        .expect("PORT must be a valid TCP port");

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/health", get(health));

    let listener = tokio::net::TcpListener::bind((host.as_str(), port))
        .await
        .expect("failed to bind HTTP listener");

    let addr = listener.local_addr().expect("listener address unavailable");
    tracing::info!(%addr, "Minto API listening");
    axum::serve(listener, app)
        .await
        .expect("HTTP server failed");
}
