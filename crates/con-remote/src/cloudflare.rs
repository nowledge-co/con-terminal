//! Verification of the Cloudflare Access assertion supplied to the origin.
//! Fetch the keys only from the configured team URL returned by jwks_url.
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::Deserialize;

use crate::Principal;

const MAX_TOKEN_BYTES: usize = 16 * 1024;
const MAX_KEY_SET_BYTES: usize = 64 * 1024;

pub struct AccessVerifier {
    issuer: String,
    validation: Validation,
}

#[derive(Clone, Deserialize)]
struct Claims {
    sub: String,
    exp: u64,
}

pub struct VerifiedAssertion {
    pub principal: Principal,
    /// An existing connection cannot outlive this Access assertion.
    pub expires_unix_seconds: u64,
}

impl AccessVerifier {
    pub fn new(team: &str, audience: &str) -> Option<Self> {
        if team.is_empty()
            || team.len() > 63
            || team.starts_with('-')
            || team.ends_with('-')
            || !team
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || audience.is_empty()
            || audience.len() > 128
        {
            return None;
        }

        let issuer = format!("https://{team}.cloudflareaccess.com");
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[audience]);
        validation.set_issuer(&[&issuer]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.validate_nbf = true;
        validation.leeway = 0;
        Some(Self { issuer, validation })
    }

    pub fn jwks_url(&self) -> String {
        format!("{}/cdn-cgi/access/certs", self.issuer)
    }

    /// Pass only the cached key set fetched from jwks_url with a bounded body
    /// and redirects disabled. Never fetch a URL found in a token header.
    /// The caller is responsible for the key cache lifetime and refresh.
    pub fn verify(&self, assertion: &str, trusted_key_set: &[u8]) -> Option<VerifiedAssertion> {
        if assertion.len() > MAX_TOKEN_BYTES || trusted_key_set.len() > MAX_KEY_SET_BYTES {
            return None;
        }
        let header = decode_header(assertion).ok()?;
        if header.alg != Algorithm::RS256 {
            return None;
        }
        let kid = header.kid.as_deref().filter(|kid| !kid.is_empty())?;
        let keys: JwkSet = serde_json::from_slice(trusted_key_set).ok()?;
        let mut candidates = keys
            .keys
            .iter()
            .filter(|key| key.common.key_id.as_deref() == Some(kid));
        let key = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        let key = DecodingKey::from_jwk(key).ok()?;
        let verified = decode::<Claims>(assertion, &key, &self.validation).ok()?;
        if verified.claims.sub.is_empty() {
            return None;
        }
        Some(VerifiedAssertion {
            principal: Principal {
                issuer: self.issuer.clone(),
                subject: verified.claims.sub,
            },
            expires_unix_seconds: verified.claims.exp,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn validates_signature_identity_audience_and_lifetime() {
        let fixture: Value = serde_json::from_str(include_str!("fixtures/access.json")).unwrap();
        let keys = serde_json::to_vec(&fixture["keys"]).unwrap();
        let verifier = AccessVerifier::new("con-fixture", "con-test").unwrap();
        assert_eq!(
            verifier.jwks_url(),
            "https://con-fixture.cloudflareaccess.com/cdn-cgi/access/certs"
        );
        let valid = fixture["valid"].as_str().unwrap();
        let verified = verifier.verify(valid, &keys).unwrap();
        assert_eq!(verified.principal.subject, "fixture-user");
        for name in [
            "expired",
            "future",
            "wrong_audience",
            "wrong_issuer",
            "wrong_key_id",
            "wrong_signature",
        ] {
            assert!(
                verifier
                    .verify(fixture[name].as_str().unwrap(), &keys)
                    .is_none(),
                "{name}"
            );
        }
        assert!(AccessVerifier::new("evil.example/@", "con-test").is_none());
    }
}
