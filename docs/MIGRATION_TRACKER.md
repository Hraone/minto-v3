# Minto 3.0 — Migration Tracker

## Repository foundation
- [x] Create Rust workspace
- [x] Add minimal Axum health endpoint
- [x] Record initial architecture and migration safeguards
- [ ] Add CI formatting, lint, and test checks
- [ ] Add reproducible local development instructions
- [ ] Add container build

## Discovery
- [x] Extract initial Flask route inventory (104 route decorators)
- [ ] Complete request/response and frontend API contract mapping
- [x] Extract preliminary table/function/index inventory from primary SQL files
- [ ] Complete column, constraint, trigger, RLS, grant, and migration-order mapping
- [x] Identify feature-specific RLS policies and privileged SECURITY DEFINER RPC areas (partial review)
- [x] Review selected privileged SQL function bodies, grants and identity checks (static; partial)
- [ ] Complete function-body, grant, owner, and authorization review across all migrations
- [ ] Inventory Auth, Realtime, Storage, notifications, and scheduled jobs
- [x] Review initial dashboard finance and trip accounting helpers
- [x] Record finance precision and migration risks
- [ ] Document remaining feature business logic and edge cases
- [ ] Capture V2 performance baseline from runtime traces (static instrumentation reviewed)

## Backend foundation
- [ ] Configuration and secret validation
- [ ] Supabase JWT verification
- [ ] SQLx pool and readiness checks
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
