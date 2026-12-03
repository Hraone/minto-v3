# V2 and V3 shared Supabase database

## Operating model

V2 remains the primary application. V3 connects to the existing Supabase PostgreSQL project as a separate Rust service after its environment is configured. Sharing the database does not authorize either service to write every table: V3 features need an explicit ownership, RLS, and consistency review before reads or writes are added.

V3 currently exposes liveness/readiness and a protected identity route. It has no feature data queries and never runs migrations at startup. The readiness probe executes only `SELECT 1`; passing it proves connectivity, not schema compatibility or RLS behavior.

## Connection and secret configuration

Get the connection string from the Supabase Dashboard Connect dialog for the intended project and environment. Inject it as `DATABASE_URL` through the deployment secret manager or a local environment variable. Never put a real URL, password, API key, JWT, or user credential in source control, a committed environment file, logs, issue text, or this document. URL-encode reserved password characters.

Use a persistent backend with a direct PostgreSQL endpoint when its network supports the project's IP version. If the backend network is IPv4-only, use the Supabase shared session pooler. Use transaction-pooler mode only for short-lived/serverless workloads after configuring SQLx to disable its prepared-statement cache with `statement-cache-capacity=0` and validating transaction-local behavior. Copy the exact host, port, and username from the Dashboard; do not construct pooler endpoints from a project reference.

The backend requires an explicit TLS mode in `DATABASE_URL`: `sslmode=require` or stronger certificate verification. The SQLx pool is lazy, defaults to five application connections, caps the configurable maximum at twenty, and has a three-second default acquire/readiness timeout. Tune pool size only after checking Supabase's project connection limits and V2 usage.

`DATABASE_URL` is optional for running liveness during local development. Without it, `/health` remains available and `/ready` returns HTTP 503 with `database=not_configured`. With a URL, `/ready` performs a bounded `SELECT 1` and returns HTTP 200 only after PostgreSQL responds. No connection is opened during startup.

Example shape only; replace every placeholder using the Dashboard and a secret manager:

    postgresql://<least-privilege-login>:<percent-encoded-password>@<host>:<port>/<database>?sslmode=require

Do not use a production superuser, a `service_role` credential, or a login with `BYPASSRLS` for request-scoped data access. The runtime database login must be a reviewed least-privilege role that can assume the existing `authenticated` database role for user requests. If that role cannot be safely provisioned without broadening V2 access, keep V3 feature access on the Supabase Data API until a reviewed design exists.

## Supabase Auth and RLS context for SQLx

V2's ordinary data access uses the signed-in user's Supabase access token with the anon key; its SQL policies call `auth.uid()` and rely on RLS. Some narrowly scoped server actions use a separate service-role client. V3 must not treat that exceptional server-side path as the user-data default.

Phase 3 adds authentication middleware and `GET /api/v1/me`. It verifies the JWT signature, issuer, audience (`authenticated`), expiry, UUID subject, and `role=authenticated`. For asymmetric signing, configure the public `SUPABASE_URL`; the verifier fetches the project's JWKS endpoint and accepts ES256 or RS256 signatures. For legacy HS256 signing only, set `SUPABASE_JWT_SECRET` through a secret manager. The signing secret is never committed or logged. See [AUTHENTICATION.md](AUTHENTICATION.md) for exact behavior and configuration.

Each user-data operation must start through `begin_user_transaction` and use that transaction for all protected statements. The helper binds the verified claims JSON into transaction-local `request.jwt.claims`, then issues a fixed `SET LOCAL ROLE authenticated` statement. The role is not chosen from a token, request, or user-editable metadata. Commit or rollback clears the transaction-local context before the pooled connection can serve another user. Do not query protected tables through the raw pool or use session-level claims.

The current helper is not yet used by feature queries. Its required database grants and RLS behavior have not been verified against the live project. Fail closed on authentication or context setup errors; never fall through to a privileged client after an RLS denial. Admin operations need a separate, explicitly reviewed authorization path.

## Verification and database access

Phase 1's configuration, lazy SQLx pool, liveness/readiness probes, and operating rules are merged. The readiness probe remains connectivity-only.

The user has chosen two dedicated test accounts in the production Supabase project because no staging project exists. No database connection has been made. Any later connectivity/RLS work must be narrowly scoped to those accounts, avoid schema changes and external notifications, record IDs created by the test, and clean up only those exact rows and relations. Do not run financial or cross-user mutation scenarios until the table policies, cleanup, and side-effect behavior are understood.

Phase 3 still requires CI and then cross-user denial, pooled-connection context cleanup, project signing-algorithm confirmation, and runtime role-grant confirmation. Provide `DATABASE_URL`, short-lived test-user JWTs, and any legacy signing secret only through a secure runtime secret store when those checks are ready. Do not send them in chat or commit them.

## References

- [Supabase database connection methods](https://supabase.com/docs/guides/database/connecting-to-postgres)
- [Supabase row level security](https://supabase.com/docs/guides/database/postgres/row-level-security)
- [Supabase JWT signing keys](https://supabase.com/docs/guides/auth/signing-keys)
- [SQLx PostgreSQL connection options](https://docs.rs/sqlx/0.8.6/sqlx/postgres/struct.PgConnectOptions.html)
