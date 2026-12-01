# Minto 3.0

A performance-focused rewrite of Minto with a Rust backend, while keeping the existing Minto application operational during migration.

## Architecture

- **Backend:** Rust, Axum, Tokio, SQLx (PostgreSQL)
- **Database and identity:** existing Supabase PostgreSQL and Supabase Auth
- **API contract:** JSON REST API with OpenAPI documentation planned
- **Deployment:** Docker-compatible; deployment target to be validated
- **Structure:** modular monolith; split services only if measured needs justify it

## Repository layout

```text
backend/       Rust API service
docs/          architecture and migration documentation
database/      reviewed, versioned database changes (none applied by this scaffold)
tests/         cross-version and integration test plans
```

## Safety rules

1. The existing Minto repository and production service remain untouched.
2. V2 and V3 may coexist against the same Supabase project.
3. No destructive schema changes or production DDL as part of scaffolding.
4. Preserve Supabase Auth claims, PostgreSQL RLS, and existing authorization rules.
5. Never commit credentials, service-role keys, or production secrets.
6. Financial calculations must use exact decimal/integer arithmetic, never binary floating point.

## Getting started

See [docs/RUST_ARCHITECTURE.md](docs/RUST_ARCHITECTURE.md) and [docs/MIGRATION_PLAN.md](docs/MIGRATION_PLAN.md).

The current scaffold is intentionally small. Feature modules will be added only after their existing behavior and database contracts have been audited.
