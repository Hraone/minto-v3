# Phase 4 source-balance endpoint

## Route

`GET /api/v1/sources/balances` requires a valid Supabase bearer token. It returns active sources belonging to the authenticated user, sorted by source name and ID, with all-time balances in integer paise.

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

Paise values are decimal strings to preserve precision in clients whose JSON number implementation is limited to JavaScript's safe integer range. Savings and cash balances may be negative. Credit-card outstanding is floored at zero; a configured positive limit produces a remaining limit that is floored at zero. Missing or non-positive limits are returned as null.

## Isolation and query behavior

The handler installs the verified JWT claims and fixed `authenticated` role in a SQLx transaction, then filters both source and transaction reads by the authenticated user ID. PostgreSQL RLS remains an additional boundary. No service-role or admin credential is used. It reads active source records and aggregates all-time transaction flows; it does not write data or execute migrations.

The SQL uses the V2 table and column names. Production schema version, role grants, RLS behavior, and real-connection results remain unverified. Do not treat CI as a live database check. A database-unavailable response is returned when no pool is configured or a query fails; detailed database errors are not sent to clients.

## Verification scope

Offline tests cover source-type recognition and precision-safe response conversion. Rust CI checks formatting, Clippy, and unit tests. Route/database integration and cross-user RLS tests require the two designated test accounts and a safely provided runtime connection. No live database was accessed for this implementation.


## Paginated transactions

`GET /api/v1/transactions?page=1` returns 20 of the authenticated user's transactions, newest first, along with total count and page metadata. Invalid page text defaults to page 1; page numbers are clamped to the available range.

Each transaction includes its ID, direction, category, optional expense category, optional description, transaction date, creation time, and optional source name/type. `amount_paise` is a decimal string or null. The route applies the same transaction-local JWT claims, authenticated database role, and explicit user filter as the source-balance route. It uses a left join constrained to the transaction owner's source so missing/inactive source records do not remove the transaction or expose another user's source.

Offline tests cover pagination defaults, empty results, rounding up, and out-of-range clamping. No live database was accessed.
