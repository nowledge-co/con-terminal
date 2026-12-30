#![cfg(unix)]

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

/// Exercise the shipped command parser, socket client, stdout and process exit together.
fn run(args: &[&str], response: Value) -> Output {
    exchange(args, response).0
}

fn exchange(args: &[&str], mut response: Value) -> (Output, Value) {
    let path = std::env::temp_dir().join(format!("c-{}", uuid::Uuid::new_v4().simple()));
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_con-cli"))
        .arg("--socket")
        .arg(&path)
        .arg("--json")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && Instant::now() < deadline
                    && child.try_wait().unwrap().is_none() =>
            {
                std::thread::sleep(Duration::from_millis(5))
            }
            Err(e) => {
                let _ = child.kill();
                let _ = std::fs::remove_file(&path);
                panic!("No CLI connection: {e}, {:?}", child.wait_with_output());
            }
        }
    };
    std::fs::remove_file(path).unwrap();
    socket.set_nonblocking(false).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut line = String::new();
    BufReader::new(&socket).read_line(&mut line).unwrap();
    let request: Value = serde_json::from_str(&line).unwrap();
    assert!(request["id"].is_string());
    response
        .as_object_mut()
        .unwrap()
        .entry("id")
        .or_insert(request["id"].clone());
    response
        .as_object_mut()
        .unwrap()
        .entry("jsonrpc")
        .or_insert(json!("2.0"));
    writeln!(socket, "{response}").unwrap();
    drop(socket);
    (child.wait_with_output().unwrap(), request)
}

#[test]
fn reject_unrelated_or_ambiguous_success_before_printing() {
    for reply in [
        json!({"id":"other","result":{"closed":true}}),
        json!({"jsonrpc":"1.0","result":{"closed":true}}),
        json!({"result":{"closed":true},"error":{"code":-32602,"message":"denied"}}),
    ] {
        let out = run(
            &[
                "surfaces",
                "close",
                "--tab",
                "1",
                "--surface-id",
                "7",
                "--owner",
                "worker",
            ],
            reply,
        );
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("Check the target"));
    }
}

#[test]
fn creation_timeout_retains_ids_and_exec_failure_retains_exit_code() {
    let created = json!({"status":"timeout","pane_id":5,"surface_id":9,"focus_changed":false});
    let out = run(
        &["panes", "create", "--tab", "1", "--background", "--wait"],
        json!({"result":created}),
    );
    assert!(out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        created
    );
    for code in [json!(0), json!(42), Value::Null] {
        let out = run(
            &[
                "panes",
                "exec",
                "--tab",
                "1",
                "--pane-id",
                "5",
                "--",
                "true",
            ],
            json!({"result":{"exit_code":code}}),
        );
        assert_eq!(out.status.success(), code == 0);
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            json!({"exit_code":code})
        );
    }
}

#[test]
fn background_worker_creation_keeps_ownership_and_readiness_in_one_request() {
    for (group, action, method) in [
        ("panes", "create", "surfaces.split_wait"),
        ("surfaces", "split", "surfaces.split_wait"),
        ("surfaces", "create", "surfaces.create_wait"),
    ] {
        let created = json!({"status":"ready","pane_id":5,"surface_id":9,"focus_changed":false,"future_field":17});
        let (out, request) = exchange(
            &[
                group,
                action,
                "--tab",
                "1",
                "--background",
                "--title",
                "Live log",
                "--owner",
                "worker",
                "--wait",
                "--timeout",
                "15",
            ],
            json!({"result":created}),
        );
        assert!(out.status.success(), "{:?}", out);
        assert_eq!(request["method"], method);
        let params = &request["params"];
        assert_eq!(params["background"], true);
        assert_eq!(params["title"], "Live log");
        assert_eq!(params["owner"], "worker");
        assert_eq!(params["wait_timeout_secs"], 15);
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            created
        );
    }
}

#[test]
fn submit_resolves_one_explicit_destination_and_preserves_literal_text() {
    for submit in [false, true] {
        let mut args = vec!["surfaces", "send-text", "--tab", "2", "--surface-id", "0"];
        if submit {
            args.push("--submit");
        }
        args.extend(["--", "--submit", "测试  "]);
        let (out, request) = exchange(&args, json!({"result":{"status":"sent"}}));
        assert!(out.status.success(), "{out:?}");
        assert_eq!(request["method"], "surfaces.send_text");
        let params = &request["params"];
        assert_eq!(params["tab_index"], 2);
        assert_eq!(params["surface_id"], 0);
        assert_eq!(
            params["text"],
            if submit {
                "--submit 测试  \n"
            } else {
                "--submit 测试  "
            }
        );
    }
}

#[test]
fn submit_rejects_implicit_targets_and_control_input_before_connecting() {
    for (args, reason) in [
        (vec!["--tab", "2", "hello"], "both --tab and --surface-id"),
        (
            vec!["--surface-id", "0", "hello"],
            "both --tab and --surface-id",
        ),
        (
            vec!["--tab", "2", "--surface-id", "0", "  "],
            "one nonblank line",
        ),
        (
            vec!["--tab", "2", "--surface-id", "0", "hi\nbye"],
            "one nonblank line",
        ),
        (
            vec!["--tab", "2", "--surface-id", "0", "hi\r"],
            "one nonblank line",
        ),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_con-cli"))
            .arg("--socket")
            .arg(std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()))
            .args(["surfaces", "send-text", "--submit"])
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(reason),
            "{out:?}"
        );
    }
}
