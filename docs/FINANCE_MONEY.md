# Finance amount foundation

V3 finance calculations use a positive `AmountPaise` value stored as an integer count of paise. The current type rejects zero and values above the V2 personal-ledger maximum of INR 100,000,000. Rupee formatting is produced from integer division and remainder; financial values do not pass through `f32` or `f64`.

Equal splits divide the total paise evenly. Remainder paise are assigned to participants in input order, matching the observed V2 trip split rule. The split always preserves the total.

V3 also has an isolated `parse_v2_amount` compatibility helper. It trims input, removes commas, parses to `f64`, rejects invalid/non-finite, negative, raw zero (unless `allow_zero`), and raw values above INR 100,000,000, then rounds to two decimal places before converting to paise. This intentionally preserves V2's binary-float edge behavior and validation order; for example, a positive amount below half a paise can become zero after the pre-round zero check. Missing input is represented separately so each route can apply its V2 default. Callers must still decide whether a zero rounded result is valid for the relevant operation.

No HTTP finance route or database operation uses this parser yet. Unit tests cover comma handling, float rounding boundaries, missing/zero/negative/non-finite/over-limit values, amount bounds, integer-only formatting, and equal-split remainder conservation. This is source-derived parity, not runtime V2/V3 journey validation.
