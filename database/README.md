# V3 database change conventions

Minto V2 remains the primary application while V2 and V3 coexist on the same Supabase PostgreSQL project. This phase adds no SQL migration and does not execute SQL.

## File and review rules

- Put future V3 migrations in database/migrations using a sortable UTC timestamp and short purpose, for example 20261202153000_add_profile_setting.sql.
- Treat every migration already applied to a database as immutable. Correct mistakes with a new forward migration.
- Keep changes additive and compatible with the currently deployed V2: prefer new nullable columns, new tables, new indexes, and new functions. Keep old columns and behavior available until V2 is retired.
- Do not drop or rename V2 objects, rewrite existing financial rows, change a column's meaning, or remove grants, policies, functions, triggers, or enum values during coexistence.
- Separate schema changes from data backfills. Backfills must be restartable, bounded, observable, and safe while V2 is running.
- Do not add a migration runner to application startup. A migration is an explicit release operation after review and staging rehearsal.
- Keep RLS enabled and grants narrow on every new user-data table. Review ownership, SECURITY DEFINER, search_path, and execute grants for every new function.
- Avoid dual writes. A V3 feature must have a documented single writer and an idempotency/consistency plan before writing shared financial data.

## Required review before staging

For each proposed migration, document the V2 behavior it must preserve, inspect the schema and migration state in an isolated staging project, apply to a disposable snapshot first, verify both V2 and V3 paths, and retain a rollback or forward-fix plan. Review lock duration and table size for indexes or backfills. Never infer live schema state from checked-in SQL alone.

No migration is present in this directory yet. The checked-in V2 SQL and V3 database map are references; neither proves which SQL has been applied to Supabase.
