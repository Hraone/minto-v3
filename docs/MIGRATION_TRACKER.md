# Minto 3.0 — Migration Tracker

## Phase status summary

- Phase 0 — Discovery and audit: In progress; a source-pinned inventory of all 105 Flask route decorators, handlers, declared methods, auth-related decorators, and source lines is recorded; SQL/RPC and route contract/security mapping remain partial.
- Phase 1 — Shared database foundation: Code, documentation, and CI complete; no staging project exists, and production test-account connectivity/RLS verification remains user-managed.
- Phase 2 — Compatibility baseline: Source-derived fixtures and docs merged; runtime measurements and Rust parity tests remain pending.
- Phase 3 — Authenticated Rust foundation: Code, offline JWT tests, and CI checks pass in a draft PR; live RLS and pooled-connection verification remain pending.
- Phase 4 — Core finance: In progress; integer-paise calculations, authenticated source list/balance reads, source creation, identifier/card-cycle updates, paginated transaction reads, atomic personal transaction create/delete, bank transfers, regular/loan card payments, card-loan setup/update/removal with linked fixed-expense updates, current-month budget read/upsert/delete, and a period-based dashboard flow summary with card forecasts, 31-day upcoming commitments, salary-cycle data, and safe-to-spend are implemented with offline tests. Loan payment deletion restores outstanding balance and removes its history row atomically. The net-worth helper remains offline-only. Live schema/RPC/RLS verification and the protected net-worth route remain pending. Static review of V2 commit d3ac50c confirms there are no dedicated source-deletion or transaction-update handlers to port.
- Phase 5 — Social and trips: In progress on a separate branch; offline trip-accounting rules, V2 fixtures, auth/error foundations, and the full route inventory are recorded. Trip API routes, runtime authorization/parity, and the remaining social features are pending.
- Phases 6–8 — Administration/supporting features, hardening, and rollout: Not started.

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
- [ ] Add executable Rust parity tests as the corresponding V3 calculation modules are implemented

## Phase 3 — Authenticated Rust foundation (code complete; runtime verification pending)

- [x] Add Supabase JWT signature, issuer, audience, expiry, subject, and role validation
- [x] Add a protected current-user identity route
- [x] Add the user-scoped SQLx transaction helper with transaction-local claims and the fixed authenticated role
- [x] Document secret configuration and authentication behavior
- [x] Confirm compilation, formatting, linting, and unit tests in CI
- [ ] Verify cross-user denial and pooled-connection context cleanup against the selected Supabase project using the two designated test accounts
- [ ] Confirm project signing algorithm and runtime role grants

## Repository foundation

- [x] Create Rust workspace
- [x] Add minimal Axum health endpoint
- [x] Record initial architecture and migration safeguards
- [x] Add CI formatting, Clippy, and test checks
- [x] Add reproducible local environment example
- [x] Add container build

## Discovery

- [x] Extract initial Flask route inventory (105 route decorators; includes health/version/static routes)
- [ ] Complete request/response and frontend API contract mapping
- [x] Extract preliminary table/function/index inventory from primary SQL files
- [ ] Complete column, constraint, trigger, RLS, grant, and migration-order mapping
- [x] Identify feature-specific RLS policies and privileged SECURITY DEFINER RPC areas (partial review)
- [x] Review selected privileged SQL function bodies, grants, and identity checks (static; partial)
- [x] Document the protected manual net-worth service-role boundary and 15-minute unlock semantics from static V2 review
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
- [x] Implement and test the V2 float-then-round amount parser in integer paise
- [x] Document its validation order and rounded-zero edge case
- [x] Add source-derived all-time savings, cash, and credit-card balance calculations
- [x] Add authenticated source creation, identifier-update, and card-cycle update routes, source listing and source-balance reads, and paginated transaction listing using user-scoped RLS context; response amounts are precision-safe paise strings
- [x] Add an authenticated personal transaction creation route that uses the existing atomic V2 RPC and V2-compatible input validation
- [x] Add authenticated atomic transaction deletion with linked-transfer grouping and fixed-expense payment cleanup
- [x] Add two-leg authenticated bank transfers through the existing atomic RPC in one SQLx transaction
- [x] Add regular credit-card bill payments as an atomic linked transfer, with the V2 first-payment previous-bill question
- [x] Add authenticated current-month category-budget read, upsert, and delete routes with V2 timezone, category, amount, and half-even percentage behavior
- [ ] Verify the deployed RPC, role grant, SQL schema, and RLS behavior against the shared project without applying changes
- [x] Confirm from the source-pinned V2 route inventory (commit d3ac50c) that no dedicated source-deletion or transaction-update handlers exist; no parity routes are required
- [x] Add authenticated card-loan setup/update/removal and linked fixed-expense updates under user-scoped SQLx context
- [x] Add atomic CC loan/EMI payment allocation and restore the loan ledger when its linked transfer is deleted
- [x] Add a period-based dashboard flow summary with recent transactions
- [x] Add card forecasts, unpaid commitments, salary-cycle, and safe-to-spend to the period dashboard
- [ ] Add the protected net-worth route
- [x] Add source-derived net-worth calculation helper and offline unit coverage (not connected to routes or database)
- [ ] Connect net-worth calculations to authenticated route and user-scoped queries
- [ ] Add executable V2/V3 parity for each implemented calculation and route
