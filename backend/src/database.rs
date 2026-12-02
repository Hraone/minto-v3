use std::time::Duration;

use sqlx::{postgres::PgPoolOptions, PgPool};

use crate::config::DatabaseConfig;

pub(crate) fn create_pool(config: DatabaseConfig) -> PgPool {
    PgPoolOptions::new()
        .max_connections(config.max_connections)
        .acquire_timeout(config.acquire_timeout)
        .connect_lazy_with(config.connect_options)
}

pub(crate) async fn is_ready(pool: Option<&PgPool>, timeout: Duration) -> bool {
    let Some(pool) = pool else {
        return false;
    };

    matches!(
        tokio::time::timeout(timeout, sqlx::query("SELECT 1").execute(pool)).await,
        Ok(Ok(_))
    )
}

#[cfg(test)]
mod tests {
    use super::is_ready;
    use std::time::Duration;

    #[tokio::test]
    async fn readiness_is_false_when_database_is_not_configured() {
        assert!(!is_ready(None, Duration::from_millis(10)).await);
    }
}
