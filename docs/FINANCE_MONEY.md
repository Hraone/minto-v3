# Finance amount foundation

V3 finance calculations use a positive `AmountPaise` value stored as an integer count of paise. The current type rejects zero and values above the V2 personal-ledger maximum of INR 100,000,000. Rupee formatting is produced from integer division and remainder; financial values do not pass through `f32` or `f64`.

Equal splits divide the total paise evenly. Remainder paise are assigned to participants in input order, matching the observed V2 trip split rule. The split always preserves the total.

V3 also has an isolated `parse_v2_amount` compatibility helper. It trims input, removes commas, parses to `f64`, rejects invalid/non-finite, negative, raw zero (unless `allow_zero`), and raw values above INR 100,000,000, then rounds to two decimal places before converting to paise. This intentionally preserves V2's binary-float edge behavior and validation order; for example, a positive amount below half a paise can become zero after the pre-round zero check. Missing input is represented separately so each route can apply its V2 default. Callers must still decide whether a zero rounded result is valid for the relevant operation.

The authenticated personal-transaction creation route uses this parser and applies route-specific zero/default rules. Unit tests cover comma handling, float rounding boundaries, missing/zero/negative/non-finite/over-limit values, amount bounds, integer-only formatting, and equal-split remainder conservation. This is source-derived parity, not runtime V2/V3 journey validation.


## Source account balances

The `source_accounts` module mirrors V2's all-time balance helper in whole paise. Savings and cash balances are opening balance + incoming flows − outgoing flows and may be negative; they are flagged below minimum only when a positive minimum exists. Credit-card outstanding is opening balance + outgoing flows − incoming flows, floored at zero; limit remaining is floored at zero and absent for a zero/unset limit. Rows with no source, zero amount, or an explicit `affects_source_balance=false` are skipped; missing flags count in the balance as in V2. Source ordering remains the caller's responsibility.

The authenticated `GET /api/v1/sources` and `GET /api/v1/sources/balances` routes load active sources and all-time transaction flows inside the user's SQLx transaction-local RLS context and also filter by the authenticated user ID. They expose paise strings plus masked account metadata. CI tests cover flows, limits, below-minimum behavior, skipped rows, ordering, response conversion, and overflow; CI does not verify the live SQL schema, RLS, or runtime V2 parity.
