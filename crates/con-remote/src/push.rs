//! Web Push delivery for short-lived, privacy-preserving terminal notices.
use std::{
    fs::{self, File},
    io::{self, Read, Write as _},
    path::Path,
    time::Duration,
};

use reqwest::{Client, StatusCode, redirect::Policy};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;
use webpush::{Client as PushClient, Subscription, Urgency, VapidKey};

const TTL: Duration = Duration::from_mins(2);
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    Attention,
    Finished,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum PushSubscription {
    Web {
        application_server_key: String,
        endpoint: Subscription,
    },
    Native {
        ticket: String,
    },
}

impl PushSubscription {
    pub(crate) fn matches_host(&self, key: &str) -> bool {
        match self {
            Self::Web {
                application_server_key,
                ..
            } => application_server_key == key,
            Self::Native { .. } => true,
        }
    }

    pub(crate) fn valid(self) -> Option<Self> {
        match self {
            Self::Web {
                endpoint,
                application_server_key,
            } => Self::validate(endpoint, &application_server_key),
            Self::Native { ticket } => Self::native(ticket),
        }
    }

    pub(crate) fn native(ticket: String) -> Option<Self> {
        ((120..=750).contains(&ticket.len())
            && ticket
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        .then_some(Self::Native { ticket })
    }

    pub fn validate(endpoint: Subscription, application_server_key: &str) -> Option<Self> {
        if !approved_endpoint(&endpoint.endpoint) {
            return None;
        }
        endpoint.validate().ok()?;
        Some(Self::Web {
            endpoint,
            application_server_key: application_server_key.into(),
        })
    }
}

// Browser subscriptions carry a caller-supplied URL. Limit outbound requests
// to known provider origins and reject redirects in the transport.
fn approved_endpoint(endpoint: &str) -> bool {
    if endpoint.len() > 2048 {
        return false;
    }
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };
    if url.scheme() != "https"
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.path() == "/"
    {
        return false;
    }
    url.host_str().is_some_and(|host| {
        host == "fcm.googleapis.com"
            || host == "updates.push.services.mozilla.com"
            || host.ends_with(".push.apple.com")
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    Accepted,
    Expired,
    Failed,
}

#[derive(Clone)]
pub struct PushSender {
    protocol: PushClient,
    http: Client,
}

impl PushSender {
    pub fn new(key: VapidKey, contact: &str) -> Option<Self> {
        let protocol = PushClient::new(key, contact)
            .ok()?
            .with_ttl(TTL)
            .with_urgency(Urgency::Normal);
        let http = Client::builder()
            .redirect(Policy::none())
            .timeout(DELIVERY_TIMEOUT)
            .build()
            .ok()?;
        Some(Self { protocol, http })
    }

    /// Initialize the host identity once, without replacing an existing key.
    pub fn load_or_create(path: &Path, contact: &str) -> io::Result<Self> {
        fn load(file: File) -> io::Result<VapidKey> {
            let mut encoded = String::new();
            file.take(65).read_to_string(&mut encoded)?;
            if encoded.len() > 64 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Oversized push key",
                ));
            }
            encoded
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid push key"))
        }

        let key = match File::open(path) {
            Ok(file) => load(file)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let parent = path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "Missing key directory")
                    })?;
                fs::create_dir_all(parent)?;
                let key = VapidKey::generate();
                let mut staged = tempfile::NamedTempFile::new_in(parent)?;
                staged.write_all(key.to_base64().as_bytes())?;
                staged.as_file().sync_all()?;
                match staged.persist_noclobber(path) {
                    Ok(_) => key,
                    Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                        load(File::open(path)?)?
                    }
                    Err(error) => return Err(error.error),
                }
            }
            Err(error) => return Err(error),
        };
        Self::new(key, contact).ok_or_else(|| io::Error::other("Could not initialize Web Push"))
    }

    pub fn public_key(&self) -> &str {
        self.protocol.public_key()
    }

    fn request(
        &self,
        subscription: &PushSubscription,
        surface: Uuid,
        kind: NoticeKind,
    ) -> Option<reqwest::Request> {
        let endpoint = match subscription {
            PushSubscription::Native { ticket } => {
                return self
                    .http
                    .post("https://con-push.nowledge.co/v1/notify")
                    .json(&serde_json::json!({"ticket":ticket,"kind":kind,"surface":surface}))
                    .build()
                    .ok();
            }
            PushSubscription::Web { endpoint, .. } => endpoint,
        };
        let payload = serde_json::json!({ "surface": surface, "kind": kind });
        // A terminal's newer state replaces an undelivered notice for that
        // same terminal, while separate terminals retain independent notices.
        let request = self
            .protocol
            .clone()
            .with_topic(surface.simple().to_string())
            .request(endpoint, &serde_json::to_vec(&payload).ok()?)
            .ok()?;
        request.try_into().ok()
    }

    pub async fn send(
        &self,
        subscription: &PushSubscription,
        surface: Uuid,
        kind: NoticeKind,
    ) -> Delivery {
        let Some(request) = self.request(subscription, surface, kind) else {
            return Delivery::Failed;
        };
        match self.http.execute(request).await {
            Ok(response) if response.status().is_success() => Delivery::Accepted,
            Ok(response)
                if matches!(response.status(), StatusCode::GONE | StatusCode::NOT_FOUND) =>
            {
                Delivery::Expired
            }
            // The provider endpoint and response body may contain secrets.
            _ => Delivery::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use webpush::UserAgent;

    #[test]
    fn host_identity_survives_restarts_and_a_malformed_key_is_preserved() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("keys/web-push");
        let load = || PushSender::load_or_create(&path, "https://con.nowledge.co");
        assert_eq!(load().unwrap().public_key(), load().unwrap().public_key());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        fs::write(&path, "damaged key").unwrap();
        assert_eq!(load().err().unwrap().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(path).unwrap(), "damaged key");
    }

    #[test]
    fn notifications_cannot_redirect_to_a_user_supplied_host() {
        for endpoint in [
            "http://fcm.googleapis.com/fcm/send/fixture",
            "https://127.0.0.1/status",
            "https://fcm.googleapis.com.evil.example/fcm/send/fixture",
            "https://web.push.apple.com.evil.example/fixture",
            "https://alias@updates.push.services.mozilla.com/wpush/v2/fixture",
            "https://fcm.googleapis.com:8443/fcm/send/fixture",
            "https://fcm.googleapis.com/fcm/send/fixture#secret",
        ] {
            assert!(!approved_endpoint(endpoint));
        }
        for endpoint in [
            "https://fcm.googleapis.com/fcm/send/fixture",
            "https://updates.push.services.mozilla.com/wpush/v2/fixture",
            "https://web.push.apple.com/fixture",
        ] {
            assert!(approved_endpoint(endpoint));
        }
    }

    #[test]
    fn request_is_encrypted_for_the_browser_and_has_a_short_lifetime() {
        let agent = UserAgent::generate();
        let sender = PushSender::new(VapidKey::generate(), "https://con.nowledge.co").unwrap();
        let subscription = PushSubscription::validate(
            agent.subscription("https://fcm.googleapis.com/fcm/send/fixture"),
            sender.public_key(),
        )
        .unwrap();
        let public = URL_SAFE_NO_PAD.decode(sender.public_key()).unwrap();
        assert_eq!((public.len(), public[0]), (65, 4));
        let surface = Uuid::new_v4();
        let request = sender
            .request(&subscription, surface, NoticeKind::Attention)
            .unwrap();
        assert_eq!(request.method(), reqwest::Method::POST);
        assert_eq!(request.headers()["content-encoding"], "aes128gcm");
        assert_eq!(request.headers()["ttl"], "120");
        assert_eq!(request.headers()["topic"], surface.simple().to_string());
        assert!(
            request.headers()["authorization"]
                .to_str()
                .unwrap()
                .starts_with("vapid ")
        );
        let encrypted = request.body().unwrap().as_bytes().unwrap();
        // RFC 8188 record header followed by an uncompressed P-256 point.
        assert_eq!((encrypted[20], encrypted[21]), (65, 4));
        let plain = agent.decrypt(encrypted).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&plain).unwrap(),
            serde_json::json!({ "surface": surface, "kind": "attention" })
        );
    }
}
