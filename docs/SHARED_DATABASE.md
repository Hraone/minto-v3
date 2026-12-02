# V2 and V3 shared Supabase database

## Operating model

V2 remains the primary application. V3 connects to the existing Supabase PostgreSQL project as a separate Rust service after its environment is configured. Sharing the database does not authorize either service to write every table: V3 features need an explicit ownership, RLS, and consistency review before reads or writes are added.

The current V3 backend contains health and readiness endpoints only. It has no feature queries and never runs migrations at startup. The readiness probe executes only SELECT 1; passing it proves connectivity, not schema compatibility or RLS behavior.

## Connection and secret configuration

Get the connection string from the Supabase Dashboard Connect dialog for the intended project and environment. Inject it as DATABASE_URL through the deployment secret manager or a local environment variable. Never put a real URL, password, API key, JWT, or user credential in source control, a committed environment file, logs, issue text, or this document. URL-encode reserved password characters.

Use a persistent backend with a direct PostgreSQL endpoint when its network supports the project's IP version. If the backend network is IPv4-only, use the Supabase shared session pooler. Use transaction-pooler mode only for short-lived/serverless workloads after configuring SQLx to disable its prepared-statement cache with statement-cache-capacity=0 and validating transaction-local behavior. Copy the exact host, port, and username from the Dashboard; do not construct pooler endpoints from a project reference.

The backend requires an explicit TLS mode in DATABASE_URL: sslmode=require or stronger certificate verification. The SQLx pool is lazy, defaults to five application connections, caps the configurable maximum at twenty, and has a three-second default acquire/readiness timeout. Tune pool size only after checking Supabase's project connection limits and V2 usage.

DATABASE_URL is optional for running liveness during local development. Without it, /health remains available and /ready returns HTTP 503 with database=not_configured. With a URL, /ready performs a bounded SELECT 1 and returns HTTP 200 only after PostgreSQL responds. No connection is opened during startup.

Example shape only; replace every placeholder using the Dashboard and a secret manager:

    postgresql://<least-privilege-login>:<percent-encoded-password>@<host>:<port>/<database>?sslmode=require

Do not use a production superuser, a service_role credential, or a login with BYPASSRLS for request-scoped data access. The runtime database login must be a reviewed least-privilege role that can assume the authenticated database role for user requests. If that role cannot be safely provisioned without broadening V2 access, keep V3 feature access on the Supabase Data API until a reviewed staging design exists.

## Supabase Auth and RLS context for SQLx

V2's ordinary data access uses the signed-in user's Supabase access token with the anon key; its SQL policies call auth.uid() and rely on RLS. Some narrowly scoped server actions use a separate service-role client. V3 must not treat that exceptional server-side path as the user-data default.

Before V3 sends a user's query through SQLx, middleware must verify the Supabase JWT using the project's supported signing configuration. Decoding a token without signature, issuer, audience, and expiry validation is not authentication. Preserve the full verified claims object needed by existing policies and functions, including sub and role; do not derive authorization from user-editable metadata.

Each user-data operation must run inside one SQLx transaction. Set the verified request.jwt.claims with a bound parameter and transaction-local setting, then switch to the allowlisted authenticated database role before querying. In SQL terms, the transaction shape is:

    BEGIN;
    SELECT set_config('request.jwt.claims', $1, true);
    SET LOCAL ROLE authenticated;
    -- Run only this request's authorized statements.
    COMMIT;

The third argument to set_config makes the claim context transaction-local. Commit or rollback clears it before the pooled connection can serve another user. Never use session-level SET for claims or role, accept arbitrary role names from a token, or run protected-table queries through the raw pool before the role and claims are set. Reject unexpected roles such as service_role for user requests.

Admin jobs need a separate, explicit authorization path with tightly scoped access and audit logs. A user transaction must never fall through to an admin pool after an RLS denial. Add cross-user and pooled-connection reuse tests against isolated staging before any V3 feature performs data access.

## Phase 1 scope and remaining verification

Phase 1 adds configuration validation, a lazy SQLx pool, liveness/readiness probes, and the rules in this document. It does not add JWT verification, a user-query helper, or a migration. JWT verification and enforced user transaction middleware belong to the next backend-auth phase.

The user has chosen two dedicated test accounts in the production Supabase project for connectivity and RLS checks because no staging project exists. Those checks are still pending. Keep them narrowly scoped to those accounts, avoid schema changes and external notifications, record the IDs created by each run, and clean up only those exact test-created rows and relations. The readiness probe executes only SELECT 1 and does not exercise RLS. Do not run financial or cross-user mutation scenarios until their cleanup and side-effect behavior are understood.

Provide DATABASE_URL and short-lived test-user JWTs through a secure runtime secret store when database-backed checks are ready. Do not send them in chat or commit them.

## References

- [Supabase database connection methods](https://supabase.com/docs/guides/database/connecting-to-postgres)
- [Supabase row level security](https://supabase.com/docs/guides/database/postgres/row-level-security)
- [SQLx PostgreSQL connection options](https://docs.rs/sqlx/0.8.6/sqlx/postgres/struct.PgConnectOptions.html)
