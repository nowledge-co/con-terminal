use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use con_remote::{
    Capability, DeviceId, Principal, Scope,
    cloudflare::AccessVerifier,
    http::{
        InvalidWorkspace, MobileEngineError, RemoteOrigin, SurfaceInput, SurfaceWriteError,
        WorkspaceLayout, WorkspacePane, WorkspaceSurface, WorkspaceTab, WorkspaceWindow,
    },
    input::Input,
};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use uuid::Uuid;

const ORIGIN: &str = "https://con.example";

struct RecordingTerminal(Arc<Mutex<Vec<Input>>>);

impl SurfaceInput for RecordingTerminal {
    fn apply(&mut self, input: Input) -> Result<(), SurfaceWriteError> {
        if matches!(&input, Input::Paste(text) if text.contains('\n')) {
            return Err(SurfaceWriteError::Rejected);
        }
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

    let old_epoch = origin
        .publish_controlled_output(
            surface,
            Arc::new(RecordingOutput::new()),
            RecordingTerminal(received.clone()),
        )
        .unwrap();
    assert!(!origin.register_view_as(surface));
    let epoch = origin
        .publish_controlled_output(
            surface,
            Arc::new(RecordingOutput::new()),
            RecordingTerminal(received.clone()),
        )
        .unwrap();
    assert_eq!(
        control(surface)
            .header("con-output-epoch", old_epoch.to_string())
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT,
    );
    let lease: Value = control(surface)
        .header("con-output-epoch", epoch.to_string())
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

    use futures::{SinkExt, StreamExt};
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };
    let mut request = format!("ws://{address}/api/surfaces/{surface}/stream")
        .into_client_request()
        .unwrap();
    let headers = request.headers_mut();
    headers.insert(header::ORIGIN, ORIGIN.parse().unwrap());
    headers.insert(header::COOKIE, cookie.parse().unwrap());
    headers.insert(
        "cf-access-jwt-assertion",
        fixture["valid"].as_str().unwrap().parse().unwrap(),
    );
    headers.insert("sec-websocket-protocol", "con-terminal-v1".parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    assert_eq!(
        socket.next().await.unwrap().unwrap().to_text().unwrap(),
        json!({"epoch": epoch, "input": true}).to_string()
    );
    assert!(matches!(
        socket.next().await.unwrap().unwrap(),
        Message::Binary(_)
    ));
    assert_eq!(
        socket.next().await.unwrap().unwrap().to_text().unwrap(),
        json!({"ready": "1"}).to_string()
    );
    for (sequence, text) in [("1", "duplicate"), ("2", "a"), ("3", "b")] {
        socket
            .send(Message::Text(
                json!({
                    "lease_id": lease["lease_id"],
                    "sequence": sequence,
                    "input": {"kind": "text", "text": text}
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
    }
    for (sequence, result) in [("1", "duplicate"), ("2", "applied"), ("3", "applied")] {
        let message = tokio::time::timeout(Duration::from_secs(3), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(message.to_text().unwrap()).unwrap(),
            json!({"input_ack": {"lease_id": lease["lease_id"], "sequence": sequence, "status": 200, "result": result}})
        );
    }
    assert_eq!(
        &received.lock().unwrap()[1..],
        [Input::Text("a".into()), Input::Text("b".into())]
    );
    socket.close(None).await.unwrap();

    let mut controls = origin.control_requests().unwrap();
    let pending = tokio::spawn(input("4").send());
    let operation = tokio::time::timeout(Duration::from_secs(3), controls.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(!pending.is_finished());
    origin.with_local_input(surface, || {});
    operation.apply();
    let response = pending.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(response.json::<String>().await.unwrap(), "lease_lost");
    let control_owner = tokio::spawn(async move {
        while let Some(operation) = controls.recv().await {
            operation.apply();
        }
    });
    let new_lease: Value = control(surface)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let paste = || {
        post(&format!("/api/surfaces/{surface}/input"), "valid", ORIGIN)
            .header(header::COOKIE, &cookie)
            .json(&json!({ "lease_id": new_lease["lease_id"], "sequence": "1", "input": { "kind": "paste", "text": "first\nsecond" } }))
    };
    assert_eq!(
        paste().send().await.unwrap().status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(paste().send().await.unwrap().status(), StatusCode::CONFLICT);
    assert!(origin.revoke(device).unwrap());
    assert_eq!(
        input("1").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    origin.replace_access_keys(keys, Instant::now());
    assert_eq!(
        control(surface).send().await.unwrap().status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(received.lock().unwrap().len(), 3);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    control_owner.abort();
}

struct RecordingOutput {
    viewport_only: bool,
    journal: Mutex<con_terminal::remote_stream::Journal>,
    change: tokio::sync::watch::Sender<()>,
}

impl RecordingOutput {
    fn new() -> Self {
        Self {
            viewport_only: false,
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
        let mut journal = self.journal.lock().unwrap();
        let record = if self.viewport_only {
            journal.viewport_checkpoint(vec![0x9a])
        } else {
            journal.checkpoint(vec![0x9a])
        };
        Ok(record.unwrap())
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
    use futures::StreamExt;
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{Error, Message, client::IntoClientRequest},
    };

    let fixture: Value = serde_json::from_str(include_str!("../src/fixtures/access.json")).unwrap();
    let verifier = AccessVerifier::new("con-fixture", "con-test").unwrap();
    let origin = RemoteOrigin::new(ORIGIN, verifier, Duration::from_mins(10)).unwrap();
    origin.replace_access_keys(
        serde_json::to_vec(&fixture["keys"]).unwrap(),
        Instant::now() + Duration::from_mins(1),
    );
    let surface = origin.register_view();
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
    origin.unpublish_output(surface);
    assert!(
        tokio::time::timeout(Duration::from_secs(3), recovered.chunk())
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );
    assert_eq!(
        subscribe(cursor("5")).send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    let replacement = Arc::new(RecordingOutput {
        viewport_only: true,
        ..RecordingOutput::new()
    });
    let new_epoch = origin.publish_output(surface, replacement.clone()).unwrap();
    assert_ne!(new_epoch, epoch);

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
        (4, 1, vec![0x9a])
    );
    let control = post(&format!("/api/surfaces/{surface}/control"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(control.status(), StatusCode::FORBIDDEN);

    let socket_request = |from: &'static str, sequence: u64| {
        let mut request = format!(
            "ws://{address}/api/surfaces/{surface}/stream?epoch={new_epoch}&sequence={sequence}&heartbeat=true"
        )
        .into_client_request()
        .unwrap();
        let headers = request.headers_mut();
        headers.insert(header::ORIGIN, from.parse().unwrap());
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        headers.insert(
            "cf-access-jwt-assertion",
            fixture["valid"].as_str().unwrap().parse().unwrap(),
        );
        headers.insert("sec-websocket-protocol", "con-terminal-v1".parse().unwrap());
        request
    };
    assert!(matches!(
        connect_async(socket_request("https://other.example", 1)).await,
        Err(Error::Http(response)) if response.status() == StatusCode::FORBIDDEN
    ));
    let (mut socket, accepted) = connect_async(socket_request(ORIGIN, 1)).await.unwrap();
    assert_eq!(
        accepted.headers()["sec-websocket-protocol"],
        "con-terminal-v1"
    );
    let message = |result: Option<Result<Message, Error>>| result.unwrap().unwrap();
    let hello = message(socket.next().await);
    assert_eq!(
        hello.to_text().unwrap(),
        json!({"epoch": new_epoch, "input": true, "heartbeat": true}).to_string()
    );
    let ready = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap();
    assert_eq!(
        message(ready).to_text().unwrap(),
        json!({"ready": "1"}).to_string()
    );
    replacement.append(b"live");
    let frame = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap();
    let Message::Binary(bytes) = message(frame) else {
        panic!("expected binary terminal record")
    };
    assert_eq!(bytes[0], 2);
    assert_eq!(u64::from_be_bytes(bytes[8..16].try_into().unwrap()), 2);
    assert_eq!(&bytes[16..], b"live");
    assert_eq!(
        read_record(&mut reattached, &mut buffer).await,
        (2, 2, b"live".to_vec())
    );

    // A desktop-side reset has no PTY output. Wake the existing socket to
    // retire its old cursor, then take a checkpoint within the same epoch.
    replacement.journal.lock().unwrap().invalidate();
    replacement.change.send_replace(());
    let closed = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap();
    assert!(matches!(message(closed), Message::Close(_)));

    let (mut socket, _) = connect_async(socket_request(ORIGIN, 2)).await.unwrap();
    let hello = message(socket.next().await);
    assert_eq!(
        hello.to_text().unwrap(),
        json!({"epoch": new_epoch, "input": true, "heartbeat": true}).to_string()
    );
    let Message::Binary(bytes) = message(socket.next().await) else {
        panic!("expected checkpoint after reset")
    };
    assert_eq!(bytes[0], 4);
    assert_eq!(u64::from_be_bytes(bytes[8..16].try_into().unwrap()), 3);
    assert_eq!(
        message(socket.next().await).to_text().unwrap(),
        json!({"ready": "3"}).to_string()
    );

    assert!(origin.revoke(device).unwrap());
    let closed = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap();
    assert!(matches!(message(closed), Message::Close(_)));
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

#[tokio::test]
async fn workspace_listing_filters_by_grant_and_keeps_surface_identity_after_move() {
    let fixture: Value = serde_json::from_str(include_str!("../src/fixtures/access.json")).unwrap();
    let origin = RemoteOrigin::new(
        ORIGIN,
        AccessVerifier::new("con-fixture", "con-test").unwrap(),
        Duration::from_mins(10),
    )
    .unwrap();
    origin.replace_access_keys(
        serde_json::to_vec(&fixture["keys"]).unwrap(),
        Instant::now() + Duration::from_mins(1),
    );

    let shared = origin.register_view();
    let second = origin.register_view();
    let unready = origin.register_view();
    origin
        .publish_controlled_output(
            shared,
            Arc::new(RecordingOutput::new()),
            RecordingTerminal(Arc::default()),
        )
        .unwrap();
    origin
        .publish_output(second, Arc::new(RecordingOutput::new()))
        .unwrap();
    let window = Uuid::new_v4();
    let first_tab = Uuid::new_v4();
    let second_tab = Uuid::new_v4();
    let pane = Uuid::new_v4();
    let moved_pane = Uuid::new_v4();
    let layout = |destination, duplicate| WorkspaceLayout {
        windows: vec![WorkspaceWindow {
            id: window,
            title: Some("Private window label".into()),
            tabs: vec![
                WorkspaceTab {
                    id: first_tab,
                    title: Some("Private tab label".into()),
                    panes: vec![WorkspacePane {
                        id: pane,
                        surfaces: vec![
                            WorkspaceSurface {
                                icon: None,
                                id: second,
                                directory: None,
                                title: "Other session".into(),
                            },
                            WorkspaceSurface {
                                icon: None,
                                id: unready,
                                directory: Some("~/private".into()),
                                title: "Preparing".into(),
                            },
                        ],
                    }],
                },
                WorkspaceTab {
                    id: destination,
                    title: Some("New location".into()),
                    panes: vec![WorkspacePane {
                        id: moved_pane,
                        surfaces: vec![WorkspaceSurface {
                            icon: Some(con_remote::http::SurfaceIcon::Asset("claude.svg")),
                            directory: Some("~/dev/ducter".into()),
                            id: if duplicate { second } else { shared },
                            title: "\u{1b}运行中".into(),
                        }],
                    }],
                },
            ],
        }],
    };
    let original_location = Uuid::new_v4();
    origin
        .publish_workspace(layout(original_location, false))
        .unwrap();
    assert_eq!(
        origin.publish_workspace(layout(second_tab, true)),
        Err(InvalidWorkspace::DuplicateId),
    );

    let listener = RemoteOrigin::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(origin.clone().serve(listener, async move {
        let _ = shutdown.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    let page = format!("http://{address}/");
    assert_eq!(
        client.get(&page).send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        origin.install_mobile_engine(vec![1, 2, 3]),
        Err(MobileEngineError::InvalidWasm)
    );
    let module = b"\0asm\x01\0\0\0";
    origin.install_mobile_engine(module.to_vec()).unwrap();
    let probe = client.head(&page).send().await.unwrap();
    assert_eq!(probe.status(), StatusCode::OK);
    assert_eq!(probe.headers()["x-con-mobile"], "1");
    assert_eq!(probe.headers()[header::CACHE_CONTROL], "no-store");
    assert!(probe.bytes().await.unwrap().is_empty());
    let html = client
        .get(&page)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert!(
        html.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    assert_eq!(html.headers()[header::CACHE_CONTROL], "no-store");
    assert!(html.text().await.unwrap().contains("/assets/mobile.mjs"));
    let themes: Value = client
        .get(format!("{page}assets/terminal-themes.json"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let catalog = themes.as_array().unwrap();
    for name in con_terminal::TerminalTheme::available() {
        let expected = con_terminal::TerminalTheme::by_name(name).unwrap();
        let actual = catalog.iter().find(|item| item["name"] == *name).unwrap();
        assert_eq!(actual["background"], expected.background.to_u32());
        assert_eq!(
            actual["ansi"],
            json!(expected.ansi.map(|color| color.to_u32()))
        );
    }
    let ios = "Mobile conMobileEmbedded/1 conLocalAssets/1";
    let html = client
        .get(&page)
        .header(header::USER_AGENT, ios)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("con-assets://bundle/assets/icon-192.png"));
    assert!(!html.contains("openmono-nerd.woff2"));
    assert!(html.contains("data-local-assets"));
    assert!(html.contains("/assets/mobile.mjs"));
    let css = client
        .get(format!("{page}assets/mobile.css"))
        .header(header::USER_AGENT, ios)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(css.contains("var(--con-asset-columns)"));
    assert!(!css.contains("@font-face"));
    assert!(!css.contains("url(\"/assets/"));
    for icon in [
        "antigravity.svg",
        "claude.svg",
        "codex.svg",
        "globe.svg",
        "list.svg",
        "terminal.svg",
        "selection-all.svg",
        "arrows-in-simple.svg",
        "arrows-out-simple.svg",
    ] {
        let response = client
            .get(format!("{page}assets/{icon}"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/svg+xml");
    }
    let font = client
        .get(format!("{page}assets/openmono-nerd.woff2"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(font.headers()[header::CONTENT_TYPE], "font/woff2");
    assert_eq!(font.headers()[header::CACHE_CONTROL], "private, no-cache");
    let font_etag = font.headers()[header::ETAG].clone();
    assert!(font.bytes().await.unwrap().starts_with(b"wOF2"));
    let cached_font = client
        .get(format!("{page}assets/openmono-nerd.woff2"))
        .header(header::IF_NONE_MATCH, font_etag)
        .send()
        .await
        .unwrap();
    assert_eq!(cached_font.status(), StatusCode::NOT_MODIFIED);
    assert!(cached_font.bytes().await.unwrap().is_empty());
    let manifest = client
        .get(format!("{page}assets/mobile.webmanifest"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(
        manifest.headers()[header::CONTENT_TYPE],
        "application/manifest+json"
    );
    let manifest = manifest.json::<Value>().await.unwrap();
    assert_eq!(manifest["display"], "standalone");
    assert_eq!(manifest["start_url"], "/");
    let wasm = client
        .get(format!("{page}assets/ghostty-vt.wasm"))
        .send()
        .await
        .unwrap();
    assert_eq!(wasm.headers()[header::CONTENT_TYPE], "application/wasm");
    assert_eq!(wasm.headers()[header::CACHE_CONTROL], "private, no-cache");
    let etag = wasm.headers()[header::ETAG].clone();
    assert_eq!(wasm.bytes().await.unwrap().as_ref(), module);
    for (validator, expected) in [
        (etag, StatusCode::NOT_MODIFIED),
        (
            header::HeaderValue::from_static("\"older-engine\""),
            StatusCode::OK,
        ),
    ] {
        let response = client
            .get(format!("{page}assets/ghostty-vt.wasm"))
            .header(header::IF_NONE_MATCH, validator)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
    }
    assert_eq!(
        client
            .get(format!("{page}assets/http_origin.rs"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND,
    );
    let request = |route: &str| {
        client
            .post(format!("http://{address}{route}"))
            .header(header::ORIGIN, ORIGIN)
            .header(
                "cf-access-jwt-assertion",
                fixture["valid"].as_str().unwrap(),
            )
    };
    let pair = async |scope, capability| {
        let code = origin
            .begin_pairing(
                Principal {
                    issuer: "https://con-fixture.cloudflareaccess.com".into(),
                    subject: "fixture-user".into(),
                },
                scope,
                capability,
            )
            .unwrap();
        let response = request("/api/pair")
            .json(&json!({ "code": code.expose() }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    };
    let list = async |cookie: String| {
        request("/api/workspace")
            .header(header::COOKIE, cookie)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()
    };
    assert_eq!(
        request("/api/workspace").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let scoped = pair(Scope::Surface(shared), Capability::View).await;
    let host = pair(Scope::Host, Capability::Control).await;
    let listing = list(scoped.clone()).await;
    assert_eq!(
        listing,
        json!({ "windows": [{
        "id": window,
        "title": null,
        "tabs": [{
            "id": original_location,
            "title": null,
            "panes": [{
                "id": moved_pane,
                "surfaces": [{ "id": shared, "directory": "~/dev/ducter", "title": "运行中", "icon": {"asset":"claude.svg"}, "can_control": false }]
            }]
        }]
    }] })
    );

    origin.publish_workspace(layout(second_tab, false)).unwrap();
    let listing = list(scoped.clone()).await;
    assert_eq!(listing["windows"][0]["tabs"][0]["id"], json!(second_tab));
    assert_eq!(
        listing["windows"][0]["tabs"][0]["panes"][0]["surfaces"][0]["id"],
        json!(shared)
    );
    let listing = list(host.clone()).await;
    let visible = listing["windows"][0]["tabs"].as_array().unwrap();
    assert_eq!(visible.len(), 2);
    assert_eq!(listing["windows"][0]["title"], "Private window label");
    assert_eq!(
        visible[0]["panes"][0]["surfaces"],
        json!([{ "id": second, "title": "Other session", "can_control": false }])
    );
    assert_eq!(visible[1]["panes"][0]["surfaces"][0]["can_control"], true);

    origin
        .publish_output(shared, Arc::new(RecordingOutput::new()))
        .unwrap();
    let no_writer = request(&format!("/api/surfaces/{shared}/control"))
        .header(header::COOKIE, &host)
        .send()
        .await
        .unwrap();
    assert_eq!(no_writer.status(), StatusCode::FORBIDDEN);

    let mut requests = origin.layout_requests().unwrap();
    assert_eq!(list(host.clone()).await["can_create"], true);
    let create = |cookie: &str| {
        request(&format!("/api/surfaces/{shared}/create"))
            .header(header::COOKIE, cookie)
            .json(&"split_down")
            .send()
    };
    for restricted in [
        scoped.clone(),
        pair(Scope::Host, Capability::View).await,
        pair(Scope::Surface(shared), Capability::Control).await,
    ] {
        assert_ne!(list(restricted.clone()).await["can_create"], true);
        assert_eq!(
            create(&restricted).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
    let created = Uuid::new_v4();
    let (response, ()) = tokio::join!(create(&host), async {
        let pending = requests.recv().await.unwrap();
        pending.apply(|anchor, kind| {
            assert_eq!(anchor, shared);
            assert!(matches!(kind, con_remote::http::CreateKind::SplitDown));
            Some(created)
        });
    });
    assert_eq!(
        response.unwrap().json::<Value>().await.unwrap()["surface_id"],
        json!(created)
    );

    origin.unregister_surface(shared);
    assert_eq!(list(scoped).await, json!({ "windows": [] }));
    assert_eq!(
        list(host).await["windows"][0]["tabs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn image_upload_is_lease_bound_and_inserts_one_private_path() {
    use std::path::{Path, PathBuf};

    struct ImageTerminal(Arc<Mutex<Vec<PathBuf>>>);
    impl SurfaceInput for ImageTerminal {
        fn apply(&mut self, _: Input) -> Result<(), SurfaceWriteError> {
            panic!("image transfer must not inject a text, paste or key operation")
        }

        fn supports_images(&self) -> bool {
            true
        }

        fn insert_image_path(&mut self, path: &Path) -> Result<(), SurfaceWriteError> {
            self.0.lock().unwrap().push(path.to_path_buf());
            Ok(())
        }
    }

    let fixture: Value = serde_json::from_str(include_str!("../src/fixtures/access.json")).unwrap();
    let origin = RemoteOrigin::new(
        ORIGIN,
        AccessVerifier::new("con-fixture", "con-test").unwrap(),
        Duration::from_mins(10),
    )
    .unwrap();
    origin.replace_access_keys(
        serde_json::to_vec(&fixture["keys"]).unwrap(),
        Instant::now() + Duration::from_mins(1),
    );
    let paths = Arc::new(Mutex::new(Vec::new()));
    let surface = origin.register_surface(ImageTerminal(paths.clone()));
    let identity = Principal {
        issuer: "https://con-fixture.cloudflareaccess.com".into(),
        subject: "fixture-user".into(),
    };
    let listener = RemoteOrigin::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(origin.clone().serve(listener, async move {
        let _ = shutdown.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    let post = |route: &str| {
        client
            .post(format!("http://{address}{route}"))
            .header(header::ORIGIN, ORIGIN)
            .header(
                "cf-access-jwt-assertion",
                fixture["valid"].as_str().unwrap(),
            )
    };
    let pair = async |capability| {
        let code = origin
            .begin_pairing(identity.clone(), Scope::Surface(surface), capability)
            .unwrap();
        let response = post("/api/pair")
            .json(&json!({ "code": code.expose() }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let device = response.json::<Value>().await.unwrap()["device_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        (cookie, DeviceId::from_uuid(device))
    };
    let (cookie, owner) = pair(Capability::Control).await;
    let (view_cookie, _) = pair(Capability::View).await;
    let control_path = format!("/api/surfaces/{surface}/control");
    let upload_path = format!("/api/surfaces/{surface}/images");
    let input_path = format!("/api/surfaces/{surface}/input");
    let claim = async || {
        let response = post(&control_path)
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        response
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["lease_id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let upload = |cookie: &str, lease: &str, bytes: &'static [u8]| {
        post(&upload_path)
            .header(header::COOKIE, cookie)
            .header("con-input-lease", lease)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .body(bytes)
    };
    let original = include_bytes!("../web/icon-192.png");
    let first = claim().await;
    assert_eq!(
        upload(&view_cookie, &first, b"")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        upload(&cookie, &first, b"\x89PNG\r\n\x1a\n")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    let ticket = |response: reqwest::Response| async {
        response
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["upload_id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let stale = ticket(upload(&cookie, &first, original).send().await.unwrap()).await;
    assert!(paths.lock().unwrap().is_empty());

    let lease = claim().await;
    let insert = |id: &str, sequence: &str| {
        post(&input_path)
            .header(header::COOKIE, &cookie)
            .json(&json!({
                "lease_id": lease,
                "sequence": sequence,
                "input": { "kind": "attachment", "upload_id": id },
            }))
    };
    assert_eq!(
        upload(&cookie, &first, b"").send().await.unwrap().status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        insert(&stale, "1").send().await.unwrap().status(),
        StatusCode::GONE
    );
    assert!(paths.lock().unwrap().is_empty());

    let lease = claim().await;
    let ready = ticket(upload(&cookie, &lease, original).send().await.unwrap()).await;
    let insert = || {
        post(&input_path).header(header::COOKIE, &cookie).json(&json!({
        "lease_id": lease, "sequence": "1", "input": { "kind": "attachment", "upload_id": ready },
    }))
    };
    let (accepted, retry) = tokio::join!(insert().send(), insert().send());
    let mut replies = Vec::new();
    for response in [accepted, retry] {
        replies.push(
            response
                .unwrap()
                .error_for_status()
                .unwrap()
                .json::<String>()
                .await
                .unwrap(),
        );
    }
    replies.sort();
    assert_eq!(replies, ["applied", "duplicate"]);
    let file = {
        let captured = paths.lock().unwrap();
        assert_eq!(captured.len(), 1);
        captured[0].clone()
    };
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert!(origin.revoke(owner).unwrap());
    assert!(!file.exists());
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_signed_phone_claim_requires_desktop_approval_and_the_original_browser() {
    let fixture: Value =
        serde_json::from_str(include_str!("../src/fixtures/pairing.json")).unwrap();
    let host = RemoteOrigin::new(
        ORIGIN,
        AccessVerifier::new("con-fixture", "con-test").unwrap(),
        Duration::from_mins(10),
    )
    .unwrap();
    host.replace_access_keys(
        serde_json::to_vec(&fixture["keys"]).unwrap(),
        Instant::now() + Duration::from_mins(1),
    );
    let sender =
        con_remote::push::PushSender::new(webpush::VapidKey::generate(), "https://con.example")
            .unwrap();
    let public_key = sender.public_key().to_owned();
    assert!(host.install_push_sender(sender));
    let offer = host.offer_pairing(Scope::Host, Capability::View).unwrap();
    let listener = RemoteOrigin::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(host.clone().serve(listener, async move {
        let _ = shutdown.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    let proof = "A".repeat(43);
    let stolen_offer_proof = "B".repeat(43);
    let attempt = |token: &str, code: &str, proof: Option<&str>| {
        client
            .post(format!("http://{address}/api/pair"))
            .header(header::ORIGIN, ORIGIN)
            .header("cf-access-jwt-assertion", fixture[token].as_str().unwrap())
            .json(&match proof {
                Some(proof) => json!({ "code": code, "proof": proof }),
                None => json!({ "code": code }),
            })
    };
    assert_eq!(
        attempt("no_email", offer.code.expose(), Some(&proof))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert!(host.pending_pairing(offer.id).is_none());
    let reply = attempt("browser", offer.code.expose(), Some(&proof))
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::ACCEPTED);
    assert!(!reply.headers().contains_key(header::SET_COOKIE));
    let response: Value = reply.json().await.unwrap();
    let request = host.pending_pairing(offer.id).unwrap();
    assert_eq!(request.email.as_deref(), Some("person@example.test"));
    assert_eq!(
        request.confirmation,
        response["confirmation"].as_str().unwrap()
    );
    assert_eq!(request.capability, Capability::View);
    assert!(!host.resolve_pairing(Uuid::new_v4(), true));
    assert_eq!(
        attempt("browser", offer.code.expose(), None)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert!(host.resolve_pairing(request.id, true));
    for (token, supplied) in [("browser", &stolen_offer_proof), ("other", &proof)] {
        assert_eq!(
            attempt(token, offer.code.expose(), Some(supplied))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let approved = attempt("browser", offer.code.expose(), Some(&proof))
        .send()
        .await
        .unwrap();
    assert_eq!(approved.status(), StatusCode::OK);
    assert!(approved.headers().contains_key(header::SET_COOKIE));
    let mut devices = host.paired_devices();
    assert_eq!(devices.len(), 1);
    let first = devices.pop().unwrap();
    assert_eq!(first.email.as_deref(), Some("person@example.test"));
    assert_eq!(
        first.confirmation.as_deref(),
        Some(request.confirmation.as_str())
    );
    assert_eq!(first.capability, Capability::View);
    assert_eq!(first.scope, Scope::Host);

    let second_offer = host
        .offer_pairing(Scope::Host, Capability::Control)
        .unwrap();
    let response = attempt("other", second_offer.code.expose(), Some(&proof))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert!(host.resolve_pairing(second_offer.id, true));
    let response = attempt("other", second_offer.code.expose(), Some(&proof))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let second = host.paired_devices().remove(0);
    assert_eq!(second.email.as_deref(), Some("other@example.test"));
    assert_eq!(second.capability, Capability::Control);
    let notifications = |method, path: &str, token: &str, pairing: &reqwest::Response| {
        let cookie = pairing.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        client
            .request(method, format!("http://{address}/api/notifications/{path}"))
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header("cf-access-jwt-assertion", fixture[token].as_str().unwrap())
    };
    let status = |token, pairing| notifications(reqwest::Method::POST, "status", token, pairing);
    let subscribe =
        |token, pairing| notifications(reqwest::Method::POST, "subscription", token, pairing);
    assert_eq!(
        status("other", &approved).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let reply = status("browser", &approved)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(
        reply,
        json!({"application_server_key": public_key, "subscribed": false})
    );
    let agent = webpush::UserAgent::generate();
    assert_eq!(
        subscribe("browser", &approved)
            .json(&agent.subscription("https://example.test/invalid"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    for (token, pairing, endpoint) in [
        ("browser", &approved, "https://web.push.apple.com/first"),
        (
            "other",
            &response,
            "https://fcm.googleapis.com/fcm/send/second",
        ),
    ] {
        assert_eq!(
            subscribe(token, pairing)
                .json(&agent.subscription(endpoint))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
    }
    let native =
        |principal, pairing| notifications(reqwest::Method::POST, "native", principal, pairing);
    let ticket = json!({"ticket":"x".repeat(200)});
    assert_eq!(
        native("other", &approved)
            .json(&ticket)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        native("browser", &approved)
            .json(&json!({"ticket":"invalid"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        native("browser", &approved)
            .json(&ticket)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    let state = status("browser", &approved)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(state["native"], true);
    assert!(state.get("ticket").is_none());
    assert!(host.revoke(first.id).unwrap());
    assert_eq!(
        host.paired_devices()
            .iter()
            .map(|device| device.id)
            .collect::<Vec<_>>(),
        [second.id]
    );

    for (token, pairing, expected) in [
        ("browser", &approved, StatusCode::UNAUTHORIZED),
        ("other", &response, StatusCode::OK),
    ] {
        let cookie = pairing.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        let status = client
            .post(format!("http://{address}/api/workspace"))
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header("cf-access-jwt-assertion", fixture[token].as_str().unwrap())
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(status, expected);
    }

    assert_eq!(
        status("browser", &approved).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let remaining = status("other", &response)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(remaining["subscribed"], true);
    assert_eq!(
        notifications(reqwest::Method::DELETE, "subscription", "other", &response)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    let removed = status("other", &response)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(removed["subscribed"], false);

    assert!(!host.pairing_is_current(request.id));
    assert_eq!(
        attempt("browser", offer.code.expose(), Some(&proof))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let rejected = host
        .offer_pairing(Scope::Host, Capability::Control)
        .unwrap();
    assert_eq!(
        attempt("browser", rejected.code.expose(), Some(&proof))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::ACCEPTED
    );
    assert!(host.resolve_pairing(rejected.id, false));
    assert_eq!(
        attempt("browser", rejected.code.expose(), Some(&proof))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let withdraw = |code: &str, proof: &str| {
        client
            .delete(format!("http://{address}/api/pair"))
            .header(header::ORIGIN, ORIGIN)
            .header(
                "cf-access-jwt-assertion",
                fixture["browser"].as_str().unwrap(),
            )
            .json(&json!({ "code": code, "proof": proof }))
    };
    for claimed in [false, true] {
        let invitation = host.offer_pairing(Scope::Host, Capability::View).unwrap();
        let code = invitation.code.expose();
        if claimed {
            assert_eq!(
                attempt("browser", code, Some(&proof))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::ACCEPTED
            );
            assert_eq!(
                withdraw(code, &"a".repeat(43))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::NO_CONTENT
            );
            assert!(host.resolve_pairing(invitation.id, true));
        }
        for _ in 0..2 {
            assert_eq!(
                withdraw(code, &proof).send().await.unwrap().status(),
                StatusCode::NO_CONTENT
            );
        }
        assert!(!host.pairing_is_current(invitation.id));
        assert_eq!(
            attempt("browser", code, Some(&proof))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn approved_browser_reconnects_after_restart_until_the_device_is_revoked() {
    let fixture: Value =
        serde_json::from_str(include_str!("../src/fixtures/pairing.json")).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("grants.json");
    let sender =
        con_remote::push::PushSender::new(webpush::VapidKey::generate(), "https://con.example")
            .unwrap();
    let boot = |sender| async {
        let host = RemoteOrigin::persistent(
            ORIGIN,
            AccessVerifier::new("con-fixture", "con-test").unwrap(),
            con_remote::WORKSPACE_PAIRING_LIFETIME,
            &path,
        )
        .unwrap();
        assert!(host.install_push_sender(sender));
        host.replace_access_keys(
            serde_json::to_vec(&fixture["keys"]).unwrap(),
            Instant::now() + Duration::from_mins(1),
        );
        let listener = RemoteOrigin::bind(0).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(host.clone().serve(listener, async move {
            let _ = shutdown.await;
        }));
        (host, address, stop, server)
    };
    let (host, address, stop, server) = boot(sender.clone()).await;
    let client = Client::builder().no_proxy().build().unwrap();
    let offer = host.offer_pairing(Scope::Host, Capability::View).unwrap();
    let proof = "A".repeat(43);
    let pair = || {
        client
            .post(format!("http://{address}/api/pair"))
            .header(header::ORIGIN, ORIGIN)
            .header(
                "cf-access-jwt-assertion",
                fixture["browser"].as_str().unwrap(),
            )
            .json(&json!({ "code": offer.code.expose(), "proof": proof }))
    };
    assert_eq!(pair().send().await.unwrap().status(), StatusCode::ACCEPTED);
    assert!(!path.exists());
    assert!(host.resolve_pairing(offer.id, true));
    let response = pair().send().await.unwrap();
    let header = response.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(header.contains("Max-Age=2592000"));
    let cookie = header.split(';').next().unwrap().to_owned();
    let device = host.paired_devices()[0].id;
    let notifications = |address, action| {
        client
            .post(format!("http://{address}/api/notifications/{action}"))
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, &cookie)
            .header(
                "cf-access-jwt-assertion",
                fixture["browser"].as_str().unwrap(),
            )
    };
    let agent = webpush::UserAgent::generate();
    assert_eq!(
        notifications(address, "subscription")
            .json(&agent.subscription("https://fcm.googleapis.com/fcm/send/fixture"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains(cookie.split_once('=').unwrap().1));
    host.disable();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    drop(host);

    // Reboot with a grant issued yesterday, beyond the old 12-hour lifetime.
    let mut stored: Value = serde_json::from_str(&saved).unwrap();
    let grant = &mut stored["devices"][0];
    for field in ["issued", "expires"] {
        grant[field] = json!(grant[field].as_u64().unwrap() - Duration::from_hours(24).as_secs());
    }
    std::fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();

    let workspace = |address, token: &str| {
        client
            .post(format!("http://{address}/api/workspace"))
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, &cookie)
            .header("cf-access-jwt-assertion", fixture[token].as_str().unwrap())
    };
    let (host, address, stop, server) = boot(sender.clone()).await;
    assert_eq!(
        workspace(address, "browser").send().await.unwrap().status(),
        StatusCode::OK
    );
    assert_eq!(
        workspace(address, "other").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let status: Value = notifications(address, "status")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["subscribed"], true);
    host.disable();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    drop(host);

    let new_key =
        con_remote::push::PushSender::new(webpush::VapidKey::generate(), "https://con.example")
            .unwrap();
    let (host, address, stop, server) = boot(new_key).await;
    let status: Value = notifications(address, "status")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["subscribed"], false);
    assert!(host.revoke(device).unwrap());
    host.disable();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    drop(host);
    let (host, address, stop, server) = boot(sender.clone()).await;
    assert_eq!(
        workspace(address, "browser").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert!(host.paired_devices().is_empty());
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn tunnel_alone_requires_approved_browser_for_workspace_access() {
    let host = RemoteOrigin::new(ORIGIN, None, Duration::from_mins(10)).unwrap();
    let offer = host.offer_pairing(Scope::Host, Capability::View).unwrap();
    let listener = RemoteOrigin::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(host.clone().serve(listener, async move {
        let _ = stopped.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    let post = |path: &str| {
        client
            .post(format!("http://{addr}/api/{path}"))
            .header(header::ORIGIN, ORIGIN)
    };
    let proof = "A".repeat(43);
    let claim =
        |proof: &str| post("pair").json(&json!({"code": offer.code.expose(), "proof": proof}));
    assert_eq!(
        post("workspace").send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let waiting = claim(&proof).send().await.unwrap();
    assert_eq!(waiting.status(), StatusCode::ACCEPTED);
    assert!(!waiting.headers().contains_key(header::SET_COOKIE));
    assert!(host.pending_pairing(offer.id).unwrap().email.is_none());
    assert!(host.resolve_pairing(offer.id, true));
    assert_eq!(
        claim(&"B".repeat(43)).send().await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let reply = claim(&proof).send().await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    let cookie = reply.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let workspace = || post("workspace").header(header::COOKIE, cookie);
    assert_eq!(workspace().send().await.unwrap().status(), StatusCode::OK);
    let device = host.paired_devices().pop().unwrap();
    assert!(host.revoke(device.id).unwrap());
    assert_eq!(
        workspace().send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn tunnel_quit_preserves_only_approved_devices_and_stop_forgets_everyone() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("grants.json");
    let boot = || async {
        let host =
            RemoteOrigin::persistent(ORIGIN, None, con_remote::WORKSPACE_PAIRING_LIFETIME, &path)
                .unwrap();
        let listener = RemoteOrigin::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(host.clone().serve(listener, async move {
            let _ = stopped.await;
        }));
        (host, addr, stop, server)
    };
    let client = Client::builder().no_proxy().build().unwrap();
    let post = |addr, route: &str| {
        client
            .post(format!("http://{addr}/api/{route}"))
            .header(header::ORIGIN, ORIGIN)
    };
    let workspace = async |addr, cookie: &str| {
        post(addr, "workspace")
            .header(header::COOKIE, cookie)
            .send()
            .await
            .unwrap()
            .status()
    };
    let (host, addr, stop, server) = boot().await;
    let pair = async |capability, proof: &str| {
        let offer = host.offer_pairing(Scope::Host, capability).unwrap();
        let claim = || post(addr, "pair").json(&json!({"code":offer.code.expose(),"proof":proof}));
        assert_eq!(claim().send().await.unwrap().status(), StatusCode::ACCEPTED);
        assert!(host.resolve_pairing(offer.id, true));
        let response = claim().send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    };
    let control = pair(Capability::Control, &"A".repeat(43)).await;
    let controller = host.paired_devices().pop().unwrap().id;
    let view = pair(Capability::View, &"B".repeat(43)).await;
    assert_eq!(workspace(addr, &control).await, StatusCode::OK);
    assert!(host.revoke(controller).unwrap());
    assert_eq!(workspace(addr, &control).await, StatusCode::UNAUTHORIZED);
    assert_eq!(workspace(addr, &view).await, StatusCode::OK);
    host.disable();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    drop(host);

    let (host, addr, stop, server) = boot().await;
    assert_eq!(workspace(addr, &control).await, StatusCode::UNAUTHORIZED);
    assert_eq!(workspace(addr, &view).await, StatusCode::OK);
    let devices = host.paired_devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].capability, Capability::View);
    let pending = host
        .offer_pairing(Scope::Host, Capability::Control)
        .unwrap();
    let response = post(addr, "pair")
        .json(&json!({"code":pending.code.expose(),"proof":"C".repeat(43)}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert!(host.pending_pairing(pending.id).is_some());
    host.forget_devices().unwrap();
    assert!(!host.resolve_pairing(pending.id, true));
    assert_eq!(workspace(addr, &view).await, StatusCode::UNAUTHORIZED);
    host.disable();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    drop(host);

    let (host, addr, stop, server) = boot().await;
    assert!(host.paired_devices().is_empty());
    for cookie in [&view, &control] {
        assert_eq!(workspace(addr, cookie).await, StatusCode::UNAUTHORIZED);
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
