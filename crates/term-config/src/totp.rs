//! One-time codes for two-step logins (RFC 6238: HMAC-SHA1, 30 seconds, 6 digits).
//!
//! The secret is the base32 text a service shows when you set up an authenticator. It lives in
//! the vault; this module only turns it into the code for a moment in time.

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;

/// The six-digit code for `secret` (base32, spaces and case ignored) at `unix_seconds`.
/// `None` when the secret is not valid base32.
pub fn code(secret: &str, unix_seconds: u64) -> Option<String> {
    let cleaned: String = secret
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let key = data_encoding::BASE32_NOPAD
        .decode(cleaned.as_bytes())
        .ok()?;
    if key.is_empty() {
        return None;
    }
    let counter = (unix_seconds / 30).to_be_bytes();
    let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(&key).ok()?;
    mac.update(&counter);
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    let word = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    Some(format!("{:06}", word % 1_000_000))
}

/// Whether a screen line looks like a request for a one-time code.
pub fn asks_for_code(line: &str) -> bool {
    let l = line.trim_end().to_lowercase();
    if !(l.ends_with(':') || l.ends_with("?") || l.ends_with('>')) {
        return false;
    }
    l.contains("verification code")
        || l.contains("one-time")
        || l.contains("otp")
        || l.contains("authenticator")
        || l.contains("two-factor")
        || l.contains("2fa")
        || l.contains("mfa code")
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 6238 appendix B: the secret is "12345678901234567890" (SHA-1), 8 digits there; the
    // last six digits are what a six-digit code shows.
    const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn matches_the_reference_values() {
        assert_eq!(code(SECRET, 59).as_deref(), Some("287082"));
        assert_eq!(code(SECRET, 1_111_111_109).as_deref(), Some("081804"));
        assert_eq!(code(SECRET, 1_234_567_890).as_deref(), Some("005924"));
    }

    #[test]
    fn spaces_and_case_in_the_secret_do_not_matter() {
        let spaced = "gezd gnbv gy3t qojq gezd gnbv gy3t qojq";
        assert_eq!(code(spaced, 59), code(SECRET, 59));
    }

    #[test]
    fn a_bad_secret_gives_nothing() {
        assert_eq!(code("not base32 !!", 59), None);
        assert_eq!(code("", 59), None);
    }

    #[test]
    fn prompts_are_told_apart() {
        assert!(asks_for_code("Verification code: "));
        assert!(asks_for_code("(user@host) Authenticator code:"));
        assert!(!asks_for_code("Last login: Mon Dec 21"));
        assert!(!asks_for_code("verification code sent to your phone"));
    }
}
