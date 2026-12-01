# Minto V2 — Database Map (Static SQL Inventory)

> Preliminary extraction from committed SQL files only. This is not a live database introspection and may not represent every migration ever applied to production.

## Source files
- `schema.sql`
- `minto_v2_migration.sql`
- Additional feature migrations under `migrations/` and root-level `*_migration.sql` files still need individual review.

## Extracted objects
- Table declarations found across the two primary SQL files: 0
- Function declarations found: 0
- Policy declarations found: 0
- Index declarations found: 0

### Tables


### Functions
No function declarations found in these two files.

### RLS policies
No policy declarations found in these two files.

### Indexes
No index declarations found in these two files.

## Important limitations
- Does not inspect the live Supabase catalog, grants, publication membership, storage buckets/policies, extensions, cron jobs, or secrets.
- The root and `migrations/` SQL files beyond the two primary files must be reviewed and ordered.
- Table declarations do not reveal every column dependency, foreign key, trigger, or runtime query.
- Production schema drift must be checked using read-only catalog queries before any migration is proposed.

## Migration safety
No SQL was executed. Do not apply this inventory as a migration. Preserve RLS, grants, foreign keys, triggers, and backward compatibility while V2 and V3 coexist.
