//! Teacher password hashing for Activity packages (SHA-256 + salt).

use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

/// Format: `sha256:<salt_hex>:<hash_hex>`
pub fn hash_password(plain: &str) -> String {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let hash = digest_with_salt(plain.as_bytes(), &salt);
    format!("sha256:{}:{}", hex::encode(salt), hex::encode(hash))
}

pub fn verify_password(plain: &str, stored: &str) -> AppResult<bool> {
    let parts: Vec<&str> = stored.split(':').collect();
    if parts.len() != 3 || parts[0] != "sha256" {
        return Err(AppError::Message(
            "Formato hash password docente non valido".into(),
        ));
    }
    let salt = hex::decode(parts[1])
        .map_err(|e| AppError::Message(format!("salt password non valido: {e}")))?;
    let expected = hex::decode(parts[2])
        .map_err(|e| AppError::Message(format!("hash password non valido: {e}")))?;
    let got = digest_with_salt(plain.as_bytes(), &salt);
    Ok(expected.as_slice() == got.as_slice())
}

fn digest_with_salt(password: &[u8], salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(password);
    let out = hasher.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_password() {
        let h = hash_password("docente-segreto");
        assert!(verify_password("docente-segreto", &h).unwrap());
        assert!(!verify_password("wrong", &h).unwrap());
    }
}
