use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use con_remote::{
    Capability, DeviceId, Principal, Scope,
    cloudflare::AccessVerifier,
    http::{RemoteOrigin, SurfaceInput, SurfaceWriteError},
    input::Input,
};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use uuid::Uuid;

const ORIGIN: &str = "https://con.example";

struct RecordingTerminal(Arc<Mutex<Vec<Input>>>);

impl SurfaceInput for RecordingTerminal {
    fn apply(&mut self, input: Input) -> Result<(), SurfaceWriteError> {
        self.0.lock().unwrap().push(input);
        Ok(())
    }
}

#[tokio::test]
async fn signed_access_pairing_input_retries_and_revocation_over_loopback() {
    let fixture: Value = serde_json::from_str(include_str!("../src/fixtures/access.json")).unwrap();
    let verifier = AccessVerifier::new("con-fixture", "con-test").unwrap();
    let origin = RemoteOrigin::new(ORIGIN, verifier, Duration::from_mins(10)).unwrap();
    let keys = serde_json::to_vec(&fixture["keys"]).unwrap();
    origin.replace_access_keys(keys.clone(), Instant::now() + Duration::from_mins(1));
    let received = Arc::new(Mutex::new(Vec::new()));
    let surface = origin.register_surface(RecordingTerminal(received.clone()));
    let other = origin.register_surface(RecordingTerminal(received.clone()));
    let principal = Principal {
        issuer: "https://con-fixture.cloudflareaccess.com".into(),
        subject: "fixture-user".into(),
    };
    let code = origin
        .begin_pairing(
            principal.clone(),
            Scope::Surface(surface),
            Capability::Control,
        )
        .unwrap();

    let listener = RemoteOrigin::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    assert!(address.ip().is_loopback());
    let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(origin.clone().serve(listener, async move {
        let _ = shutdown.await;
    }));

    let client = Client::builder().no_proxy().build().unwrap();
    let post = |path: &str, assertion: &str, public_origin: &str| {
        client
            .post(format!("http://{address}{path}"))
            .header(header::ORIGIN, public_origin)
            .header(
                "cf-access-jwt-assertion",
                fixture[assertion].as_str().unwrap(),
            )
    };
    let pair = |assertion, public_origin| {
        post("/api/pair", assertion, public_origin).json(&json!({ "code": code.expose() }))
    };
    assert_eq!(
        pair("valid", "https://other.example")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        pair("wrong_audience", ORIGIN)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        pair("valid", ORIGIN)
            .header(
                "cf-access-jwt-assertion",
                fixture["valid"].as_str().unwrap()
            )
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED,
    );

    let paired = pair("valid", ORIGIN).send().await.unwrap();
    assert_eq!(paired.status(), StatusCode::OK);
    assert_eq!(paired.headers()[header::CACHE_CONTROL], "no-store");
    let set_cookie = paired.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(set_cookie.ends_with("; Secure; HttpOnly; SameSite=Strict; Path=/"));
    let cookie = set_cookie.split(';').next().unwrap().to_owned();
    let device: Value = paired.json().await.unwrap();
    let device = DeviceId::from_uuid(device["device_id"].as_str().unwrap().parse().unwrap());
    assert_eq!(
        pair("valid", ORIGIN).send().await.unwrap().status(),
        StatusCode::FORBIDDEN
    );

    let control = |id: Uuid| {
        post(&format!("/api/surfaces/{id}/control"), "valid", ORIGIN)
            .header(header::COOKIE, &cookie)
    };
    assert_eq!(
        control(other).send().await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        control(surface)
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let lease: Value = control(surface)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let input = |sequence| {
        post(&format!("/api/surfaces/{surface}/input"), "valid", ORIGIN)
            .header(header::COOKIE, &cookie)
            .json(&json!({ "lease_id": lease["lease_id"], "sequence": sequence, "input": { "kind": "key", "key": "Enter" } }))
    };
    let response = input("2").send().await.unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(response.json::<String>().await.unwrap(), "out_of_order");
    let (first, retry) = tokio::join!(input("1").send(), input("1").send());
    let mut statuses = Vec::new();
    for result in [first, retry] {
        statuses.push(
            result
                .unwrap()
                .error_for_status()
                .unwrap()
                .json::<String>()
                .await
                .unwrap(),
        );
    }
    statuses.sort();
    assert_eq!(statuses, ["applied", "duplicate"]);
    assert_eq!(received.lock().unwrap().len(), 1);

    origin.with_local_input(surface, || {});
    let response = input("2").send().await.unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(response.json::<String>().await.unwrap(), "lease_lost");
    assert!(origin.revoke(device));
    assert_eq!(
        input("1").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    origin.replace_access_keys(keys, Instant::now());
    assert_eq!(
        control(surface).send().await.unwrap().status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(received.lock().unwrap().len(), 1);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

struct RecordingOutput {
    journal: Mutex<con_terminal::remote_stream::Journal>,
    change: tokio::sync::watch::Sender<()>,
}

impl RecordingOutput {
    fn new() -> Self {
        Self {
            journal: Mutex::new(con_terminal::remote_stream::Journal::new(32)),
            change: tokio::sync::watch::Sender::new(()),
        }
    }

    fn append(&self, bytes: &[u8]) {
        self.journal.lock().unwrap().output(bytes);
        self.change.send_replace(());
    }
}

impl con_remote::http::SurfaceOutput for RecordingOutput {
    fn checkpoint(
        &self,
    ) -> Result<con_terminal::remote_stream::Record, con_remote::http::SurfaceReadError> {
        Ok(self.journal.lock().unwrap().checkpoint(vec![0x9a]).unwrap())
    }

    fn changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.change.subscribe()
    }

    fn replay_after(
        &self,
        sequence: u64,
        limit: usize,
    ) -> Option<Vec<con_terminal::remote_stream::Record>> {
        self.journal.lock().unwrap().replay_after(sequence, limit)
    }
}

async fn read_record(
    response: &mut reqwest::Response,
    buffered: &mut Vec<u8>,
) -> (u8, u64, Vec<u8>) {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if buffered.len() >= 16 {
                let len = u32::from_be_bytes(buffered[4..8].try_into().unwrap()) as usize;
                if buffered.len() >= 16 + len {
                    let frame = buffered.drain(..16 + len).collect::<Vec<_>>();
                    let sequence = u64::from_be_bytes(frame[8..16].try_into().unwrap());
                    return (frame[0], sequence, frame[16..].to_vec());
                }
            }
            buffered.extend(
                response
                    .chunk()
                    .await
                    .unwrap()
                    .expect("stream ended before record"),
            );
        }
    })
    .await
    .expect("record arrived promptly")
}

#[tokio::test]
async fn output_resumes_replays_and_resnapshots_without_a_control_grant() {
    let fixture: Value = serde_json::from_str(include_str!("../src/fixtures/access.json")).unwrap();
    let verifier = AccessVerifier::new("con-fixture", "con-test").unwrap();
    let origin = RemoteOrigin::new(ORIGIN, verifier, Duration::from_mins(10)).unwrap();
    origin.replace_access_keys(
        serde_json::to_vec(&fixture["keys"]).unwrap(),
        Instant::now() + Duration::from_mins(1),
    );
    let surface = origin.register_surface(RecordingTerminal(Arc::default()));
    let output = Arc::new(RecordingOutput::new());
    let epoch = origin.publish_output(surface, output.clone()).unwrap();
    let code = origin
        .begin_pairing(
            Principal {
                issuer: "https://con-fixture.cloudflareaccess.com".into(),
                subject: "fixture-user".into(),
            },
            Scope::Surface(surface),
            Capability::View,
        )
        .unwrap();

    let listener = RemoteOrigin::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(origin.clone().serve(listener, async move {
        let _ = shutdown.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    let post = |path: &str| {
        client
            .post(format!("http://{address}{path}"))
            .header(header::ORIGIN, ORIGIN)
            .header(
                "cf-access-jwt-assertion",
                fixture["valid"].as_str().unwrap(),
            )
    };
    let paired = post("/api/pair")
        .json(&json!({ "code": code.expose() }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let cookie = paired.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let device: Value = paired.json().await.unwrap();
    let device = DeviceId::from_uuid(device["device_id"].as_str().unwrap().parse().unwrap());
    let subscribe = |resume: Value| {
        post(&format!("/api/surfaces/{surface}/output"))
            .header(header::COOKIE, &cookie)
            .json(&json!({ "resume": resume }))
    };
    let cursor = |sequence: &str| json!({ "epoch": epoch, "sequence": sequence });

    let mut first = subscribe(Value::Null)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(first.headers()["con-terminal-epoch"], epoch.to_string());
    assert_eq!(first.headers()[header::CACHE_CONTROL], "no-store");
    let mut buffer = Vec::new();
    assert_eq!(
        read_record(&mut first, &mut buffer).await,
        (1, 1, vec![0x9a])
    );
    output.append(b"A");
    assert_eq!(
        read_record(&mut first, &mut buffer).await,
        (2, 2, b"A".to_vec())
    );
    drop(first);

    output.append(b"B");
    let mut resumed = subscribe(cursor("2"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        read_record(&mut resumed, &mut buffer).await,
        (2, 3, b"B".to_vec())
    );
    drop(resumed);

    // Evict the prior cursor while the device is disconnected.
    output.append(b"C");
    output.append(b"D");
    let mut recovered = subscribe(cursor("3"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        read_record(&mut recovered, &mut buffer).await,
        (1, 5, vec![0x9a])
    );
    let new_epoch = origin
        .publish_output(surface, Arc::new(RecordingOutput::new()))
        .unwrap();
    assert_ne!(new_epoch, epoch);
    assert!(
        tokio::time::timeout(Duration::from_secs(3), recovered.chunk())
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );

    let mut reattached = subscribe(cursor("5"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        reattached.headers()["con-terminal-epoch"],
        new_epoch.to_string()
    );
    assert_eq!(
        read_record(&mut reattached, &mut buffer).await,
        (1, 1, vec![0x9a])
    );
    let control = post(&format!("/api/surfaces/{surface}/control"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(control.status(), StatusCode::FORBIDDEN);

    assert!(origin.revoke(device));
    assert!(
        tokio::time::timeout(Duration::from_secs(3), reattached.chunk())
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );
    assert_eq!(
        subscribe(Value::Null).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
