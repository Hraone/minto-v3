# Trip accounting foundation

The V3 trip accounting module is a pure calculation layer over integer paise. It does not read or write Supabase and is not wired to an HTTP route.

It records the source-derived V2 rules:

- Expenses count as paid against their payer.
- Pending, accepted, and settled shares count as owed; rejected shares are excluded, matching V2's balance helper.
- Legacy name-only splits apply only when no share rows exist for that expense.
- Paid settlements change net balances; pending settlements do not.
- Settlement suggestions match creditors and debtors using whole paise; equal amounts preserve the caller's member input order, matching V2's stable sort.
- User payables exclude a member's own expense shares and subtract paid settlements from that member.

Amounts enter this module as paise. String parsing is implemented separately in the V2-compatible money helper, but routes do not call it yet. The module's tests exercise source-derived cases but are not live database/RLS tests.

Compatibility limit still to review: V2 uses Unicode `casefold()` for legacy display-name aliases, while this Rust helper uses lowercase normalization. Prefer stable member IDs and add fixtures for Unicode aliases before claiming full parity. The suggestion function requires the caller to pass balances in the same member order used by the V2 map.
