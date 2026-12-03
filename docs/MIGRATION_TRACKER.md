# Minto 3.0 — Migration Tracker

## Phase status summary

- Phase 0 — Discovery and audit: In progress; the source-only snapshot records 105 Flask route decorators, a selected migration's tables/functions/RLS policy counts, and key Supabase/RPC/finance constraints. Full route and migration mapping plus runtime-only findings remain open.
- Phase 1 — Shared database foundation: Code, documentation, and CI complete; production test-account connectivity and RLS verification pending secure runtime access.
- Phase 2 — Compatibility baseline: Source-derived fixtures/docs are merged; Rust now executes trip fixture parity and money/source calculation vectors in CI. Runtime journey measurements remain pending.
- Phase 3 — Authenticated Rust foundation: JWT verification, user-scoped transaction context, JSON auth errors, request-ID tracing, initial OpenAPI contract, offline tests, and CI pass on the current branch; signing configuration, live RLS, and pooled-connection verification remain pending.
- Phase 4 — Core finance: In progress; integer-paise amount type and V2 equal-split behavior pass CI; amount parsing, API handlers, DB queries, and remaining finance features are pending.
- Phase 5 — Social and trip features: In progress; pure source-derived trip balance calculations and tests are implemented; routes, persistence, friend/chat/notification behavior, and live authorization checks are pending.
- Phases 6–8 — Administration, hardening, and rollout: Not started.

## Phase 1 — Shared database coexistence foundation

- [x] Document the shared Supabase connection and secret-injection strategy
- [x] Specify SQLx transaction-local Auth/RLS context and least-privilege database-role requirements
- [x] Establish additive-only migration conventions and V2 compatibility safeguards
- [x] Add environment validation, an optional lazy SQLx pool, and health/readiness routes
- [x] Add offline configuration and readiness unit tests
- [x] Run Rust formatting, Clippy, and unit tests in CI
- [ ] Verify connectivity and RLS isolation using only the two designated production test accounts, with exact-ID cleanup and no schema changes

## Phase 2 — Compatibility baseline

- [x] Add a source-derived HTTP request/response fixture for invalid username availability input
- [x] Add source-derived trip accounting fixtures based on the existing V2 regression tests
- [x] Document observed V2 money validation, rounding, atomic write, and trip split semantics
- [x] Add CI checks that the compatibility fixture bundles remain well-formed
- [ ] Capture authenticated request/response results, query counts, and timings for representative journeys
- [x] Add executable Rust parity tests for implemented trip accounting, amount parsing, equal splits, and source balances
- [ ] Add route-level parity tests as authenticated V3 handlers are implemented

## Phase 3 — Authenticated Rust foundation (code complete; runtime verification pending)

- [x] Add Supabase JWT signature, issuer, audience, expiry, subject, and role validation
- [x] Add a protected current-user identity route
- [x] Add the user-scoped SQLx transaction helper with transaction-local claims and the fixed authenticated role
- [x] Add JSON authentication errors, request-ID tracing, and an initial OpenAPI contract
- [x] Document secret configuration and authentication behavior
- [x] Confirm compilation, formatting, linting, and unit tests in CI
- [ ] Verify cross-user denial and pooled-connection context cleanup against the selected Supabase project using the two designated test accounts
- [ ] Confirm project signing algorithm and runtime role grants

## Phase 5 — Social and trip features (in progress)

- [x] Implement pure trip balance calculations for paid/owed/net paise
- [x] Match V2 pending/accepted/settled and rejected share behavior, legacy split fallback, and paid settlement rules
- [x] Add settlement suggestions and user payable calculation
- [x] Add offline source-derived calculation tests and compatibility notes
- [ ] Add trip HTTP routes and SQLx/RLS persistence after Phase 3 runtime verification
- [ ] Migrate friends, chat, and notifications
- [x] Preserve V2 stable input order when suggested settlements have tied amounts
- [x] Use full Unicode case folding for legacy aliases and add an expansion regression vector
- [ ] Verify Unicode data-version parity with the V2 Python runtime

## Repository foundation

- [x] Create Rust workspace
- [x] Add minimal Axum health endpoint
- [x] Record initial architecture and migration safeguards
- [x] Add CI formatting, Clippy, and test checks
- [x] Add reproducible local environment example
- [x] Add container build

## Discovery

- [x] Extract source-pinned Flask route inventory with handler, declared methods, function decorators, and source lines (105 decorators; 91 handlers carry `@login_required`; request/response and full authorization mapping remains open; see `docs/V2_ROUTE_INVENTORY.md`)
- [ ] Complete request/response and frontend API contract mapping
- [x] Extract preliminary table/function/index inventory from primary SQL files
- [ ] Complete column, constraint, trigger, RLS, grant, and migration-order mapping (selected-file inventory only in `docs/V2_DISCOVERY_SNAPSHOT.md`)
- [x] Identify feature-specific RLS policies and privileged SECURITY DEFINER RPC areas (partial review)
- [x] Review selected privileged SQL function bodies, grants, and identity checks (static; partial)
- [ ] Complete function-body, grant, owner, and authorization review across all migrations
- [ ] Inventory Auth, Realtime, Storage, notifications, and scheduled jobs
- [x] Review initial dashboard finance and trip accounting helpers
- [x] Record finance precision and migration risks
- [ ] Document remaining feature business logic and edge cases
- [ ] Capture V2 performance baseline from runtime traces (static instrumentation reviewed)

## Backend foundation

- [x] Configuration and secret validation
- [x] Supabase JWT verification
- [x] SQLx pool and readiness checks
- [ ] Error model and request tracing
- [ ] OpenAPI specification
- [ ] Integration test harness

## Feature migration

- [ ] Accounts and transactions
- [ ] Transfers and balances
- [ ] Budgets and credit cards
- [ ] Dashboard and net worth
- [ ] Lending and settlements
- [ ] Trips and trip accounting
- [ ] Friends and chat
- [ ] Notifications
- [ ] Admin, reports, profile, and feedback

## Validation and rollout

- [ ] V2/V3 regression parity
- [ ] Security and RLS verification
- [ ] Load and performance testing
- [ ] Staging rollout and monitoring
- [ ] Rollback rehearsal
- [ ] Explicit V2 retirement approval

## Phase 4 — Core finance (in progress)

- [x] Add bounded positive paise representation with integer-only formatting
- [x] Implement equal split with remainder paise assigned in input order
- [x] Implement and test V2 float-then-round parsing with boundary vectors
- [x] Document validation order and rounded-zero behavior
- [x] Add source-derived savings, cash, and credit-card balance calculations
- [x] Run Rust formatting, Clippy, and unit tests for the finance foundation in CI
- [ ] Wire parsing and balance calculations into authenticated finance routes
- [ ] Migrate accounts and transaction capability one route at a time
- [ ] Migrate transfers, budgets, credit cards, dashboard, and net worth
- [ ] Add executable V2/V3 parity for each implemented calculation and route
