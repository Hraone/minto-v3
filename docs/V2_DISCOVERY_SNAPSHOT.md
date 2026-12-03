# V2 Integration Discovery Snapshot

This snapshot records static findings from the V2 GitHub source at commit `d3ac50c07c6d758382deca3905b66a981f40df94`. It is source-only: it does not establish the live production schema, deployed migration order, current grants, policies, or runtime behavior. V2 was read only.

## Application surface

A static scan of `app.py` found 105 Flask route decorators. The largest route groups are trips (21), profile (17), friends (7), API (6), and transactions (5). Other route families cover authentication, reports, net worth, budgets, recurring income/expenses, sources, chat, feedback, wishlists, and administration (including routes registered in `admin_panel.py`). This count includes static asset and health/version routes and may differ from the number of user-facing API operations.

The application also loads Supabase JS v2 in `templates/base.html`; migrating the Flask server does not by itself replace browser-side Supabase behavior.

## Database access and trusted operations

Static inspection found direct PostgREST table access for profiles, categories, entries, transactions, sources, admin roles, net-worth records, feedback, wishlists, notifications, reports, recurring income/expense data, credit-card loan data, and trip/social data.

The Python code calls named RPCs for atomic personal transaction writes, friend searches/requests/sharing, and trip membership, expense permissions, payables, settlement links, and chat unread counts. Preserve these transaction boundaries and server-side authorization semantics when replacing callers. Never substitute a service-role key for user-scoped requests.

## Selected SQL migration findings

The V2 repository's `minto_v2_migration.sql` contains definitions or alterations touching 11 distinct named tables across 46 table statements, 31 named functions, and 19 named RLS policies. The reviewed migration includes friend-request/friend-pair policies and trip policies for active membership, owners, expenses, shares, splits, and settlements. It also defines SECURITY DEFINER/RPC paths for trip writes and payables.

These counts cover this migration file only. They are not a full schema inventory: the repository contains other migrations, and live Supabase state may differ. Before any V3 query or migration is enabled, inventory every migration in order and verify deployed definitions, owners, grants, RLS policies, and function bodies through an approved read-only process.

## Financial compatibility constraints

- V2 personal transaction creation is routed through `create_minto_personal_transaction` to keep related database writes atomic.
- V2 amount parsing converts text to Python `float`, rounds to two decimal places, rejects non-finite values, and enforces a configured upper bound. Boundary behavior must be captured before replacing it with decimal parsing.
- Trip equal-split logic distributes remainder paise in participant input order.
- V2 trip balance logic supports stable member IDs and legacy names, falls back to legacy splits only when no share rows exist for an expense, and changes balances for paid settlements only.
- Deletion paths can remove linked records through RPCs; these must be reviewed as a unit before implementing V3 deletion.

## Deferred discovery work

Still required: complete route/request/response and frontend-caller mapping; inspect all migration files in order; inventory deployed columns, constraints, triggers, RLS, grants, function owners and bodies; inspect Auth/passkey and session flows, Storage, Realtime, push notifications and scheduled jobs; and capture performance baselines. No production database was queried for this snapshot.
