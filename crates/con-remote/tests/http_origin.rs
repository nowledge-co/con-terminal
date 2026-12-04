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
