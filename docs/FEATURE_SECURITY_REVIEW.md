# Minto V2 — Feature Migration and Security Review (Partial)

> Static review of selected feature migrations. This is not a live Supabase security audit. Function bodies, grants, policy expressions, and migration execution history must be reviewed before implementation.

## High-risk database capabilities identified

| Area | Objects / behavior found | V3 requirement |
|---|---|---|
| Admin | `admin_roles`, `admin_activity_logs`, `admin_set_role`, `admin_update_feedback` | Preserve role escalation protections and audit logging; verify exact authorization inside SECURITY DEFINER functions |
| Direct messages | `direct_messages`, friend-check helper, read/send policies, Realtime publication | Preserve accepted-friend checks, sender/recipient identity rules, read-state semantics, and realtime access |
| Friend sharing | `friend_sharing_preferences` and four SECURITY DEFINER RPCs | Keep sharing preferences user-controlled; verify every RPC derives/validates caller identity and does not leak friend data |
| Monthly finance audit | Audit and reminder tables plus save/reminder RPCs | Preserve ownership, unique period semantics, reminder scheduling and idempotency |
| Trip expenses | Shared expense creation and personal-transaction linking RPCs | Preserve atomicity, trip membership checks, duplicate prevention and rollback behavior |
| Trip shares/settlements | Share acceptance and settlement-paid RPCs | Preserve settlement state transitions and authorization; regression-test undo/reversal behavior |
| Notifications | User inbox, daily push subscriptions/send history, notification RLS and Realtime | Preserve per-user isolation, push opt-in, deduplication and unread state |
| Trip chat | `trip_chat_messages` and member-based read/send policies | Preserve trip membership authorization and realtime delivery |
| Feedback | `user_feedback` with own-row read/submit policies | Preserve ownership and validation |
| Announcements | `app_announcements` | Determine audience visibility, admin publishing permissions and active-date rules |

## SECURITY DEFINER review flags

The selected migrations contain SECURITY DEFINER functions in:
- Admin role and feedback operations.
- Direct friend message helper.
- Friend sharing preference and shared-wishlist/contact RPCs.
- Trip expense creation and personal transaction linking.
- Trip share acceptance and settlement state changes.

These functions are privileged execution boundaries. Before porting them:
1. Inspect each complete function body and its owner.
2. Verify a safe `search_path` is set explicitly.
3. Verify caller identity is derived from `auth.uid()` and supplied user IDs cannot be spoofed.
4. Verify friendship, trip membership, ownership, and role checks occur inside the privileged function.
5. Inspect EXECUTE grants/revokes and ensure PUBLIC/anon cannot invoke privileged paths.
6. Test direct SQL/RPC calls, not only calls through Flask routes.

A SECURITY DEFINER count alone does not prove a vulnerability. It marks code requiring careful review.

## Realtime and push dependencies

- Direct messages and hybrid notifications explicitly reference Supabase Realtime publication behavior.
- Trip chat has row-level read/send policies; publication membership and realtime authorization must be checked separately.
- Daily expense push uses per-user subscriptions and send-history tables.
- Scheduled push reminders and daily push delivery depend on scheduler/cron configuration and external delivery credentials; static migrations do not establish production schedule state.

## Migration caveats

- The repository contains multiple feature-specific SQL files and root-level migrations. Their lexical filename order is not necessarily execution order.
- Some migrations alter existing tables without declaring them, so table/function counts from CREATE TABLE statements are not a complete schema inventory.
- No migration was applied and no production catalog was queried.
- Do not replace SECURITY DEFINER RPCs with service-role API writes without a formal security and behavior redesign.

## Protected manual net worth boundary (static V2 review)

The V2 `/net-worth` page uses a separate `SUPABASE_SERVICE_ROLE_KEY` client for `net_worth_security`, manual items, and snapshots. The schema enables RLS but deliberately defines no end-user policies on those protected tables. V2 verifies a separate per-user password and stores a 15-minute unlock expiry in the server-side Flask session; its current browser login alone is not sufficient to read the manual items.

V3 currently has only the authenticated SQLx role and does not configure a service-role client. Do not add authenticated-user policies to these tables or expose a service-role credential to a client to make the route work. A safe port needs a server-only privileged read path, a user-bound short-lived unlock mechanism, compatibility with existing Werkzeug password hashes, secret-manager configuration, and cross-user/expiry checks. The current environment has no staging project or runtime database connector, so the privileged path and live authorization cannot be validated here. The protected manual net-worth route remains intentionally unimplemented pending that security work.

## Next review targets

1. Read full SQL function bodies and all grants for every privileged RPC.
2. Review remaining migrations: push reminders, trip advances, trip mode, settlement permission fixes, linked expense deletion, profile theme, report history, wishlist, and Wrapped.
3. Inspect admin routes and templates alongside the admin SQL.
4. Trace each RPC call from Flask and record request parameters, return shape, and error mapping.
5. Verify realtime publication membership and scheduled jobs using read-only production introspection when explicitly authorized.
