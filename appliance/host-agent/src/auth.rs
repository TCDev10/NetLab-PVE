//! Authentication via `X-Netlab-Token` header matched against session token file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use tokio::sync::RwLock;

use crate::error::HostError;

pub const TOKEN_HEADER: &str = "x-netlab-token";
pub const DEFAULT_TOKEN_PATH: &str = "/run/netlab/session.token";

#[derive(Debug, Clone)]
pub struct AuthState {
    pub token_path: PathBuf,
    /// Cached token contents (reloaded when file mtime changes in production reads).
    cached: Arc<RwLock<Option<String>>>,
}

impl AuthState {
    pub fn new(token_path: impl Into<PathBuf>) -> Self {
        Self {
            token_path: token_path.into(),
            cached: Arc::new(RwLock::new(None)),
        }
    }

    pub fn load_from_file(path: &Path) -> Result<String, HostError> {
        let raw = std::fs::read_to_string(path).map_err(|_| HostError::Unauthorized)?;
        let token = raw.trim().to_string();
        if token.is_empty() {
            return Err(HostError::Unauthorized);
        }
        // Reject tokens with whitespace / control chars.
        if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(HostError::Unauthorized);
        }
        Ok(token)
    }

    pub async fn expected_token(&self) -> Result<String, HostError> {
        // Always re-read file so rotated tokens work without restart.
        match Self::load_from_file(&self.token_path) {
            Ok(t) => {
                *self.cached.write().await = Some(t.clone());
                Ok(t)
            }
            Err(e) => {
                if let Some(cached) = self.cached.read().await.clone() {
                    Ok(cached)
                } else {
                    Err(e)
                }
            }
        }
    }
}

pub async fn require_token(
    axum::extract::State(auth): axum::extract::State<AuthState>,
    req: Request,
    next: Next,
) -> Result<Response, HostError> {
    let provided = req
        .headers()
        .get(TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if provided.is_empty() {
        return Err(HostError::Unauthorized);
    }

    let expected = auth.expected_token().await?;
    if !constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
        return Err(HostError::Unauthorized);
    }

    Ok(next.run(req).await)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn loads_token_file() {
        let mut f = NamedTempFile::new().unwrap();
        use std::io::Write;
        writeln!(f, "abcDEF0123456789").unwrap();
        let t = AuthState::load_from_file(f.path()).unwrap();
        assert_eq!(t, "abcDEF0123456789");
    }
}
