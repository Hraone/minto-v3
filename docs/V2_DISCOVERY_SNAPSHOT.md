# V2 Integration Discovery Snapshot

This snapshot records static findings from the V2 GitHub source at commit `d3ac50c07c6d758382deca3905b66a981f40df94`. It is source-only: it does not establish the live production schema, deployed migration order, current grants, policies, or runtime behavior. V2 was read only.

## Application surface

A static scan of `app.py` found 105 Flask route decorators. The largest route groups are trips (21), profile (17), friends (7), API (6), and transactions (5). Other route families cover authentication, reports, net worth, budgets, recurring income/expenses, sources, chat, feedback, wishlists, and administration (including routes registered in `admin_panel.py`). This count includes static asset and health/version routes and may differ from the number of user-facing API operations.

The application also loads Supabase JS v2 in `templates/base.html`; migrating the Flask server does not by itself replace browser-side Supabase behavior.

## Database access and trusted operations

Static inspection found direct PostgREST table access for profiles, categories, entries, transactions, sources, admin roles, net-worth records, feedback, wishlists, notifications, reports, recurring income/expense data, credit-card loan data, and trip/social data.

The Python code calls named RPCs for atomic personal transaction writes, friend searches/requests/sharing, and trip membership, expense permissions, payables, settlement links, and chat unread counts. Preserve these transaction boundaries and server-side authorization semantics when replacing callers. Never substitute a service-role key for user-scoped requests.

## SQL files present in the V2 repository

A read-only file listing found six SQL files:

| File | Static definitions found |
|---|---|
| `schema.sql` | 20 distinct table names touched by 96 create/alter statements; 17 RLS policies |
| `trip_mode_v1_5_migration.sql` | 3 distinct tables touched by 18 create/alter statements; 1 RLS policy |
| `minto_v2_migration.sql` | 10 distinct tables touched by 45 create/alter statements; 30 functions; 19 RLS policies; 2 triggers; 76 GRANT/REVOKE statements; 30 SECURITY DEFINER mentions |
| `trip_pending_shares_migration.sql` | 4 functions; 1 trigger; 9 GRANT/REVOKE statements; 4 SECURITY DEFINER mentions |
| `minto_v2_1_username_availability_migration.sql` | 1 function; 2 GRANT/REVOKE statements; 1 SECURITY DEFINER mention |
| `atomic_finance_writes_migration.sql` | 5 functions; 9 GRANT/REVOKE statements; 5 SECURITY DEFINER mentions |

These are counts within individual files, not additive counts of deployed objects: table definitions and alterations overlap, and `schema.sql` already includes some features also represented by later migration files. The static filename scan does not establish execution order or which files were applied to the production project. No SQL was run.

The reviewed `minto_v2_migration.sql` defines friend-request/friend-pair and trip RLS policies for active membership, owners, expenses, shares, splits, and settlements. It includes privileged RPC paths for friend operations, trip writes, and payables. The other SQL files also define atomic personal-finance/transfer writes and pending-share synchronization. Full body, owner, grant, and identity-guard review remains incomplete.

## Financial compatibility constraints

- V2 personal transaction creation is routed through `create_minto_personal_transaction` to keep related database writes atomic.
- V2 amount parsing strips commas, converts text to Python `float`, rejects non-finite, negative, or over-limit raw values, checks raw zero before rounding, then returns `round(value, 2)`. The V3 compatibility helper now has source-derived boundary vectors; route-specific defaults and rounded-zero handling still need wiring and parity checks.
- Trip equal-split logic distributes remainder paise in participant input order.
- V2 trip balance logic counts pending, accepted, and settled shares as owed, excludes rejected shares, supports stable member IDs and legacy names, falls back to legacy splits only when no share rows exist for an expense, and changes balances for paid settlements only. Its settlement suggestion sort preserves member-map insertion order for tied amounts.
- Deletion paths can remove linked records through RPCs; these must be reviewed as a unit before implementing V3 deletion.

## Deferred discovery work

Still required: complete route/request/response and frontend-caller mapping; verify migration application order; inventory deployed columns, constraints, triggers, RLS, grants, function owners and bodies; inspect Auth/passkey and session flows, Storage, Realtime, push notifications and scheduled jobs; and capture performance baselines. No production database was queried for this snapshot.
