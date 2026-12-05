//! Verification of the Cloudflare Access assertion supplied to the origin.
//! Fetch the keys only from the configured team URL returned by jwks_url.
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
mod keys;
pub(crate) use keys::{AccessKeyCache, KeyError};
use serde::Deserialize;

use crate::Principal;

const MAX_TOKEN_BYTES: usize = 16 * 1024;

pub struct AccessVerifier {
    issuer: String,
    validation: Validation,
}

#[derive(Clone, Deserialize)]
struct Claims {
    sub: String,
    exp: u64,
    email: Option<String>,
}

pub struct VerifiedAssertion {
    pub principal: Principal,
    pub(crate) email: Option<String>,
    /// An existing connection cannot outlive this Access assertion.
    pub expires_unix_seconds: u64,
}

impl AccessVerifier {
    pub fn new(team: &str, audience: &str) -> Option<Self> {
        let host = team.strip_prefix("https://").unwrap_or(team);
        let host = host.strip_suffix('/').unwrap_or(host);
        let team = host.strip_suffix(".cloudflareaccess.com").unwrap_or(team);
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

    pub(crate) fn grant_binding(&self, origin: &str) -> [u8; 32] {
        let mut audiences: Vec<_> = self.validation.aud.iter().flatten().collect();
        audiences.sort_unstable();
        let bytes = serde_json::to_string(&(origin, &self.issuer, audiences))
            .expect("Access identity serialization");
        crate::digest(&bytes)
    }

    pub fn jwks_url(&self) -> String {
        format!("{}/cdn-cgi/access/certs", self.issuer)
    }

    fn key_id(assertion: &str) -> Option<String> {
        if assertion.len() > MAX_TOKEN_BYTES {
            return None;
        }
        let header = decode_header(assertion).ok()?;
        if header.alg != Algorithm::RS256 {
            return None;
        }
        header.kid.filter(|kid| !kid.is_empty() && kid.len() <= 128)
    }

    fn verify(&self, assertion: &str, key: &DecodingKey) -> Option<VerifiedAssertion> {
        let verified = decode::<Claims>(assertion, key, &self.validation).ok()?;
        if verified.claims.sub.is_empty() {
            return None;
        }
        Some(VerifiedAssertion {
            principal: Principal {
                issuer: self.issuer.clone(),
                subject: verified.claims.sub,
            },
            email: verified.claims.email.filter(|email| {
                email.len() <= 254
                    && email.bytes().all(|byte| byte.is_ascii_graphic())
                    && email
                        .rsplit_once('@')
                        .is_some_and(|(user, domain)| !user.is_empty() && !domain.is_empty())
            }),
            expires_unix_seconds: verified.claims.exp,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn accepts_the_team_domain_from_the_dashboard() {
        let bare = AccessVerifier::new("my-team", "example-aud").unwrap();
        for team in [
            "my-team.cloudflareaccess.com",
            "https://my-team.cloudflareaccess.com/",
        ] {
            let from_dashboard = AccessVerifier::new(team, "example-aud").unwrap();
            assert_eq!(from_dashboard.issuer, bare.issuer);
        }
        for wrong in [
            "https://my-team.cloudflareaccess.com/path",
            "https://my-team",
            "my-team.cloudflareaccess.com.example.com",
            "http://my-team.cloudflareaccess.com",
        ] {
            assert!(AccessVerifier::new(wrong, "example-aud").is_none());
        }
    }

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
        let keys = keys::decode_key_set(&keys).unwrap();
        let verify = |token: &str| {
            let kid = AccessVerifier::key_id(token)?;
            verifier.verify(token, keys.get(&kid)?)
        };
        let verified = verify(valid).unwrap();
        assert_eq!(verified.principal.subject, "fixture-user");
        for name in [
            "expired",
            "future",
            "wrong_audience",
            "wrong_issuer",
            "wrong_key_id",
            "wrong_signature",
        ] {
            assert!(verify(fixture[name].as_str().unwrap()).is_none(), "{name}");
        }
        assert!(AccessVerifier::new("evil.example/@", "con-test").is_none());
    }
}
