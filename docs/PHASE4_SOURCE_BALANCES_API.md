# Phase 4 source-balance endpoint

## Route

`GET /api/v1/sources` and `GET /api/v1/sources/balances` require a valid Supabase bearer token and return the same payload. The collection route lists active sources belonging to the authenticated user, sorted by source name and ID, with all-time balances and account metadata in integer paise. The balances path remains available for existing clients.

Example:

```json
{
  "sources": [
    {
      "id": "12",
      "name": "Everyday account",
      "source_type": "savings",
      "balance_paise": "125050",
      "outstanding_paise": null,
      "limit_left_paise": null,
      "below_minimum": false
    }
  ]
}
```

Each source also returns the masked account identifier and its first/last position, opening and minimum balances, credit limit, statement day, payment due days, and billing-cycle enabled flag. Paise fields are decimal strings. These values support the V2 account list/edit flows without returning full account numbers. Paise values are decimal strings to preserve precision in clients whose JSON number implementation is limited to JavaScript's safe integer range. Savings and cash balances may be negative. Credit-card outstanding is floored at zero; a configured positive limit produces a remaining limit that is floored at zero. Missing or non-positive limits are returned as null.

## Isolation and query behavior

The handler installs the verified JWT claims and fixed `authenticated` role in a SQLx transaction, then filters both source and transaction reads by the authenticated user ID. PostgreSQL RLS remains an additional boundary. No service-role or admin credential is used. It reads active source records and aggregates all-time transaction flows; it does not write data or execute migrations.

The SQL uses the V2 table and column names. Production schema version, role grants, RLS behavior, and real-connection results remain unverified. Do not treat CI as a live database check. A database-unavailable response is returned when no pool is configured or a query fails; detailed database errors are not sent to clients.

## Verification scope

Offline tests cover source-type recognition and precision-safe response conversion. Rust CI checks formatting, Clippy, and unit tests. Route/database integration and cross-user RLS tests require the two designated test accounts and a safely provided runtime connection. No live database was accessed for this implementation.


## Paginated transactions

`GET /api/v1/transactions?page=1` returns 20 of the authenticated user's transactions, newest first, along with total count and page metadata. Invalid page text defaults to page 1; page numbers are clamped to the available range.

Each transaction includes its ID, direction, category, optional expense category, optional description, transaction date, creation time, and optional source name/type. `amount_paise` is a decimal string or null. The route applies the same transaction-local JWT claims, authenticated database role, and explicit user filter as the source-balance route. It uses a left join constrained to the transaction owner's source so missing/inactive source records do not remove the transaction or expose another user's source.

Offline tests cover pagination defaults, empty results, rounding up, and out-of-range clamping. No live database was accessed.


## Atomic transaction creation

`POST /api/v1/transactions` accepts JSON fields `amount` (a decimal string), `direction`, `category`, `source_type_filter`, and `source_id` (a string), plus optional expense/investment category, counterparty, notes, ISO or legacy UI date, and submission key fields. Example: `{ "amount": "12.34", "direction": "out", "category": "expense", "expense_category": "food", "source_type_filter": "savings", "source_id": "12" }`. It mirrors V2's amount and business-input checks, verifies the active source and custom category under the authenticated user's RLS context, then calls the existing `public.create_minto_personal_transaction(uuid, text, jsonb, text)` RPC in the same user-scoped transaction. The RPC provides the atomic entry/transaction pair and idempotency behavior. The handler does not fall back to separate inserts.

This write route requires that the existing V2 atomic-write migration has already been applied in the shared project and that its `authenticated` grant works with the configured connection role. The code does not execute DDL or install the function. If the RPC is missing or unavailable, the route returns a generic failure and creates no partial entry. Live schema state and grants have not been verified.

The success response contains `ok`, `message`, and `entry_id`. Validation errors use HTTP 400; database unavailability uses HTTP 503; atomic write failure uses HTTP 500. Offline tests cover V2 fixed-category choices, date normalization, and exact rupee decimal conversion. They do not exercise the production RPC.


## Account-source creation

`POST /api/v1/sources` creates one authenticated user's savings, cash, or credit-card source. It validates the V2 name, type, four-digit identifier, amount, and optional billing-cycle rules; inserts only that user's row inside the transaction-local authenticated RLS context; and returns the new source ID. Unique name/identifier conflicts return HTTP 409.

This route uses the existing `user_sources` columns for opening/minimum balances, credit limits, account identifiers, and card billing-cycle fields. Those columns and the active RLS policy must already exist. The handler performs no schema changes. The project migration state and authenticated table grants remain unverified; live read/write and cross-user checks are pending. Unit tests cover name trimming/truncation, identifiers, amount formatting, and V2 card-cycle parsing behavior.


## Account identifier updates

`PATCH /api/v1/sources/{source_id}/identifier` accepts `account_identifier` (blank clears it; otherwise exactly four ASCII digits) and `account_identifier_position` (`first` or `last`, default `last`). The update filters by both source ID and authenticated user ID inside the user-scoped RLS transaction. It returns 404 for a source not owned by the user and 409 for an existing name/identifier pair. The existing identifier columns and unique indexes must already be deployed; this route does not add them.

## Credit-card billing-cycle update

`PATCH /api/v1/sources/{source_id}/card-cycle` accepts integer JSON fields `statement_day` (1–31) and `payment_due_days` (0–60). It enables the billing cycle and updates only a source owned by the authenticated user whose type is `credit_card`. Missing or out-of-range values return HTTP 400; a missing, non-credit-card, or other user's source returns HTTP 404. The update runs in the same transaction-local Auth/RLS context as the other source routes. Existing card-cycle columns and grants must already be deployed. No schema changes are made.

## Current-month category budget status

`GET /api/v1/budgets` returns each budget for the current month in the V2 business timezone (Asia/Kolkata), ordered by category. Each row includes budget, spent, and remaining amounts as integer-paise strings, plus a one-decimal percentage string using half-even rounding. Spending includes the authenticated user's expense transactions dated within the month and groups missing expense categories as `other`, matching V2. The read runs with transaction-local Auth/RLS context and an explicit user filter. If the budget table or required query is unavailable, the route returns a generic HTTP 503; it does not hide a database problem as an empty budget list. `POST /api/v1/budgets` accepts `category` and `amount`, allows the V2 fixed expense categories plus the authenticated user's own custom expense categories, and upserts the current month's budget. `DELETE /api/v1/budgets/{budget_id}` removes only the authenticated user's matching budget and returns 404 when it is not owned or does not exist. Both writes use the same transaction-local Auth/RLS context; the upsert relies on the existing `(user_id, month_start, category)` uniqueness rule. These routes add no schema objects. The live schema/index/grants and runtime V2 parity remain unverified.

## Transaction deletion

`DELETE /api/v1/transactions/{entry_id}` deletes an authenticated user's transaction. If it belongs to a transfer group, the route deletes all of that user's linked legs together. It removes matching fixed-expense payment rows first when that table exists, then deletes the corresponding `entries` rows so the existing cascade removes transaction rows. All steps run in one user-scoped SQLx transaction; a failed cleanup or partial entry deletion rolls back the operation. Other users' rows are never included. The response returns the deleted IDs and whether the transaction belonged to a linked transfer. If the group is a credit-card loan payment, the route also restores the loan balance and removes its payment-history row in the same transaction. This relies on the existing transfer-group column, entry cascade, and optional fixed-expense and credit-card loan tables; deployed schema, grants, and RLS behavior are not live-verified.

## Atomic bank transfers

`POST /api/v1/transfers` accepts a positive V2-compatible `amount`, distinct active savings-source IDs (`from_source_id` and `to_source_id`), optional `notes`, and an optional `submission_key`. It creates an outgoing and incoming `transfer` transaction with the same UUID `transfer_group`. Both legs call the existing `create_minto_personal_transaction` RPC inside one user-scoped SQLx transaction; an error or commit failure rolls back both legs. When supplied, the submission key is suffixed separately for each leg so retries remain idempotent. The route never falls back to separate inserts.

The RPC must already accept the V2 `transfer_group` transaction field and the authenticated database role must retain its grant. Source ownership, active status, and savings type are checked within the RLS transaction and with explicit user filters. Invalid amount/source input returns HTTP 400; missing DB/RPC support fails without a partial transfer. No SQL is executed by this code change, and live schema, RPC, grant, and runtime results remain unverified.

## Credit-card bill and EMI payments

`POST /api/v1/card-payments` accepts a V2-compatible positive `amount`, an active savings/cash `from_source_id`, an active credit-card `to_source_id`, optional `notes`, optional first-payment `previous_card_bill` answer, optional `submission_key`, and optional `payment_type` (`regular` by default or `loan`). The first card payment asks whether the bill predates the user's use of Minto when the profile setup flag is absent or false. Previous bills are marked on both transfer legs so they reduce balances without being categorized as spending.

Both modes record the outgoing and incoming `transfer` transactions with one `transfer_group` through the existing transaction RPC inside one user-scoped SQLx transaction. Loan mode also locks the active loan attached to the card, rejects payments above its outstanding amount, reduces the loan outstanding, records a `credit_card_loan_payments` row, and deactivates its linked fixed expense when the loan is paid off. Failures roll back the ledger legs and loan changes together. Per-leg idempotency keys are scoped by payment type; replayed loan payments are checked against the stored transfer group before any second loan reduction.

The response includes the transfer group and entry IDs, the stored previous-bill flag, payment type, and loan ID / remaining outstanding for loan payments. Source ownership and type are checked under authenticated RLS context and explicit user filters. Existing RPC, profile/source/loan columns, grants, and live RLS behavior remain unverified.
## Credit-card loan / EMI setup

`PUT /api/v1/sources/{source_id}/cc-loan` creates or updates the authenticated user's loan attached to an active credit-card source. It accepts `name`, `original_amount`, `outstanding_amount`, `monthly_emi`, optional `start_date`, and required `end_date`. Money inputs are V2-compatible rupee values; dates accept ISO `YYYY-MM-DD` and V2's `D-MMM-YYYY` form. Outstanding may be zero but cannot exceed the original amount. The existing loan row and linked fixed-expense EMI row are saved in one user-scoped SQLx transaction.

The route sets the loan active only while outstanding is positive and links/updates the corresponding `fixed_expenses` row, matching V2's EMI reminder behavior. `DELETE /api/v1/sources/{source_id}/cc-loan` deactivates the loan and its linked fixed expense; it preserves loan/payment history. Both routes validate source ownership and type under the authenticated RLS context and explicit user filter.

This relies on the existing `credit_card_loans` table, its `(user_id, source_id)` uniqueness rule, and `fixed_expenses.loan_id` plus its partial unique index. This change runs no SQL and adds no schema objects. Deployed columns, grants, and RLS remain unverified. Loan allocation is available through the `payment_type: "loan"` card-payment mode described above.


## Finance dashboard flow

`GET /api/v1/dashboard?period=month` supports `today`, `week`, `month`, `year`, and `all`; unknown or omitted values default to `month`. Date cutoffs use the V2 Asia/Kolkata business date. The response contains incoming, outgoing, and net paise totals, expense totals by category, outgoing totals by category, outgoing totals by source, and the five most recent transactions for that period. Monetary values are decimal strings in paise.

The aggregation excludes transfers, lending, trip-expense payments, and trip settlements from income/outgoing flow, matching V2's dashboard helper. The response also includes active credit-card statement forecasts using the current billing cycle, bill-affecting transactions, and active EMI amounts, plus unpaid fixed-expense and investment commitments and card bills due in the next 31 days. Overdue unpaid fixed items remain listed. The `safe_to_spend` summary follows V2's cash and minimum-reserve calculation, subtracts the same upcoming commitments, and includes the current salary cycle when an active salary income exists. Its `commitments_complete` flag is false if a forecast or commitment query failed; clients must treat the amount as partial in that case. Optional forecast/commitment and salary-cycle query failures preserve the flow summary, matching V2's optional-dashboard behavior. The read uses one user-scoped SQLx transaction with transaction-local Auth/RLS context and explicit owner filters. The protected manual net-worth path remains pending. Live schema, grants, RLS behavior, and runtime parity are not verified.
