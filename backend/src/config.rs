use std::{env, fmt, str::FromStr, time::Duration};

use sqlx::postgres::PgConnectOptions;
use url::Url;

pub(crate) struct AppConfig {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) database: Option<DatabaseConfig>,
    pub(crate) auth: Option<AuthConfig>,
}

pub(crate) struct DatabaseConfig {
    pub(crate) connect_options: PgConnectOptions,
    pub(crate) max_connections: u32,
    pub(crate) acquire_timeout: Duration,
}

pub(crate) struct AuthConfig {
    pub(crate) issuer: String,
    pub(crate) jwks_url: Option<String>,
    pub(crate) legacy_hs256_secret: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ConfigError(&'static str);

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for ConfigError {}

impl AppConfig {
    pub(crate) fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    fn from_lookup(mut lookup: impl FnMut(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let host = lookup("HOST").unwrap_or_else(|| "0.0.0.0".to_owned());
        if host.trim().is_empty() {
            return Err(ConfigError("HOST must be a non-empty address"));
        }

        let port = match lookup("PORT") {
            Some(value) => value
                .parse::<u16>()
                .ok()
                .filter(|port| *port > 0)
                .ok_or(ConfigError("PORT must be an integer from 1 to 65535"))?,
            None => 3000,
        };

        let max_connections = parse_bounded_setting(
            lookup("DATABASE_MAX_CONNECTIONS"),
            "DATABASE_MAX_CONNECTIONS",
            5,
            1,
            20,
        )?;
        let acquire_timeout_secs = parse_bounded_setting(
            lookup("DATABASE_ACQUIRE_TIMEOUT_SECS"),
            "DATABASE_ACQUIRE_TIMEOUT_SECS",
            3,
            1,
            30,
        )?;

        let database = match lookup("DATABASE_URL") {
            Some(value) if !value.trim().is_empty() => Some(DatabaseConfig {
                connect_options: parse_database_url(&value)?,
                max_connections,
                acquire_timeout: Duration::from_secs(u64::from(acquire_timeout_secs)),
            }),
            _ => None,
        };

        let auth = parse_auth_config(lookup("SUPABASE_URL"), lookup("SUPABASE_JWT_SECRET"))?;

        Ok(Self {
            host: host.trim().to_owned(),
            port,
            database,
            auth,
        })
    }
}

fn parse_auth_config(
    supabase_url: Option<String>,
    legacy_hs256_secret: Option<String>,
) -> Result<Option<AuthConfig>, ConfigError> {
    let legacy_hs256_secret = legacy_hs256_secret.filter(|value| !value.trim().is_empty());
    let Some(supabase_url) = supabase_url.filter(|value| !value.trim().is_empty()) else {
        if legacy_hs256_secret.is_some() {
            return Err(ConfigError(
                "SUPABASE_URL is required when SUPABASE_JWT_SECRET is configured",
            ));
        }
        return Ok(None);
    };

    let mut url = Url::parse(&supabase_url)
        .map_err(|_| ConfigError("SUPABASE_URL must be a valid HTTPS project URL"))?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.path(), "" | "/")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ConfigError(
            "SUPABASE_URL must be an HTTPS origin without credentials, path, query, or fragment",
        ));
    }

    if let Some(secret) = &legacy_hs256_secret {
        if secret.as_bytes().len() < 32 {
            return Err(ConfigError(
                "SUPABASE_JWT_SECRET must contain at least 32 bytes",
            ));
        }
    }

    let issuer = url.join("auth/v1")
        .map_err(|_| ConfigError("SUPABASE_URL must be a valid HTTPS project URL"))?
        .to_string()
        .trim_end_matches('/')
        .to_owned();
    let jwks_url = url
        .join("auth/v1/.well-known/jwks.json")
        .map_err(|_| ConfigError("SUPABASE_URL must be a valid HTTPS project URL"))?
        .to_string();

    Ok(Some(AuthConfig {
        issuer,
        jwks_url: Some(jwks_url),
        legacy_hs256_secret,
    }))
}

fn parse_bounded_setting(
    value: Option<String>,
    name: &'static str,
    default: u32,
    minimum: u32,
    maximum: u32,
) -> Result<u32, ConfigError> {
    let Some(value) = value else {
        return Ok(default);
    };

    let parsed = value.parse::<u32>().map_err(|_| ConfigError(name))?;
    if !(minimum..=maximum).contains(&parsed) {
        return Err(ConfigError(name));
    }

    Ok(parsed)
}

fn parse_database_url(value: &str) -> Result<PgConnectOptions, ConfigError> {
    let url = Url::parse(value)
        .map_err(|_| ConfigError("DATABASE_URL must be a valid PostgreSQL URL"))?;

    if !matches!(url.scheme(), "postgres" | "postgresql")
        || url.host_str().is_none()
        || url.username().is_empty()
        || !matches!(url.password(), Some(password) if !password.is_empty())
        || url.path().trim_matches('/').is_empty()
    {
        return Err(ConfigError(
            "DATABASE_URL must include a PostgreSQL host, database, user, and password",
        ));
    }

    let sslmode = url
        .query_pairs()
        .filter(|(key, _)| key == "sslmode")
        .map(|(_, value)| value.into_owned())
        .last();
    if !matches!(
        sslmode.as_deref(),
        Some("require" | "verify-ca" | "verify-full")
    ) {
        return Err(ConfigError(
            "DATABASE_URL must require TLS with sslmode=require, verify-ca, or verify-full",
        ));
    }

    PgConnectOptions::from_str(value)
        .map_err(|_| ConfigError("DATABASE_URL is not a valid SQLx PostgreSQL URL"))
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, ConfigError};

    fn config_for(values: &[(&str, &str)]) -> Result<AppConfig, ConfigError> {
        AppConfig::from_lookup(|name| {
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn defaults_allow_liveness_without_database_credentials() {
        let config = config_for(&[]).expect("defaults are valid");

        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 3000);
        assert!(config.database.is_none());
        assert!(config.auth.is_none());
    }

    #[test]
    fn accepts_a_tls_postgres_url_and_bounded_pool_settings() {
        let config = config_for(&[
            (
                "DATABASE_URL",
                "postgresql://minto_runtime:masked@db.example.test:5432/postgres?sslmode=require",
            ),
            ("DATABASE_MAX_CONNECTIONS", "7"),
            ("DATABASE_ACQUIRE_TIMEOUT_SECS", "9"),
        ])
        .expect("valid database settings");

        let database = config.database.expect("database is configured");
        assert_eq!(database.max_connections, 7);
        assert_eq!(database.acquire_timeout, std::time::Duration::from_secs(9));
    }

    #[test]
    fn rejects_database_urls_without_tls() {
        let error = config_for(&[(
            "DATABASE_URL",
            "postgresql://minto_runtime:masked@db.example.test:5432/postgres",
        )])
        .err()
        .expect("TLS must be explicit");

        assert_eq!(
            error.to_string(),
            "DATABASE_URL must require TLS with sslmode=require, verify-ca, or verify-full"
        );
        assert!(!error.to_string().contains("masked"));
    }

    #[test]
    fn rejects_non_postgres_urls_without_echoing_credentials() {
        let error = config_for(&[(
            "DATABASE_URL",
            "https://minto_runtime:masked@example.test/postgres",
        )])
        .err()
        .expect("only postgres URLs are supported");

        assert!(!error.to_string().contains("masked"));
    }

    #[test]
    fn rejects_invalid_ports_and_unsafe_pool_sizes() {
        assert!(config_for(&[("PORT", "0")]).is_err());
        assert!(config_for(&[("PORT", "not-a-port")]).is_err());
        assert!(config_for(&[("DATABASE_MAX_CONNECTIONS", "0")]).is_err());
        assert!(config_for(&[("DATABASE_MAX_CONNECTIONS", "21")]).is_err());
        assert!(config_for(&[("DATABASE_ACQUIRE_TIMEOUT_SECS", "31")]).is_err());
    }
}
