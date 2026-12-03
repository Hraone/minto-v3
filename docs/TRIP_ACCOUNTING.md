# Trip accounting foundation

The V3 trip accounting module is a pure calculation layer over integer paise. It does not read or write Supabase and is not wired to an HTTP route.

It records the source-derived V2 rules:

- Expenses count as paid against their payer.
- Accepted and settled shares count as owed by default; pending shares are included only for projected balances; rejected shares are excluded.
- Legacy name-only splits apply only when no share rows exist for that expense.
- Paid settlements change net balances; pending settlements do not.
- Settlement suggestions match creditors and debtors using whole paise.
- User payables exclude a member's own expense shares and subtract paid settlements from that member.

Amounts enter this module as paise. V2 converts some values from Python floating point; V3's string-to-paise parser remains separate and unresolved until the V2 boundary rounding policy is selected. The module's tests exercise source-derived cases but are not live database/RLS tests.

Compatibility limits still to review: V2 uses Unicode `casefold()` for legacy display-name aliases, while this Rust helper uses lowercase normalization; suggestions use stable lexical member-ID ordering to break ties, while Python preserves map insertion order. Prefer stable member IDs and add fixtures for any observed Unicode or tied-settlement cases before claiming full parity.
