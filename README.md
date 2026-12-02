# Minto 3.0

A performance-focused rewrite of Minto with a Rust backend, while keeping the existing Minto application operational during migration.

## Architecture

- Backend: Rust, Axum, Tokio, SQLx (PostgreSQL)
- Database and identity: existing Supabase PostgreSQL and Supabase Auth
- API contract: JSON REST API with OpenAPI documentation planned
- Deployment: Docker-compatible; deployment target to be validated
- Structure: modular monolith; split services only if measured needs justify it

## Repository layout

    backend/       Rust API service
    docs/          architecture and migration documentation
    database/      reviewed, versioned database changes

## Safety rules

1. The existing Minto repository and production service remain untouched.
2. V2 and V3 may coexist against the same Supabase project, with V2 primary until controlled rollout.
3. No destructive schema changes or production DDL during the initial foundation.
4. Preserve Supabase Auth claims, PostgreSQL RLS, and existing authorization rules.
5. Never commit credentials, service-role keys, or production secrets.
6. Financial calculations must use exact decimal or integer arithmetic, never binary floating point.
7. V3 does not run database migrations automatically at startup.

## Getting started

See [docs/RUST_ARCHITECTURE.md](docs/RUST_ARCHITECTURE.md), [docs/MIGRATION_PLAN.md](docs/MIGRATION_PLAN.md), and [docs/SHARED_DATABASE.md](docs/SHARED_DATABASE.md).

The backend exposes /health for liveness and /ready for database readiness. DATABASE_URL is optional for liveness; readiness stays HTTP 503 until a TLS-protected PostgreSQL connection answers SELECT 1. The environment example contains placeholders only and is not loaded automatically.

The current scaffold has no feature routes or user-data queries. Add them only after the corresponding V2 behavior, schema, RLS rules, and compatibility tests have been reviewed.
