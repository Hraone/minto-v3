# Minto 3.0 — Rust Architecture

## Design

Start with a modular monolith. Keep domain boundaries explicit while avoiding the operational and network overhead of premature microservices.

## Initial technology choices

| Area | Choice | Rationale |
|---|---|---|
| HTTP | Axum | Async Rust HTTP routing and middleware |
| Runtime | Tokio | Async runtime |
| PostgreSQL | SQLx | Async PostgreSQL access and connection pooling |
| Serialization | Serde | JSON request/response models |
| Observability | tracing | Structured application spans and logs |
| API specification | OpenAPI (planned) | Stable contract for web and mobile clients |

## Proposed domain boundaries

Users and profiles; accounts; transactions; transfers; budgets; credit cards; dashboard and net worth; lending; trips; settlements; friends; chat; notifications; administration; reports.

These are proposed boundaries, not implemented modules. Each module must be mapped to the current Python routes, SQL, triggers, RLS policies, and tests before implementation.

## Authentication and authorization

- Validate Supabase-issued JWTs using the project's supported signing configuration.
- Preserve user identity and relevant JWT claims.
- Preserve PostgreSQL RLS; application checks supplement rather than silently replace database authorization.
- Never expose the Supabase service-role key to clients.
- Define and test admin authorization explicitly.

## Data and money

- Reuse the existing Supabase PostgreSQL database during the coexistence period.
- Use SQLx with bounded connection pools and explicit query timeouts.
- Use PostgreSQL NUMERIC and Rust decimal/integer representations for money.
- Define currency scale and rounding behavior explicitly.
- Do not use f32/f64 for financial values.

## Performance measurement

Measure client navigation/rendering separately from API handler time, pool wait, SQL execution, serialization, and network transfer. Report p50/p95/p99, query counts, payload sizes, throughput, and resource use under repeatable workloads. Establish targets only after the V2 baseline is captured.

## Not yet implemented

JWT verification, database connectivity, migrations, feature routes, OpenAPI generation, metrics, and deployment configuration are intentionally deferred until configuration and compatibility requirements are audited.
