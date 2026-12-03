# Finance amount foundation

V3 finance calculations use a positive `AmountPaise` value stored as an integer count of paise. The current type rejects zero and values above the V2 personal-ledger maximum of INR 100,000,000. Rupee formatting is produced from integer division and remainder; financial values do not pass through `f32` or `f64`.

Equal splits divide the total paise evenly. Remainder paise are assigned to participants in input order, matching the observed V2 trip split rule. The split always preserves the total.

This is a domain foundation only. It adds no transaction or account handlers and performs no database operations. Amount string parsing remains unresolved: the reviewed V2 helper parses through Python floating point and applies `round(value, 2)`, while the SQL RPC requires at most two decimal places. V3 must not silently treat those as the same rule. Until a product-compatible parser is selected, no HTTP finance route accepts amounts through this type.

Unit tests cover the amount bounds, integer-only formatting, zero-participant rejection, and conservation/order of remainder paise. The implementation is source-derived from the V2 personal-ledger SQL cap and the trip split regression tests. It does not establish runtime parity for V2 input rounding.
