# V2 compatibility baseline

## Provenance and limits

This baseline is derived from a read-only review of the V2 Python and SQL sources, including the existing trip-accounting unit tests. It is not a runtime capture and does not establish which SQL is installed in production. The fixtures under tests/compatibility are source-derived examples; their CI checks validate fixture structure only until matching V3 calculation modules exist.

## Request/response fixtures

The HTTP fixture records the authenticated invalid-username branch of GET /profile/username/availability: a name outside the 3–24 character lowercase letter, digit, and underscore rule returns HTTP 400 with an invalid_username JSON error. A valid username reaches a Supabase RPC; its runtime response is not captured here.

## Money and rounding observed in V2

- Entry amounts are parsed by stripping grouping commas, converting to Python float, rejecting blank/invalid/non-finite/negative/zero values and values above the configured rupee limit, then applying round(value, 2).
- The personal ledger RPC accepts PostgreSQL numeric values with no more than two decimal places, requires a positive amount, and caps the amount at INR 100,000,000.
- Trip accounting converts rupees to whole paise with the V2 helper, sums balances as integers, and turns paise back into rupees only for output.
- Equal trip splits divide paise evenly; remainder paise go to names in input order so the shares sum exactly to the expense.
- V3 should use decimal parsing or integer paise and must not use f32/f64 for money. Half-paise boundary inputs need explicit fixtures and a product decision before the input parser is ported; the current V2 float behavior must not be silently mistaken for an exact decimal rule.

## Trip regression cases recorded

The fixture bundle covers pending/accepted/rejected shares, pending versus paid settlements, legacy split fallback, simplified settlements, and remainder paise ordering. Expected values are tied to named V2 regression tests where available.

## Runtime measurements still required

No request has been run against Supabase from this work. Query counts and timings are therefore NOT MEASURED. After secure runtime access is available, capture at least: personal transaction creation, bank transfer, dashboard/source balances, net worth, trip expense creation, share acceptance, settlement, and undo/delete behavior. Record response status/body, Supabase request or SQL count, and p50/p95 over repeatable runs. Keep results tagged as test-account-only and record cleanup IDs; do not include credentials.

## Current parity status

V3 currently has no feature handlers or finance/trip calculators. These fixtures are a baseline, not a passing V2/V3 parity claim.
