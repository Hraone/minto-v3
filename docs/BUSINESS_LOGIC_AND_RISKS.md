# Minto V2 — Business Logic and Migration Risk Notes

> Static review of selected pure-Python modules, unit tests, SQL RPC definitions, and instrumentation in `app.py`. Findings are source-derived; they are not runtime measurements.

## Reusable domain logic reviewed

### Dashboard finance (`dashboard_finance.py`)
- Period boundaries: today starts at local midnight; week is a rolling seven-day window from the supplied timestamp; year starts January 1; all-time has no lower bound; unrecognized values fall back to month start.
- Dashboard flow excludes transfer, lending, trip-expense-payment, and trip-settlement categories from income/outgoing totals to avoid treating internal movements as spend/income.
- Expense category and source breakdowns are calculated separately.
- Monetary aggregation uses Python `Decimal`, then rounds to cents with `ROUND_HALF_UP`; the public result is converted to Python float.
- Safe-to-spend keeps signed account balances, reserves the sum of each account's nonnegative minimum balance, subtracts positive commitments, and separately reports account-level minimum-balance shortfalls.
- Commitment filters distinguish current calendar month from unpaid positive commitments through a cutoff date.

### Trip accounting (`trip_accounting.py`)
- Trip balance logic keys members by stable member IDs and supports legacy name aliases from member snapshots.
- Payer totals count the full expense against its payer; accepted/settled shares count as owed by default; pending shares can optionally be included for projections; rejected shares are excluded.
- Legacy split rows are counted only when no newer share rows exist for that expense.
- Only paid settlements alter net balances.
- Suggested settlements greedily match largest debtors and creditors to reduce the number of transfers.
- User payables count accepted/settled responsibility, avoid charging the payer their own share, and subtract paid settlements.

### Important exact-money concern
`trip_accounting.to_paise()` currently converts through Python `float` and `round`. This is a parity behavior to test and a candidate correctness risk for decimal inputs; do not silently change it during a port. Rust implementation should use exact decimal/string-to-paise conversion with explicit rounding only after characterization tests establish the intended result.
Dashboard calculations aggregate with Decimal but return floats at the module boundary. V3 should expose exact decimal strings or a documented integer minor-unit representation in the API, while preserving display rounding semantics.

## Database transaction pattern identified

The SQL migration `migrations/atomic_personal_transaction_write.sql` adds:
- An idempotency key to `entries` with a partial unique index per user.
- Transaction metadata columns including date, transfer group, and previous-card-bill flag.
- A SECURITY INVOKER PL/pgSQL function `create_minto_personal_transaction` that checks `auth.uid()` matches the supplied user, validates an active owned source, inserts entry and transaction atomically, and returns the original entry ID on an idempotent retry.
- Execute permission granted to `authenticated` and revoked from `public`.

This function's invoker security and JWT/RLS context are part of its contract. Do not replace it with service-role writes or bypass RLS in V3.

## Other pure helpers reviewed
- Feedback validation enforces a fixed category list, optional integer rating 1–5, nonempty message, and 5,000-character maximum.
- Admin feedback validation restricts statuses/priorities to enumerated values; page parsing clamps to 1–100000 and defaults invalid input to 1.
- Login profile loader combines five profile preferences into one Supabase request and falls back to legacy loaders if the query fails.
- Default display names are randomly composed from fixed adjective/noun lists and should be persisted, not regenerated on each profile read.

## Existing test coverage observed
- Dashboard finance has deterministic unit tests for period boundaries, empty/income/outgoing periods, exclusion of internal movements, decimal aggregation, negative balances, reserve shortfalls, and commitment date filters.
- Separate test modules exist for admin validation, feedback validation, and login performance.
- No trip-accounting test file appeared in the repository test inventory inspected so far. Add explicit golden fixtures for member aliasing, pending/rejected shares, legacy splits, paid/pending settlements, and suggested settlements before porting.

## Existing performance instrumentation

`app.py` already measures:
- Total request duration and emits a `Server-Timing: app;dur=...` response header.
- Template context duration, including avatar and admin-role sub-stages.
- Authentication guard sub-stages such as account status, profile preferences, and auth verification.
- Login auth/profile/avatar stages.
- Additional staged timings in profile, planner, reports, and report-history routes.

These are useful starting points for a V2 baseline, but they do not by themselves provide DB pool wait, per-query duration/count, response payload size, or percentile distributions. V3 observability should preserve route-level traceability and add DB-level spans.

## RPC surface found in `app.py`

The application calls these Supabase RPCs:
- `create_minto_personal_transaction`
- `current_trip_expense_permissions`
- `current_trip_member_id`
- `current_trip_payables`
- `current_trip_settlement_links`
- `current_trip_share_links`
- `delete_linked_trip_expense_transaction`
- `get_minto_friend_shared_wishlist`
- `is_trip_owner`
- `list_minto_friend_contacts`
- `list_minto_friend_requests`
- `list_minto_friend_sharing_preferences`
- `list_minto_friends`
- `list_trip_friend_suggestions`
- `remove_minto_friend`
- `respond_friend_request`
- `save_monthly_finance_audit`
- `search_minto_users`
- `send_friend_request`
- `set_minto_friend_sharing_preferences`
- `set_monthly_finance_audit_reminder`

## Remaining work
- Inspect the full bodies of the trip/admin/report routes and their SQL functions.
- Review all remaining migrations, not only the two primary schema files.
- Build language-neutral expected-input/expected-output fixtures from the current Python tests and characterized edge cases.
- Map transaction atomicity and rollback semantics for every financial mutation.
- Verify auth/session refresh, RLS, and admin-role checks.
- Obtain safe V2 runtime logs or repeatable staging traces before publishing latency numbers. Static code review cannot provide real action timings.
