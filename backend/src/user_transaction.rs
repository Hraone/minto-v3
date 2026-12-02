use sqlx::{PgPool, Postgres, Transaction};

use crate::auth::AuthenticatedUser;

/// Opens a transaction with the verified Supabase claims and RLS role installed.
///
/// All statements that access user data must use this transaction. The application
/// role is a fixed SQL identifier; it is never taken from the token or request.
pub(crate) async fn begin_user_transaction(
    pool: &PgPool,
    user: &AuthenticatedUser,
) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    let claims = user.claims.to_string();

    sqlx::query("SELECT set_config('request.jwt.claims', $1, true)")
        .bind(claims)
        .execute(&mut *transaction)
        .await?;

    sqlx::query("SET LOCAL ROLE authenticated")
        .execute(&mut *transaction)
        .await?;

    Ok(transaction)
}
