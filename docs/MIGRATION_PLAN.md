# Minto 3.0 — Migration Plan

## Guiding rule

Keep Minto V2 running and unchanged while V3 is developed and validated. V2 and V3 will share the existing Supabase project, so all database changes must be additive and backward-compatible until V2 is retired.

## Phase 0 — Discovery and audit

- Inventory every Flask route, HTTP method, request/response shape, and frontend caller.
- Map tables, columns, indexes, constraints, views, functions, triggers, RLS policies, and grants.
- Trace Supabase Auth, sessions, admin roles, Storage, Realtime, notifications, scheduled jobs, and external integrations.
- Document business rules and edge cases for all financial and social features.
- Capture a repeatable V2 performance baseline.
- Produce API, database, business-logic, and migration inventories.

## Phase 1 — Compatibility tests and baseline

- Add representative request/response fixtures from V2.
- Record query counts and timings for important user journeys.
- Create regression cases for transactions, transfers, balances, dashboard totals, net worth, trip accounting, settlements, and undo operations.
- Define exact decimal and rounding expectations.

## Phase 2 — Rust foundation

- Add configuration validation and secret-safe startup.
- Add Supabase JWT verification and authorization middleware.
- Add SQLx connection pool, health/readiness checks, structured tracing, and consistent errors.
- Add API versioning and OpenAPI contract generation.
- Add container build and CI checks.

## Phase 3 — Core finance

Migrate accounts, transactions, transfers, budgets, credit cards, dashboard, and net worth one capability at a time. Compare V3 results against V2 before enabling each capability.

## Phase 4 — Social and trip features

Migrate lending, friends, trips, trip accounting, settlements, chat, and related notifications with regression and authorization tests.

## Phase 5 — Administration and supporting features

Migrate admin tools, reports/PDF, profile, feedback, and notification workflows.

## Phase 6 — Performance and hardening

Profile end-to-end journeys. Tune SQL, indexes, pool sizing, caching, payloads, and frontend loading only where measurements show a bottleneck. Run concurrency, load, security, and failure-mode tests.

## Phase 7 — Controlled rollout

Deploy V3 to a private/staging audience. Use feature flags or explicit routing to control adoption. Monitor errors and data consistency. Keep rollback to V2 available. Retire V2 only after parity, operational stability, and an explicit migration decision.

## Non-negotiable safeguards

- No destructive DDL or production data rewrite during the initial audit/scaffold.
- No secrets in source control.
- Preserve RLS and existing authorization semantics.
- Avoid dual writes unless a carefully tested consistency strategy is documented.
- Never silently change financial rounding or settlement behavior.
