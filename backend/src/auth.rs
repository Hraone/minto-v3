use std::{sync::Arc, time::Duration};

use axum::{
    body::Body,
    extract::State,
    http::{Request, StatusCode, header::AUTHORIZATION},
    middleware::Next,
    response::{IntoResponse, Response},
};
use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{Jwk, JwkSet},
};
use serde_json::Value;
use tokio::{sync::RwLock, time::Instant};
use uuid::Uuid;

const JWKS_CACHE_TTL: Duration = Duration::from_secs(600);
const JWKS_FETCH_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub struct AuthenticatedUser {
    pub(crate) user_id: Uuid,
    pub(crate) claims: Value,
}

struct CachedKeys {
    fetched_at: Instant,
    set: JwkSet,
}

#[derive(Clone)]
pub(crate) struct Authenticator {
    issuer: Arc<str>,
    jwks_url: Option<Arc<str>>,
    legacy_hs256_secret: Option<Arc<str>>,
    client: reqwest::Client,
    keys: Arc<RwLock<Option<CachedKeys>>>,
}

impl Authenticator {
    pub(crate) fn new(
        issuer: String,
        jwks_url: Option<String>,
        legacy_hs256_secret: Option<String>,
    ) -> Self {
        let client = reqwest::Client::builder()
            .timeout(JWKS_FETCH_TIMEOUT)
            .build()
            .expect("static HTTP client configuration is valid");

        Self {
            issuer: Arc::from(issuer),
            jwks_url: jwks_url.map(Arc::from),
            legacy_hs256_secret: legacy_hs256_secret.map(Arc::from),
            client,
            keys: Arc::new(RwLock::new(None)),
        }
    }

    async fn signing_key(&self, kid: &str) -> Result<Jwk, AuthError> {
        if let Some(cached) = self.keys.read().await.as_ref()
            && cached.fetched_at.elapsed() < JWKS_CACHE_TTL
            && let Some(jwk) = cached.set.find(kid)
        {
            return Ok(jwk.clone());
        }

        let jwks_url = self.jwks_url.as_ref().ok_or(AuthError)?;
        let response = self
            .client
            .get(jwks_url.as_ref())
            .send()
            .await
            .map_err(|_| AuthError)?;
        if !response.status().is_success() {
            return Err(AuthError);
        }
        let set = response.json::<JwkSet>().await.map_err(|_| AuthError)?;
        let key = set.find(kid).cloned().ok_or(AuthError)?;
        *self.keys.write().await = Some(CachedKeys {
            fetched_at: Instant::now(),
            set,
        });
        Ok(key)
    }

    pub(crate) async fn verify(&self, token: &str) -> Result<AuthenticatedUser, AuthError> {
        let header = decode_header(token).map_err(|_| AuthError)?;
        let (key, algorithm) = match header.alg {
            Algorithm::HS256 => {
                let secret = self.legacy_hs256_secret.as_ref().ok_or(AuthError)?;
                (
                    DecodingKey::from_secret(secret.as_bytes()),
                    Algorithm::HS256,
                )
            }
            Algorithm::ES256 | Algorithm::RS256 => {
                let kid = header.kid.as_deref().ok_or(AuthError)?;
                let jwk = self.signing_key(kid).await?;
                (
                    DecodingKey::from_jwk(&jwk).map_err(|_| AuthError)?,
                    header.alg,
                )
            }
            _ => return Err(AuthError),
        };

        let mut validation = Validation::new(algorithm);
        validation.set_issuer(&[self.issuer.as_ref()]);
        validation.set_audience(&["authenticated"]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);

        let decoded = decode::<Value>(token, &key, &validation).map_err(|_| AuthError)?;
        if decoded.claims.get("role").and_then(Value::as_str) != Some("authenticated") {
            return Err(AuthError);
        }
        let subject = decoded
            .claims
            .get("sub")
            .and_then(Value::as_str)
            .ok_or(AuthError)?;
        let user_id = Uuid::parse_str(subject).map_err(|_| AuthError)?;

        Ok(AuthenticatedUser {
            user_id,
            claims: decoded.claims,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AuthError;

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        api_error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Authentication required",
        )
    }
}

fn api_error(status: StatusCode, code: &'static str, message: &'static str) -> Response {
    (
        status,
        axum::Json(serde_json::json!({
            "error": { "code": code, "message": message }
        })),
    )
        .into_response()
}

pub(crate) async fn require_authenticated(
    State(authenticator): State<Option<Authenticator>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let Some(authenticator) = authenticator else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication_unavailable",
            "Authentication is not configured",
        );
    };

    let token = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .filter(|value| !value.is_empty());

    let Some(token) = token else {
        return AuthError.into_response();
    };

    match authenticator.verify(token).await {
        Ok(user) => {
            request.extensions_mut().insert(user);
            next.run(request).await
        }
        Err(error) => error.into_response(),
    }
}

pub(crate) fn authentication_response(user: &AuthenticatedUser) -> serde_json::Value {
    serde_json::json!({ "user_id": user.user_id.to_string() })
}

#[cfg(test)]
mod tests {
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use serde::Serialize;

    use super::Authenticator;

    const ISSUER: &str = "https://minto-test.supabase.co/auth/v1";
    const USER_ID: &str = "550e8400-e29b-41d4-a716-446655440000";
    const SECRET: &[u8] = b"minto-test-only-secret-at-least-32-bytes";

    #[derive(Serialize)]
    struct TestClaims<'a> {
        aud: &'a str,
        exp: u64,
        iss: &'a str,
        role: &'a str,
        sub: &'a str,
    }

    fn token(issuer: &str, role: &str, subject: &str, exp: u64) -> String {
        let claims = TestClaims {
            aud: "authenticated",
            exp,
            iss: issuer,
            role,
            sub: subject,
        };
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(SECRET),
        )
        .expect("test token can be signed")
    }

    fn authenticator() -> Authenticator {
        Authenticator::new(
            ISSUER.to_owned(),
            None,
            Some(String::from_utf8(SECRET.to_vec()).expect("test secret is UTF-8")),
        )
    }

    #[tokio::test]
    async fn accepts_a_valid_signed_authenticated_user_token() {
        let auth = authenticator();
        let verified = auth
            .verify(&token(ISSUER, "authenticated", USER_ID, 2_000_000_000))
            .await
            .expect("valid signed token");

        assert_eq!(verified.user_id.to_string(), USER_ID);
        assert_eq!(
            verified
                .claims
                .get("role")
                .and_then(serde_json::Value::as_str),
            Some("authenticated")
        );
    }

    #[tokio::test]
    async fn rejects_tokens_with_wrong_issuer_role_or_subject() {
        let auth = authenticator();

        assert!(
            auth.verify(&token(
                "https://wrong.supabase.co/auth/v1",
                "authenticated",
                USER_ID,
                2_000_000_000
            ))
            .await
            .is_err()
        );
        assert!(
            auth.verify(&token(ISSUER, "service_role", USER_ID, 2_000_000_000))
                .await
                .is_err()
        );
        assert!(
            auth.verify(&token(ISSUER, "authenticated", "not-a-uuid", 2_000_000_000))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn rejects_expired_tokens() {
        assert!(
            authenticator()
                .verify(&token(ISSUER, "authenticated", USER_ID, 1))
                .await
                .is_err()
        );
    }
}
