//! Cryptographic primitives, byte-compatible with the Python application.
//!
//! Every format here is **frozen history**: the Python backend already wrote bcrypt hashes,
//! AES-256-GCM payloads, HS256 tokens and HMAC code digests, and the migration must keep
//! reading them (ADR-060). The compatibility vectors in `tests/compat_vectors.json` were
//! produced by the Python libraries themselves and are asserted by
//! `tests/compat_vectors.rs`.
//!
//! Nothing here reads the environment: the caller passes the secret or key, which keeps the
//! functions pure and unit-testable.

use aes_gcm::aead::array::{Array, typenum::U12};
use aes_gcm::aead::{Aead, Generate, KeyInit as AeadKeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE;
use hmac::{Hmac, KeyInit as HmacKeyInit, Mac};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;

/// AES-GCM nonce length in bytes (96 bits, matching `cryptography`'s `AESGCM`).
pub const NONCE_BYTES: usize = 12;
/// AES-256 key length in bytes.
pub const KEY_BYTES: usize = 32;
/// Length of the numeric verification code mailed to a user.
pub const VERIFICATION_CODE_LENGTH: usize = 6;

/// A failure in one of the cryptographic primitives.
#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("password hashing failed: {0}")]
    Bcrypt(String),
    #[error("unable to decrypt setting; verify SETTINGS_ENCRYPTION_KEY")]
    Decrypt,
    #[error("invalid encrypted setting payload")]
    InvalidPayload,
    #[error("invalid token")]
    InvalidToken,
    #[error("token encoding failed: {0}")]
    TokenEncoding(String),
    #[error("secure random number generation failed: {0}")]
    Random(String),
}

/// The claims a Kuytu access token carries.
///
/// `sub` is the user id **as a string** (RFC 7519 and PyJWT >= 2.10 both require it), `role` is
/// the cheap UI hint — authorization always re-reads the account from MySQL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub role: String,
    pub iat: i64,
    pub exp: i64,
}

/// Hash a password with bcrypt at the default cost (12), exactly like `bcrypt.gensalt()`.
pub fn hash_password(password: &str) -> Result<String, CryptoError> {
    bcrypt::hash(password, bcrypt::DEFAULT_COST).map_err(|err| CryptoError::Bcrypt(err.to_string()))
}

/// Verify a password against a stored bcrypt hash.
///
/// A malformed hash answers `Ok(false)` rather than an error: to a caller both mean "these
/// credentials do not authenticate", and the Python application behaves the same way.
pub fn verify_password(password: &str, hashed: &str) -> bool {
    bcrypt::verify(password, hashed).unwrap_or(false)
}

/// Encrypt a value with AES-256-GCM and a fresh 96-bit nonce.
///
/// The returned string is URL-safe base64 of `nonce || ciphertext || tag`, which is what
/// `app/core/secret_crypto.py::encrypt_secret` produces.
pub fn encrypt_secret(plaintext: &str, key: &[u8; KEY_BYTES]) -> Result<String, CryptoError> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::InvalidPayload)?;
    let nonce = Nonce::<U12>::generate();
    let ciphertext = cipher
        .encrypt(&nonce, plaintext.as_bytes())
        .map_err(|_| CryptoError::InvalidPayload)?;

    let mut packed = Vec::with_capacity(NONCE_BYTES + ciphertext.len());
    packed.extend_from_slice(nonce.as_slice());
    packed.extend_from_slice(&ciphertext);
    Ok(URL_SAFE.encode(packed))
}

/// Decrypt one `nonce || ciphertext || tag` payload produced by [`encrypt_secret`].
pub fn decrypt_secret(value: &str, key: &[u8; KEY_BYTES]) -> Result<String, CryptoError> {
    let packed = URL_SAFE.decode(value).map_err(|_| CryptoError::Decrypt)?;
    if packed.len() <= NONCE_BYTES {
        return Err(CryptoError::InvalidPayload);
    }
    let (nonce_bytes, ciphertext) = packed.split_at(NONCE_BYTES);
    let nonce: &Array<u8, U12> = nonce_bytes
        .try_into()
        .map_err(|_| CryptoError::InvalidPayload)?;

    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::InvalidPayload)?;
    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| CryptoError::Decrypt)?;
    String::from_utf8(plaintext).map_err(|_| CryptoError::Decrypt)
}

/// Build the JWT validation policy that mirrors PyJWT's defaults.
///
/// PyJWT verifies `exp` when present and does **not** require an audience or an issuer, and it
/// applies no clock leeway. The jsonwebtoken defaults differ on all three, so they are set
/// explicitly instead of relying on them.
fn jwt_validation() -> Validation {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 0;
    validation.validate_exp = true;
    validation.validate_aud = false;
    validation.required_spec_claims.clear();
    validation
}

/// Create a short-lived access token whose lifetime is expressed in minutes.
pub fn create_access_token(
    user_id: i64,
    role: &str,
    expires_minutes: i64,
    secret: &str,
) -> Result<String, CryptoError> {
    let issued_at = chrono::Utc::now().timestamp();
    create_access_token_at(user_id, role, issued_at, expires_minutes * 60, secret)
}

/// Create an access token with an explicit issue time and lifetime.
///
/// `issued_at` is Unix seconds; separating it from [`create_access_token`] keeps token
/// generation deterministic in tests without weakening the production path.
pub fn create_access_token_at(
    user_id: i64,
    role: &str,
    issued_at: i64,
    ttl_seconds: i64,
    secret: &str,
) -> Result<String, CryptoError> {
    let claims = Claims {
        sub: user_id.to_string(),
        role: role.to_owned(),
        iat: issued_at,
        exp: issued_at + ttl_seconds,
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|err| CryptoError::TokenEncoding(err.to_string()))
}

/// Decode and validate an access token.
pub fn decode_access_token(token: &str, secret: &str) -> Result<Claims, CryptoError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &jwt_validation(),
    )
    .map(|data| data.claims)
    .map_err(|_| CryptoError::InvalidToken)
}

/// Decode an access token, mapping every failure to `None`.
///
/// This is the shape the Python dependency uses: an invalid, expired or foreign token means
/// "no user", and the caller decides whether that is a 401 or an anonymous read.
pub fn try_decode_access_token(token: &str, secret: &str) -> Option<Claims> {
    decode_access_token(token, secret).ok()
}

/// Keyed digest of a verification code, bound to whatever issued it.
///
/// The code is never stored: Redis keeps this HMAC-SHA256 value, keyed with the server secret
/// and a binding value (the user id, or the pending registration id), so a Redis dump cannot be
/// replayed and a code issued for one account cannot verify another.
pub fn hash_verification_code(secret: &str, binding: &str, code: &str) -> String {
    let mut mac = new_hmac(secret);
    mac.update(format!("{binding}:{code}").as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// Constant-time comparison between a submitted code and a stored digest.
pub fn verification_code_matches(secret: &str, binding: &str, code: &str, digest: &str) -> bool {
    let Ok(provided) = hex::decode(digest) else {
        return false;
    };
    let mut mac = new_hmac(secret);
    mac.update(format!("{binding}:{code}").as_bytes());
    mac.verify_slice(&provided).is_ok()
}

fn new_hmac(secret: &str) -> Hmac<Sha256> {
    // HMAC accepts a key of any length, so the constructor cannot fail here.
    <Hmac<Sha256> as HmacKeyInit>::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts keys of any length")
}

/// A uniformly random numeric verification code (`000000`–`999999`).
///
/// Rejection sampling removes the modulo bias a plain `random % 1_000_000` would introduce; the
/// leading zeros are preserved, so the value is always exactly six digits.
pub fn generate_verification_code() -> Result<String, CryptoError> {
    const MODULUS: u32 = 1_000_000;
    const LIMIT: u32 = u32::MAX - (u32::MAX % MODULUS);
    loop {
        let mut buffer = [0u8; 4];
        fill_random(&mut buffer)?;
        let value = u32::from_le_bytes(buffer);
        if value < LIMIT {
            return Ok(format!("{:06}", value % MODULUS));
        }
    }
}

/// A cryptographically secure random token as a lowercase hex string.
///
/// `bytes` is the number of random bytes, so `generate_token(32)` yields 64 hex characters —
/// exactly `secrets.token_hex(32)` in the Python application.
pub fn generate_token(bytes: usize) -> Result<String, CryptoError> {
    let mut buffer = vec![0u8; bytes];
    fill_random(&mut buffer)?;
    Ok(hex::encode(buffer))
}

/// `sha256(value)` as lowercase hex.
///
/// This is the one digest the project stores in place of a secret (service keys, verification
/// codes), so it lives here rather than in a caller.
pub fn sha256_hex(value: &str) -> String {
    use sha2::Digest as _;

    hex::encode(Sha256::digest(value.as_bytes()))
}

/// A fresh service-key secret: `bytes` random bytes as URL-safe base64 without padding.
///
/// `generate_url_safe_secret(32)` yields 43 characters — the same shape as Python's
/// `secrets.token_urlsafe(32)` — so a key minted by this workspace looks exactly like one the
/// Python CLI minted (ADR-069). Only `sha256(secret)` is ever stored.
pub fn generate_url_safe_secret(bytes: usize) -> Result<String, CryptoError> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let mut buffer = vec![0u8; bytes];
    fill_random(&mut buffer)?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}

fn fill_random(buffer: &mut [u8]) -> Result<(), CryptoError> {
    getrandom::fill(buffer).map_err(|err| CryptoError::Random(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; KEY_BYTES] = [9u8; KEY_BYTES];
    const SECRET: &str = "unit-test-secret";

    #[test]
    fn passwords_round_trip() {
        let hash = hash_password("Correct-Horse-9!").expect("hash");
        assert!(hash.starts_with("$2b$12$"));
        assert!(verify_password("Correct-Horse-9!", &hash));
        assert!(!verify_password("wrong", &hash));
    }

    #[test]
    fn a_malformed_hash_is_not_a_match_instead_of_an_error() {
        assert!(!verify_password("anything", "not-a-bcrypt-hash"));
    }

    #[test]
    fn secrets_round_trip_through_aes_gcm() {
        let encrypted = encrypt_secret("integration-secret-value", &KEY).expect("encrypt");
        assert_ne!(encrypted, "integration-secret-value");
        assert_eq!(
            decrypt_secret(&encrypted, &KEY).expect("decrypt"),
            "integration-secret-value"
        );
    }

    #[test]
    fn every_encryption_uses_a_fresh_nonce() {
        let first = encrypt_secret("same", &KEY).expect("encrypt");
        let second = encrypt_secret("same", &KEY).expect("encrypt");
        assert_ne!(first, second, "identical secrets must not share ciphertext");
    }

    #[test]
    fn a_tampered_payload_does_not_decrypt() {
        let encrypted = encrypt_secret("value", &KEY).expect("encrypt");
        let mut raw = URL_SAFE.decode(&encrypted).expect("decode");
        let last = raw.len() - 1;
        raw[last] ^= 0xFF;
        let tampered = URL_SAFE.encode(raw);
        assert!(matches!(
            decrypt_secret(&tampered, &KEY),
            Err(CryptoError::Decrypt)
        ));
    }

    #[test]
    fn a_wrong_key_does_not_decrypt() {
        let encrypted = encrypt_secret("value", &KEY).expect("encrypt");
        let other = [1u8; KEY_BYTES];
        assert!(decrypt_secret(&encrypted, &other).is_err());
    }

    #[test]
    fn a_payload_shorter_than_a_nonce_is_rejected() {
        let payload = URL_SAFE.encode([0u8; NONCE_BYTES]);
        assert!(matches!(
            decrypt_secret(&payload, &KEY),
            Err(CryptoError::InvalidPayload)
        ));
    }

    #[test]
    fn access_tokens_round_trip() {
        // 2_000_000_000 is 2033-05-18, so this token is valid whenever the suite runs.
        let token =
            create_access_token_at(42, "admin", 2_000_000_000, 900, SECRET).expect("encode");
        let claims = decode_access_token(&token, SECRET).expect("decode");
        assert_eq!(claims.sub, "42");
        assert_eq!(claims.role, "admin");
        assert_eq!(claims.iat, 2_000_000_000);
        assert_eq!(claims.exp, 2_000_000_900);
    }

    #[test]
    fn an_expired_token_is_rejected() {
        let token = create_access_token_at(42, "reader", 1_000_000, 60, SECRET).expect("encode");
        assert!(matches!(
            decode_access_token(&token, SECRET),
            Err(CryptoError::InvalidToken)
        ));
    }

    #[test]
    fn a_token_signed_with_another_secret_is_rejected() {
        let token = create_access_token_at(42, "reader", 1_000_000, 900, SECRET).expect("encode");
        assert!(try_decode_access_token(&token, "another-secret").is_none());
    }

    #[test]
    fn a_garbage_token_is_none_rather_than_an_error_for_callers() {
        assert!(try_decode_access_token("not.a.jwt", SECRET).is_none());
    }

    #[test]
    fn verification_codes_match_only_their_binding() {
        let digest = hash_verification_code(SECRET, "42", "123456");
        assert!(verification_code_matches(SECRET, "42", "123456", &digest));
        assert!(!verification_code_matches(SECRET, "42", "123457", &digest));
        assert!(!verification_code_matches(SECRET, "43", "123456", &digest));
    }

    #[test]
    fn a_non_hex_digest_is_not_a_match() {
        assert!(!verification_code_matches(SECRET, "42", "123456", "zzzz"));
    }

    #[test]
    fn generated_codes_are_always_six_digits() {
        for _ in 0..200 {
            let code = generate_verification_code().expect("code");
            assert_eq!(code.len(), VERIFICATION_CODE_LENGTH);
            assert!(code.chars().all(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn generated_tokens_are_hex_of_the_requested_size() {
        let token = generate_token(32).expect("token");
        assert_eq!(token.len(), 64);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(token, generate_token(32).expect("token"));
    }
}
