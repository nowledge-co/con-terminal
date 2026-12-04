use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use jsonwebtoken::{
    DecodingKey,
    jwk::{AlgorithmParameters, JwkSet, KeyAlgorithm, PublicKeyUse},
};
use reqwest::{Client, redirect::Policy};

use super::{AccessVerifier, VerifiedAssertion};

const MAX_KEY_SET_BYTES: usize = 64 * 1024;
const MAX_KEYS: usize = 32;
const FRESH_FOR: Duration = Duration::from_secs(300);
const EXPIRE_AFTER: Duration = Duration::from_secs(1800);
const RETRY_AFTER: Duration = Duration::from_secs(15);
const FETCH_TIMEOUT: Duration = Duration::from_secs(4);

type KeySet = HashMap<String, DecodingKey>;

#[derive(Debug)]
pub(crate) enum KeyError {
    InvalidAssertion,
    Unavailable,
}

struct CachedKeys {
    keys: KeySet,
    fresh_until: Instant,
    expires: Instant,
}

#[derive(Default)]
struct State {
    cached: Option<CachedKeys>,
    next_attempt: Option<Instant>,
    fixed: bool,
}

pub(crate) struct AccessKeyCache {
    verifier: AccessVerifier,
    client: Client,
    url: String,
    state: Mutex<State>,
    refresh: tokio::sync::Mutex<()>,
}

impl AccessKeyCache {
    pub(crate) fn new(verifier: AccessVerifier) -> Result<Self, reqwest::Error> {
        Ok(Self {
            url: verifier.jwks_url(),
            verifier,
            client: key_client().https_only(true).build()?,
            state: Mutex::new(State::default()),
            refresh: tokio::sync::Mutex::new(()),
        })
    }

    pub(crate) fn set_fixed(&self, bytes: &[u8], expires: Instant) {
        let cached = decode_key_set(bytes).map(|keys| CachedKeys {
            keys,
            fresh_until: expires,
            expires,
        });
        let mut state = self.state.lock().expect("Access key cache");
        state.cached = cached;
        state.fixed = true;
    }

    pub(crate) async fn authenticate(
        &self,
        assertion: &str,
    ) -> Result<(VerifiedAssertion, Instant), KeyError> {
        let kid = AccessVerifier::key_id(assertion).ok_or(KeyError::InvalidAssertion)?;
        self.refresh_if_needed(&kid).await;
        let now = Instant::now();
        let (key, expires) = {
            let state = self.state.lock().expect("Access key cache");
            let cached = state
                .cached
                .as_ref()
                .filter(|cached| cached.expires > now)
                .ok_or(KeyError::Unavailable)?;
            let key = cached.keys.get(&kid).ok_or(KeyError::InvalidAssertion)?;
            (key.clone(), cached.expires)
        };
        self.verifier
            .verify(assertion, &key)
            .map(|verified| (verified, expires))
            .ok_or(KeyError::InvalidAssertion)
    }

    fn needs_refresh(&self, kid: &str, now: Instant) -> bool {
        let state = self.state.lock().expect("Access key cache");
        !state.fixed
            && state
                .cached
                .as_ref()
                .is_none_or(|cached| now >= cached.fresh_until || !cached.keys.contains_key(kid))
    }

    async fn refresh_if_needed(&self, kid: &str) {
        if !self.needs_refresh(kid, Instant::now()) {
            return;
        }
        // Cold or unknown-key requests join the outstanding refresh. Requests
        // with a current cached key do not need this lock.
        let _refresh = self.refresh.lock().await;
        let now = Instant::now();
        if !self.needs_refresh(kid, now) {
            return;
        }
        {
            let mut state = self.state.lock().expect("Access key cache");
            if state.next_attempt.is_some_and(|retry| now < retry) {
                return;
            }
            // Throttle attempts even if the fetch times out or is cancelled.
            state.next_attempt = Some(now + RETRY_AFTER);
        }
        if let Some(keys) = fetch_keys(&self.client, &self.url).await {
            self.install(keys, Instant::now());
        }
    }

    fn install(&self, keys: KeySet, now: Instant) {
        let mut state = self.state.lock().expect("Access key cache");
        if !state.fixed {
            state.cached = Some(CachedKeys {
                keys,
                fresh_until: now + FRESH_FOR,
                expires: now + EXPIRE_AFTER,
            });
        }
    }
}

fn key_client() -> reqwest::ClientBuilder {
    Client::builder()
        .redirect(Policy::none())
        .timeout(FETCH_TIMEOUT)
}

async fn fetch_keys(client: &Client, url: &str) -> Option<KeySet> {
    let mut response = client.get(url).send().await.ok()?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|length| length > MAX_KEY_SET_BYTES as u64)
    {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_KEY_SET_BYTES - body.len() {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    decode_key_set(&body)
}

pub(super) fn decode_key_set(bytes: &[u8]) -> Option<KeySet> {
    if bytes.len() > MAX_KEY_SET_BYTES {
        return None;
    }
    let decoded: JwkSet = serde_json::from_slice(bytes).ok()?;
    if decoded.keys.len() > MAX_KEYS {
        return None;
    }
    let mut keys = HashMap::new();
    for jwk in decoded.keys {
        if !matches!(jwk.algorithm, AlgorithmParameters::RSA(_))
            || jwk
                .common
                .key_algorithm
                .as_ref()
                .is_some_and(|alg| *alg != KeyAlgorithm::RS256)
            || jwk
                .common
                .public_key_use
                .as_ref()
                .is_some_and(|usage| *usage != PublicKeyUse::Signature)
        {
            continue;
        }
        let key = DecodingKey::from_jwk(&jwk).ok()?;
        let kid = jwk
            .common
            .key_id
            .filter(|kid| !kid.is_empty() && kid.len() <= 128)?;
        if keys.insert(kid, key).is_some() {
            return None;
        }
    }
    (!keys.is_empty()).then_some(keys)
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use axum::{
        Router,
        body::{Body, Bytes},
        http::{StatusCode, header},
        response::{IntoResponse, Response},
        routing::get,
    };
    use serde_json::Value;

    use super::*;

    #[tokio::test]
    async fn fetches_only_trusted_keys_and_coalesces_rotation_and_failures() {
        let fixture: Value = serde_json::from_str(include_str!("../fixtures/access.json")).unwrap();
        let rotated = fixture["wrong_key_id"].as_str().unwrap();
        let first = fixture["valid"].as_str().unwrap();
        let original_set = fixture["keys"].clone();
        let mut rotated_set = original_set.clone();
        rotated_set["keys"][0]["kid"] = "unknown".into();
        let first_set = serde_json::to_vec(&original_set).unwrap();
        let rotated_set = serde_json::to_vec(&rotated_set).unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let served = calls.clone();
        let app = Router::new()
            .route(
                "/keys",
                get(move || {
                    let served = served.clone();
                    let first_set = first_set.clone();
                    let rotated_set = rotated_set.clone();
                    async move {
                        match served.fetch_add(1, Ordering::SeqCst) {
                            0 => first_set.into_response(),
                            1 => rotated_set.into_response(),
                            _ => StatusCode::BAD_GATEWAY.into_response(),
                        }
                    }
                }),
            )
            .route(
                "/redirect",
                get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/keys")]) }),
            )
            .route(
                "/oversize",
                get(|| async {
                    Response::new(Body::from_stream(futures::stream::iter([
                        Ok::<_, std::convert::Infallible>(Bytes::from(vec![
                            b' ';
                            MAX_KEY_SET_BYTES
                        ])),
                        Ok(Bytes::from_static(b" ")),
                    ])))
                }),
            );
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = shutdown.await;
                })
                .await
                .unwrap();
        });
        let mut cache =
            AccessKeyCache::new(AccessVerifier::new("con-fixture", "con-test").unwrap()).unwrap();
        cache.url = format!("http://{address}/keys");
        cache.client = key_client().no_proxy().build().unwrap();

        assert!(
            fetch_keys(&cache.client, &format!("http://{address}/redirect"))
                .await
                .is_none()
        );
        assert!(
            fetch_keys(&cache.client, &format!("http://{address}/oversize"))
                .await
                .is_none()
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let (left, right) = tokio::join!(cache.authenticate(first), cache.authenticate(first));
        assert!(left.is_ok() && right.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        assert!(matches!(
            cache.authenticate(rotated).await,
            Err(KeyError::InvalidAssertion)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        cache.state.lock().unwrap().next_attempt = None;
        let (left, right) = tokio::join!(cache.authenticate(rotated), cache.authenticate(rotated));
        assert!(left.is_ok() && right.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        {
            let mut state = cache.state.lock().unwrap();
            state.next_attempt = None;
            state.cached.as_mut().unwrap().fresh_until = Instant::now();
        }
        assert!(cache.authenticate(rotated).await.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        cache.state.lock().unwrap().cached.as_mut().unwrap().expires = Instant::now();
        assert!(matches!(
            cache.authenticate(rotated).await,
            Err(KeyError::Unavailable)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 3);

        stop.send(()).unwrap();
        server.await.unwrap();
    }
}
