use axum::extract::{FromRequestParts, Request};
use axum::http::{Method, request::Parts};
use axum::middleware::Next;
use axum::response::Response;
use tower_sessions::Session;

use crate::domain::access::Actor;
use crate::domain::{AccountStatus, Role};
use crate::errors::{AppError, AppResult};
use crate::models::User;
use crate::repositories::users;
use crate::state::AppState;

pub mod password {
    use argon2::Argon2;
    use argon2::password_hash::{PasswordHasher, PasswordVerifier};

    pub fn hash(plain: &str) -> Result<String, String> {
        Argon2::default()
            .hash_password(plain.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| e.to_string())
    }

    pub fn verify(plain: &str, stored: &str) -> bool {
        match stored.parse::<argon2::password_hash::phc::PasswordHash>() {
            Ok(parsed) => Argon2::default()
                .verify_password(plain.as_bytes(), &parsed)
                .is_ok(),
            Err(_) => false,
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn roundtrip() {
            let h = super::hash("secret-pass").unwrap();
            assert!(h.starts_with("$argon2id$"));
            assert!(super::verify("secret-pass", &h));
            assert!(!super::verify("wrong", &h));
            assert!(!super::verify("x", "garbage"));
        }
    }
}

pub fn random_hex(bytes: usize) -> String {
    (0..bytes)
        .map(|_| format!("{:02x}", rand::random::<u8>()))
        .collect()
}

const USER_KEY: &str = "user_id";
const CSRF_KEY: &str = "csrf_token";
const FLASH_KEY: &str = "flash";

pub async fn login_session(session: &Session, user_id: i64) -> AppResult<()> {
    session.cycle_id().await?;
    session.remove::<String>(CSRF_KEY).await?;
    session.insert(USER_KEY, user_id).await?;
    Ok(())
}

pub mod flash {
    use super::*;

    #[derive(serde::Serialize, serde::Deserialize, Clone)]
    pub struct Flash {
        pub kind: String,
        pub message: String,
    }

    pub async fn push(session: &Session, kind: &str, message: impl Into<String>) -> AppResult<()> {
        let mut all: Vec<Flash> = session.get(FLASH_KEY).await?.unwrap_or_default();
        all.push(Flash {
            kind: kind.into(),
            message: message.into(),
        });
        session.insert(FLASH_KEY, all).await?;
        Ok(())
    }

    pub async fn take(session: &Session) -> AppResult<Vec<Flash>> {
        Ok(session.remove(FLASH_KEY).await?.unwrap_or_default())
    }
}

pub mod csrf {
    use super::*;

    /// Session-bound token, created on first use.
    pub async fn token(session: &Session) -> AppResult<String> {
        if let Some(t) = session.get::<String>(CSRF_KEY).await? {
            return Ok(t);
        }
        let t = random_hex(32);
        session.insert(CSRF_KEY, &t).await?;
        Ok(t)
    }

    fn constant_eq(a: &str, b: &str) -> bool {
        a.len() == b.len()
            && a.bytes()
                .zip(b.bytes())
                .fold(0u8, |acc, (x, y)| acc | (x ^ y))
                == 0
    }

    /// Verifies the token on every state-changing request. The token may come from the
    /// `X-CSRF-Token` header, a `csrf_token` query parameter (used by multipart forms, whose
    /// bodies are not buffered) or a `csrf_token` field of a urlencoded body.
    pub async fn guard(session: Session, req: Request, next: Next) -> Result<Response, AppError> {
        if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
            return Ok(next.run(req).await);
        }
        let expected: String = session.get(CSRF_KEY).await?.ok_or(AppError::Csrf)?;
        let (parts, body) = req.into_parts();
        let mut provided: Option<String> = parts
            .headers
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        if provided.is_none() {
            provided = parts.uri.query().and_then(|q| {
                serde_urlencoded::from_str::<Vec<(String, String)>>(q)
                    .ok()?
                    .into_iter()
                    .find(|(k, _)| k == "csrf_token")
                    .map(|(_, v)| v)
            });
        }
        let is_form = parts
            .headers
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/x-www-form-urlencoded"));
        let body = if is_form {
            let bytes = axum::body::to_bytes(body, 1024 * 1024)
                .await
                .map_err(|_| AppError::Csrf)?;
            if provided.is_none() {
                provided = serde_urlencoded::from_bytes::<Vec<(String, String)>>(&bytes)
                    .ok()
                    .and_then(|v| {
                        v.into_iter()
                            .find(|(k, _)| k == "csrf_token")
                            .map(|(_, v)| v)
                    });
            }
            axum::body::Body::from(bytes)
        } else {
            body
        };
        match provided {
            Some(p) if constant_eq(&p, &expected) => {
                Ok(next.run(Request::from_parts(parts, body)).await)
            }
            _ => Err(AppError::Csrf),
        }
    }
}

/// The logged-in, active user. Rejects with a redirect to /login otherwise.
pub struct CurrentUser(pub User);

impl CurrentUser {
    pub fn actor(&self) -> Actor {
        Actor {
            user_id: self.0.id,
            role: self.0.role,
        }
    }

    pub fn require(&self, roles: &[Role]) -> AppResult<()> {
        if roles.contains(&self.0.role) {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let session = Session::from_request_parts(parts, state)
            .await
            .map_err(|(_, m)| AppError::internal(m))?;
        let id: i64 = session
            .get(USER_KEY)
            .await?
            .ok_or(AppError::Unauthenticated)?;
        match users::find_by_id(&state.pool, id).await? {
            Some(u) if u.is_active && u.approval_status == AccountStatus::Approved => {
                Ok(CurrentUser(u))
            }
            _ => {
                session.flush().await?;
                Err(AppError::Unauthenticated)
            }
        }
    }
}

impl axum::extract::OptionalFromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Option<Self>, Self::Rejection> {
        match <CurrentUser as FromRequestParts<AppState>>::from_request_parts(parts, state).await {
            Ok(u) => Ok(Some(u)),
            Err(AppError::Unauthenticated) => Ok(None),
            Err(e) => Err(e),
        }
    }
}
