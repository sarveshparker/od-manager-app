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
