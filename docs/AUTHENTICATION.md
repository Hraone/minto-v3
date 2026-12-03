# Supabase authentication foundation

## Token verification

Protected routes require an Authorization bearer token. V3 verifies Supabase tokens locally and rejects malformed, expired, wrong-issuer, wrong-audience, wrong-role, or invalid-signature tokens. The verifier requires `exp`, `iss`, `aud`, and `sub`; it accepts only a UUID subject and the `authenticated` role.

For asymmetric Supabase signing keys, configure `SUPABASE_URL`. V3 fetches the project's public JWKS from `/auth/v1/.well-known/jwks.json`, accepts ES256 and RS256, selects a key by `kid`, and caches keys in memory for ten minutes. An unknown key ID causes a refresh. The private signing key is never required by V3.

For legacy HS256 tokens only, configure `SUPABASE_JWT_SECRET` through the secret manager. It must be at least 32 bytes and is never logged. Supabase recommends asymmetric signing keys for production; HS256 support exists only for compatibility with projects that have not migrated signing keys.

`SUPABASE_URL` is the HTTPS project origin without a path or credentials. It is public configuration, but must still identify the intended Supabase project. Without it, `/api/v1/me` returns HTTP 503. Health and readiness routes remain public.

## Verified identity

`GET /api/v1/me` is protected by authentication middleware and returns only the verified user UUID. Middleware attaches the parsed verified claims as an `AuthenticatedUser` request extension. It does not trust user-editable metadata for authorization.

## SQLx RLS transaction boundary

Feature code must begin user data access with `begin_user_transaction(pool, user)`. The helper starts one SQLx transaction, binds the verified claims JSON into transaction-local `request.jwt.claims`, then executes the fixed `SET LOCAL ROLE authenticated` statement. The caller must use and finish that transaction for all protected queries. A failed setup returns an error and the dropped transaction rolls back.

Do not query protected tables through the raw pool, use session-level claims, or derive the PostgreSQL role from a request or token. The runtime login must be permitted to assume the existing `authenticated` role; this has not been verified against the live project.

## Verification still required

The current implementation has not been run against Supabase. Required before protected feature queries are enabled:

- CI compilation and formatting checks for the new auth and transaction foundation.
- Cross-user denial and pooled-connection reuse tests against the selected database with the two designated test users.
- Confirmation that the project's actual signing algorithm and database role grants match this configuration.
- Confirmation that RLS policies consume `request.jwt.claims` in the expected shape.

No SQL was executed and no live database settings were changed for this work.
