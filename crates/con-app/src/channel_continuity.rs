//! Run only in the disposable bundle created by test-channel-continuity.sh.
use con_agent::provider::{ProviderKind, oauth_token_dir, read_chatgpt_oauth_access_token};
use con_core::{
    Config,
    session::{GlobalHistoryState, Session},
};
use con_remote::{Capability, Principal, Scope, WORKSPACE_PAIRING_LIFETIME, http::RemoteOrigin};
use std::{fs, path::PathBuf};

#[tokio::test]
#[ignore = "run through scripts/macos/test-channel-continuity.sh"]
async fn channel_boot() {
    let root = PathBuf::from(std::env::var_os("CON_REHEARSAL_ROOT").unwrap());
    let root = root.canonicalize().unwrap();
    assert!(root == std::env::temp_dir().canonicalize().unwrap());
    let home = root.join("private-home");
    let phase = std::env::var("CON_REHEARSAL_PHASE").unwrap();
    let channel = match phase.as_str() {
        "seed" | "return" | "rollback" => "beta",
        "switch" | "revoke" => "stable",
        _ => panic!("unexpected phase"),
    };
    assert_eq!(con_core::release_channel::init().name(), channel);
    let exe = std::env::current_exe().unwrap();
    assert!(exe.starts_with(&root));
    assert!(con_paths::native_session_root(&exe).ends_with(format!("channels/{channel}")));
    let config = Config::config_path();
    let token = oauth_token_dir(&ProviderKind::ChatGPT)
        .unwrap()
        .join("auth.json");
    let grants = con_paths::mobile_device_store().unwrap();
    for path in [
        &config,
        &token,
        &grants,
        &Session::session_path(),
        &GlobalHistoryState::history_path(),
    ] {
        assert!(path.starts_with(&home), "refusing non-fixture storage");
    }
    if phase == "seed" {
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        fs::write(&token, br#"{"access_token":"fixture-only"}"#).unwrap();
        fs::write(&config, "con.version = 1\nfont-size = 19\n").unwrap();
        let mut session = crate::updater::portable::channel_snapshot(&home);
        session.tabs[0].title = "handoff".into();
        fs::write(
            root.join("expected-tabs.json"),
            serde_json::to_vec(&session.tabs).unwrap(),
        )
        .unwrap();
        session.save().unwrap();
        GlobalHistoryState {
            input_history: vec!["before switch".into()],
            ..Default::default()
        }
        .save()
        .unwrap();
    }
    assert_eq!(
        Config::load_from_path(&config).unwrap().terminal.font_size,
        19.
    );
    assert_eq!(
        read_chatgpt_oauth_access_token(&token).unwrap().as_deref(),
        Some("fixture-only")
    );
    let mut session = Session::load().unwrap();
    assert_eq!(session.tabs[0].title, "handoff");
    // The two original windows have identical local pane and surface IDs.
    // Compare persisted identities with the seed process, never with values
    // derived from the new process's potentially damaged session.
    let mut expected: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("expected-tabs.json")).unwrap()).unwrap();
    if matches!(phase.as_str(), "return" | "revoke" | "rollback") {
        expected[0]["user_label"] = serde_json::json!("stable");
    }
    assert_eq!(serde_json::json!(session.tabs), expected);
    let mut history = GlobalHistoryState::load().unwrap();
    assert_eq!(history.input_history[0], "before switch");
    if phase == "switch" {
        history.input_history.push("from stable".into());
        history.save().unwrap();
        session.tabs[0].user_label = Some("stable".into());
        session.save().unwrap();
    } else if phase != "seed" {
        assert_eq!(history.input_history[1], "from stable");
        assert_eq!(session.tabs[0].user_label.as_deref(), Some("stable"));
    }
    const ORIGIN: &str = "https://rehearsal.invalid";
    let host = RemoteOrigin::persistent(ORIGIN, None, WORKSPACE_PAIRING_LIFETIME, &grants).unwrap();
    let listener = RemoteOrigin::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, done) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(host.clone().serve(listener, async move {
        let _ = done.await;
    }));
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let post = |route: &str| {
        client
            .post(format!("http://{addr}/api/{route}"))
            .header("origin", ORIGIN)
    };
    let cookie = root.join("phone-cookie");
    if phase == "seed" {
        let code = host
            .begin_pairing(
                Principal {
                    issuer: ORIGIN.into(),
                    subject: "paired-device".into(),
                },
                Scope::Host,
                Capability::View,
            )
            .unwrap();
        let paired = post("pair")
            .json(&serde_json::json!({"code":code.expose()}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        fs::write(
            &cookie,
            paired.headers()["set-cookie"]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap(),
        )
        .unwrap();
    }
    let response = post("workspace")
        .header("cookie", fs::read_to_string(cookie).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status().as_u16(),
        if phase == "rollback" { 401 } else { 200 }
    );
    if phase == "revoke" {
        assert!(host.revoke(host.paired_devices()[0].id).unwrap());
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
