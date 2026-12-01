# Minto V2 — Privileged SQL Function Review (Static, Partial)

Reviewed against the current default-branch SQL files in `Hraone/minto`. This is source review only: no SQL was executed and no live database catalog, function owner, effective grants, or deployed migration state was queried.

## Review method

For each selected privileged function, inspect:
- `SECURITY DEFINER` and explicit `search_path`
- Caller identity source (`auth.uid()` versus caller-supplied IDs)
- Ownership, friendship, trip-membership and role checks
- EXECUTE grants/revokes visible in the migration
- Data returned and side effects
- Locking/idempotency where state changes are involved

A static SQL file cannot prove that the deployed function body or grants match the repository.

## Findings

### F-01 — Friend-check RPC can act as a relationship oracle
**Severity: Medium / verify before V3 parity**

File: `migrations/direct_friend_messages_migration.sql`  
Function: `public.are_minto_friends(uuid, uuid)`

The function is SECURITY DEFINER, accepts two arbitrary UUID arguments, and returns whether those users are friends. The migration revokes PUBLIC and grants EXECUTE to `authenticated`, but the function body does not constrain either argument to `auth.uid()`.

The direct-message RLS policies use this helper appropriately for the row's sender/recipient pair. However, an authenticated caller may also invoke the RPC directly with arbitrary UUID pairs and learn a yes/no relationship bit, subject to UUID discovery. This is a privacy-information exposure, not evidence that message contents are exposed.

**V3 action:** Do not expose this helper as a public API endpoint. Prefer an internal policy helper that is not directly executable by application users, or redesign it to enforce caller participation. Check actual Supabase EXECUTE grants before assigning final severity.

### F-02 — Admin RPC identity is a trusted service boundary
**Severity: High impact if service-role credentials or caller identity are mishandled; no direct SQL bypass observed**

File: `migrations/admin_panel_mvp.sql`  
Functions: `admin_set_role(uuid, boolean, uuid)`, `admin_update_feedback(bigint, text, text, uuid)`

Both functions are SECURITY DEFINER with explicit `search_path = pg_catalog, public, auth`. Both check the supplied actor ID against `admin_roles`. EXECUTE is revoked from PUBLIC, anon and authenticated and granted only to `service_role`.

This design makes the server-side service-role caller a trust boundary: the database function trusts the actor UUID supplied by that privileged caller. If the V2 server derives it from the authenticated session (rather than request JSON), the pattern can be sound. The service-role key must never reach a browser or mobile client.

**V3 action:** Verify the Flask call sites derive actor identity from the verified session. In V3 derive actor identity from verified JWT context inside the database-facing service, never from a client-supplied actor field. Keep service-role credentials server-only. Test last-admin protection and audit-log outcomes.

### F-03 — Trip advance and settlement RPCs perform in-function membership/ownership checks
**Severity: No direct bypass identified in reviewed paths; regression-critical**

Files: `trip_advance_received_migration.sql`, `trip_advance_delete_migration.sql`, `trip_share_settlement_expense_migration.sql`

Observed safeguards include:
- Signed-in identity required through `auth.uid()`.
- Trip membership and active-member checks.
- Archived-trip write rejection.
- Advance deletion restricted to the user who recorded it.
- Amount positivity, upper bound and two-decimal precision checks for received advances.
- Settlement payer/recipient/owner checks and row locking around state changes.

These paths mutate ledger-like state and create/reverse personal transactions. A superficially equivalent API implementation could break balances or duplicate transactions.

**V3 action:** Build golden fixtures for guest and registered members, payer/recipient undo flows, advance deletion, archived trips, and retries. Port each transition as a transaction and preserve the exact legacy state machine until parity is proven.

### F-04 — Shared trip expense creation validates the split in the privileged function
**Severity: No direct bypass identified in reviewed path; verify malformed JSON behavior**

File: `trip_expense_manual_personal_link_migration.sql`  
Function: `create_shared_trip_expense(...)`

The function checks caller authentication, trip membership, archive state, amount/category, payer membership, split array shape, duplicate member IDs, active split members, positive two-decimal shares, and total equality. It inserts the expense and split/share rows in one function call. The separate linking function checks expense ownership, trip membership, payer identity for group trips, active account ownership, and duplicate link state.

**V3 action:** Preserve atomic creation and one-time linking. Add malformed JSON, missing keys, nonnumeric values, duplicate IDs, stale member, and concurrent-link tests. Confirm exact EXECUTE grants for both functions (the reviewed excerpt explicitly shows grants for the link function; inspect the deployed ACL and full migration for create function).

### F-05 — Friend-sharing RPCs enforce accepted friendship and opt-in gates
**Severity: No direct bypass identified in reviewed functions; privacy regression-critical**

File: `migrations/friend_sharing_preferences_migration.sql`

The reviewed functions require a signed-in caller for preference changes and shared-wishlist access, resolve the friend by username, check the accepted friendship row, and gate wishlist/contact fields using the other user's per-friend preference and global profile switches. EXECUTE is revoked from PUBLIC and granted to authenticated for the four RPCs.

**V3 action:** Preserve both levels of opt-in. Test each direction independently, revoked friendship, changed username, disabled global switches, and no preference row. Never expose emails, phone numbers, or wishlist fields from a broad profile endpoint.

### F-06 — Linked expense deletion scopes both rows to the caller
**Severity: No direct bypass identified in reviewed path; destructive action needs regression tests**

File: `delete_linked_trip_expense_transaction_migration.sql`

The function requires `auth.uid()`, matches the transaction and trip expense through their link, requires both records to belong to the caller, locks the rows, rejects archived trips, then deletes the trip expense and entry so balance triggers can run. EXECUTE is revoked from PUBLIC/anon and granted to authenticated.

**V3 action:** Test wrong user, mismatched transaction, already-deleted link, archived trip, cascade behavior, and balance-trigger effects in a disposable database.

## Cross-cutting migration rules

1. Treat all SECURITY DEFINER functions as security boundaries; record owner, full definition, configuration, and effective ACL from the live catalog before replacing them.
2. Never trust user IDs, roles, account IDs, trip-member IDs, or ownership claims sent by a client without deriving or checking them against the authenticated principal.
3. Keep money exact. Existing SQL uses NUMERIC and validates paise precision in selected paths; Rust must not use binary floating point.
4. Keep ledger mutations transactional, lock contested rows, and make retry behavior explicit.
5. Preserve RLS. SQLx using a privileged database role must explicitly establish the authenticated user's JWT claims/context before relying on Supabase RLS; otherwise RLS behavior will differ from the existing PostgREST path.
6. Do not apply repository migrations to the shared production Supabase project as part of this audit.

## Not yet reviewed

- Full SECURITY DEFINER inventory across every root-level and nested migration.
- Function owners, effective ACLs, `proconfig`, trigger execution context and deployed definitions.
- Remaining trip RPCs and all friend-request/search RPCs.
- Cron/scheduler state, Realtime publication membership, Storage policies and Auth settings.
- Live schema drift and migration execution order.

## Sources inspected

- `migrations/direct_friend_messages_migration.sql`
- `migrations/admin_panel_mvp.sql`
- `trip_advance_received_migration.sql`
- `trip_advance_delete_migration.sql`
- `trip_expense_manual_personal_link_migration.sql`
- `trip_share_settlement_expense_migration.sql`
- `migrations/friend_sharing_preferences_migration.sql`
- `delete_linked_trip_expense_transaction_migration.sql`
