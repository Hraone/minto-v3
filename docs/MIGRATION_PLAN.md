# Minto 3.0 — Shared Database Migration Plan

## Guiding rule

Keep Minto V2 running and unchanged while V3 is developed and validated against the existing Supabase PostgreSQL project. V2 remains the primary application until an explicit rollout decision. All schema changes during coexistence must be additive and backward-compatible.

## Phase 0 — Discovery and audit

- Inventory Flask routes, request/response shapes, frontend callers, tables, columns, functions, triggers, RLS, grants, and migration order.
- Trace Supabase Auth, sessions, admin roles, Storage, Realtime, notifications, scheduled jobs, and external integrations.
- Document business rules and edge cases for financial and social features.
- Capture repeatable V2 behavior and performance baselines.
- Record which findings are source-only and which have been verified against staging.

## Phase 1 — Shared database coexistence foundation

- Document the Supabase connection, TLS, secret-injection, and pool-sizing strategy without committing credentials.
- Add fail-fast environment validation, a lazy SQLx PostgreSQL pool, and separate liveness and database-readiness endpoints.
- Specify the verified Supabase JWT claims, transaction-local PostgreSQL context, allowlisted authenticated role, and RLS requirements for future SQLx requests.
- Establish additive-only, versioned migration conventions and V2 compatibility safeguards.
- Add offline configuration/readiness tests and document the staging verification still required.
- Keep schema migrations and feature data operations out of the foundation. Any production connectivity/RLS verification must use only the two designated test accounts, allowlisted test actions, no schema changes, and exact-ID cleanup.

Phase 1 code exit criteria are met: offline checks passed in CI, V2 is untouched, /health works without a database, and /ready reports ready only after SELECT 1. Database/RLS verification remains open. The user has chosen two dedicated accounts in the production Supabase project for that verification; no connection has been made and no schema changes are authorized.

## Phase 2 — Compatibility baseline

- Add representative request/response fixtures from V2.
- Record query counts and timings for important user journeys.
- Add regression cases for transactions, transfers, balances, dashboard totals, net worth, trip accounting, settlements, and undo operations.
- Define exact decimal and rounding expectations.

Source-derived fixtures and behavior notes are merged. Rust unit tests now execute the trip fixture cases and source-derived money/account calculation vectors; runtime journey measurements and future route parity remain open.

## Phase 3 — Authenticated Rust foundation (in progress)

- Verify Supabase JWTs using supported signing configuration and preserve trusted claims.
- Centralize user-scoped SQLx transactions that set transaction-local claims and switch only to the fixed authenticated database role.
- Add request tracing, a consistent error model, API versioning, and OpenAPI contract generation.
- Verify cross-user denial and pooled-connection context cleanup against the selected Supabase project with the two test accounts.

Current branch work adds signature and claim validation, a protected identity route, and the transaction helper. Offline JWT tests and Rust CI pass; live RLS/role checks are still pending. No live SQL has been executed.

## Phase 4 — Core finance (in progress)

Migrate accounts, transactions, transfers, budgets, credit cards, dashboard, and net worth one capability at a time. Compare V3 results against V2 before enabling each capability.

The safe domain slice adds integer-paise representation, V2-compatible equal splitting and float-then-round input parsing, plus source-account balance calculations over caller-supplied rows. No finance route or database query uses these helpers yet; route-specific defaults and zero handling still need to be wired and compared against V2.

## Phase 5 — Social and trip features (in progress)

Migrate lending, friends, trips, trip accounting, settlements, chat, and related notifications with regression and authorization tests.

The first pure calculation slice implements trip paid/owed/net balances, pending/rejected share handling, legacy split fallback, paid settlements, settlement suggestions, and per-user payables over integer paise. Source-derived unit tests and compatibility notes are included. No trip route or database query is enabled. Full route and RLS work depends on Phase 3 live verification.

## Phase 6 — Administration and supporting features

Migrate admin tools, reports/PDF, profile, feedback, and notification workflows through separately reviewed authorization paths.

## Phase 7 — Performance and hardening

Profile end-to-end journeys. Tune SQL, indexes, pool sizing, caching, payloads, and frontend loading only where measurements show a bottleneck. Run concurrency, load, security, and failure-mode tests.

## Phase 8 — Controlled rollout

Deploy V3 to a private/staging audience. Use feature flags or explicit routing to control adoption. Monitor errors and data consistency. Keep rollback to V2 available. Retire V2 only after parity, operational stability, and an explicit migration decision. The user has confirmed there is no staging project; do not deploy or route production traffic as part of this migration work without a separate explicit rollout decision.

## Non-negotiable safeguards

- No destructive DDL or production data rewrite during the initial foundation.
- No secrets in source control.
- Preserve RLS and existing authorization semantics.
- Avoid dual writes unless a carefully tested consistency strategy is documented.
- Never silently change financial rounding or settlement behavior.
