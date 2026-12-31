//! Native subprocess smoke test. Build only with the documented disposable key.
//! This never updates the user's installation or calls a production endpoint.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use con_update::{Prepared, Release};
use ed25519_dalek::{Signer, SigningKey};
use std::{
    fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

fn wait_for(mut condition: impl FnMut() -> bool) -> Result<()> {
    let started = Instant::now();
    while !condition() {
        ensure!(
            started.elapsed() < Duration::from_secs(20),
            "fixture timed out"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

const NEW_BINARY: &[u8] = b"\ncon-update-verified-fixture\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Success,
    CliBackupFailure,
    LaunchFailure,
    EarlyFailure,
    Cancel,
    InterruptedRetry,
    MixedRetry,
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|s| s == "+update-helper") {
        return con_update::run_helper_args(
            Path::new(args.get(2).context("missing plan")?),
            &args[3..],
        );
    }
    let exe = std::env::current_exe()?;
    if args.get(1).is_some_and(|s| s == "--retry-interrupted") {
        // Match Installation::Direct, including Windows verbatim paths.
        let root = fs::canonicalize(exe.parent().unwrap())?;
        let _lock = con_update::hold_installation(&root)?;
        let plan = con_update::pending(&root)?.context("missing interrupted plan")?;
        ensure!(
            plan.release.version == con_update::BUILD_VERSION,
            "wrong app version"
        );
        con_update::spawn_helper(&plan)?;
        return con_update::authorize_exit(&plan);
    }
    if exe.file_name() == Some(std::ffi::OsStr::new(con_update::binary_names()[0])) {
        if args.get(1).is_some_and(|s| s == "--hold-installation") {
            let root = exe.parent().unwrap();
            let _lock = con_update::hold_installation(root)?;
            fs::write(root.join("live-app"), b"running")?;
            wait_for(|| root.join("exit-app").exists())?;
            return Ok(());
        }
        let root = exe.parent().unwrap();
        let _lock = con_update::hold_installation(root)?;
        let home = dirs::home_dir().unwrap_or_else(|| root.to_owned());
        let status = if fs::canonicalize(std::env::current_dir()?)? != fs::canonicalize(home)? {
            "unexpected working directory"
        } else if fs::read(&exe)?.ends_with(NEW_BINARY) {
            if root.join("fail-startup").exists() {
                con_update::pending(root)?;
                fs::write(
                    root.join("started-new"),
                    con_update::BUILD_VERSION.as_bytes(),
                )?;
                std::process::exit(42);
            }
            "new"
        } else {
            "old"
        };
        con_update::write_atomic(
            &root.join("running-version"),
            con_update::BUILD_VERSION.as_bytes(),
        )?;
        con_update::write_atomic(&root.join("relaunched"), status.as_bytes())?;
        return Ok(());
    }
    let key = SigningKey::from_bytes(&[19; 32]);
    ensure!(
        con_update::PUBLIC_KEY == STANDARD.encode(key.verifying_key().to_bytes()),
        "Build this example with the disposable fixture public key; never a production key"
    );
    if let Some(path) = args.get(1) {
        if con_update::BUILD_VERSION == "1.0.0" {
            for scenario in [
                Scenario::Success,
                Scenario::EarlyFailure,
                Scenario::MixedRetry,
            ] {
                exercise(&exe, &key, scenario, false, Some(Path::new(path)))
                    .with_context(|| format!("Stable patch {scenario:?}"))?;
                println!("PASS: Stable 1.0.0 to 1.0.1 {scenario:?}");
            }
            return Ok(());
        }
        ensure!(con_update::BUILD_VERSION == "0.1.0-beta.173");
        exercise(
            &exe,
            &key,
            Scenario::MixedRetry,
            true,
            Some(Path::new(path)),
        )?;
        println!("PASS: interrupted Stable app with Beta helper");
        return Ok(());
    }
    for switching in [false, true] {
        for scenario in [
            Scenario::Success,
            Scenario::CliBackupFailure,
            Scenario::LaunchFailure,
            Scenario::EarlyFailure,
            Scenario::Cancel,
            Scenario::InterruptedRetry,
        ] {
            exercise(&exe, &key, scenario, switching, None)
                .with_context(|| format!("Smoke test {scenario:?}"))?;
            println!(
                "PASS: {scenario:?} ({}, switching={switching})",
                std::env::consts::OS
            );
        }
    }
    Ok(())
}

fn exercise(
    exe: &Path,
    key: &SigningKey,
    scenario: Scenario,
    switching: bool,
    destination: Option<&Path>,
) -> Result<()> {
    let (target, other_channel) = match con_update::BUILD_VERSION {
        "0.1.0-beta.173" => ("0.1.0-beta.174", "1.0.0"),
        "1.0.0" => ("1.0.1", "1.1.0-beta.1"),
        _ => anyhow::bail!("Use a documented fixture version"),
    };
    let target = if switching { other_channel } else { target };
    let installed = matches!(scenario, Scenario::Success | Scenario::MixedRetry);
    let temp = tempfile::Builder::new()
        .prefix("con-update-smoke-")
        .tempdir()?;
    let root = fs::canonicalize(temp.path())?;
    let stage = root.join(format!(".con-update-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage)?;
    let original = fs::read(exe)?;
    let mut replacement = fs::read(destination.unwrap_or(exe))?;
    replacement.extend_from_slice(NEW_BINARY);
    let mut entries = Vec::new();
    let [app_name, cli_name] = con_update::binary_names();
    for name in [app_name, cli_name] {
        fs::copy(exe, root.join(name))?;
        let bytes = if name == app_name && scenario == Scenario::LaunchFailure {
            // Signed and extractable, but rejected by the OS at process creation.
            b"#!/con-fixture/missing-interpreter\n".to_vec()
        } else {
            replacement.clone()
        };
        entries.push((name.to_owned(), bytes));
    }
    if scenario == Scenario::CliBackupFailure {
        fs::create_dir(stage.join(format!("{cli_name}.pending")))?;
    }
    fs::write(root.join("preferences"), b"untouched")?;
    entries.push(("update.json".into(), serde_json::to_vec(&serde_json::json!({
        "protocol": 1, "version": target, "platform": if cfg!(windows) {"windows"} else {"linux"},
        "arch": match std::env::consts::ARCH {"aarch64" => "arm64", other => other}
    }))?));
    let archive = if cfg!(windows) {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(&bytes)?;
        }
        zip.finish()?.into_inner()
    } else {
        let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gzip);
        for (name, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            tar.append_data(&mut header, name, bytes.as_slice())?;
        }
        tar.into_inner()?.finish()?
    };
    let plan = Prepared {
        root: root.clone(),
        stage: stage.clone(),
        release: Release {
            version: target.into(),
            url: "https://example.invalid/fixture".into(),
            signature: STANDARD.encode(key.sign(&archive).to_bytes()),
            length: archive.len() as u64,
            notes: String::new(),
        },
    };
    fs::write(stage.join("archive"), archive)?;
    fs::write(stage.join("plan.json"), serde_json::to_vec(&plan)?)?;
    let mut wrong = plan.clone();
    wrong.release.version = other_channel.into();
    ensure!(
        con_update::spawn_helper(&wrong).is_err(),
        "Accepted another channel"
    );
    ensure!(
        !stage.join("ready").exists(),
        "Started an ineligible helper"
    );
    if matches!(scenario, Scenario::InterruptedRetry | Scenario::MixedRetry) {
        // The previous helper stopped after swapping the app, before the CLI.
        // Force the retry to fail on the second backup. Its rollback must
        // restore the original pair, never the intermediate app.
        fs::copy(root.join(app_name), stage.join(format!("{app_name}.old")))?;
        fs::write(root.join(app_name), &replacement)?;
        fs::write(stage.join("journal"), b"replacing")?;
        if scenario == Scenario::InterruptedRetry {
            fs::create_dir(stage.join(format!("{cli_name}.pending")))?;
        }
        if switching {
            ensure!(
                con_update::pending(&root).is_err(),
                "interrupted switch ignored"
            );
        } else {
            ensure!(
                con_update::pending(&root)?
                    .context("lost interrupted plan")?
                    .stage
                    == stage
            );
        }
    }
    if scenario == Scenario::Cancel {
        // A previous helper got consent but never completed. Consent must
        // not be reused when this process exits without confirming.
        fs::write(stage.join("commit"), b"apply")?;
    }
    let mut app = std::process::Command::new(root.join(con_update::binary_names()[0]))
        .arg("--hold-installation")
        .stdin(std::process::Stdio::null())
        .spawn()?;
    wait_for(|| root.join("live-app").exists())?;
    let running = con_update::hold_installation(&root)?;
    if scenario == Scenario::MixedRetry {
        ensure!(
            std::process::Command::new(root.join(app_name))
                .arg("--retry-interrupted")
                .status()?
                .success(),
            "new app failed to resume with old CLI"
        );
    } else if switching {
        if scenario != Scenario::InterruptedRetry {
            ensure!(
                con_update::pending(&root)?.is_none(),
                "unexpected automatic channel change"
            );
        }
        let recovered = con_update::recover_channel_switch(&root, &plan.release)?;
        ensure!(recovered.is_some() == (scenario == Scenario::InterruptedRetry));
        con_update::spawn_channel_helper(recovered.as_ref().unwrap_or(&plan), &plan.release)?;
    } else {
        con_update::spawn_helper(&plan)?;
    }
    std::thread::sleep(Duration::from_millis(250));
    for name in con_update::binary_names() {
        ensure!(
            fs::read(root.join(name))?
                == if matches!(scenario, Scenario::MixedRetry | Scenario::InterruptedRetry)
                    && name == app_name
                {
                    &replacement
                } else {
                    &original
                }
                .as_slice(),
            "replaced before exit"
        );
    }
    ensure!(
        !root.join("relaunched").exists(),
        "relaunched before authorization"
    );
    if !matches!(scenario, Scenario::Cancel | Scenario::MixedRetry) {
        con_update::authorize_exit(&plan)?;
    }
    drop(running);
    std::thread::sleep(Duration::from_millis(250));
    ensure!(
        !root.join("relaunched").exists(),
        "ignored another live instance"
    );
    if scenario == Scenario::EarlyFailure {
        fs::write(root.join("fail-startup"), b"fail")?;
    }
    fs::write(root.join("exit-app"), b"exit normally")?;
    ensure!(app.wait()?.success(), "old app did not exit normally");
    if scenario == Scenario::Cancel {
        wait_for(|| root.join(".con-update-result").is_file() && helper_finished(&stage))?;
        ensure!(
            !root.join("relaunched").exists(),
            "cancelled update relaunched"
        );
        ensure!(
            !stage.join("journal").exists(),
            "cancelled update started replacing"
        );
        if switching {
            ensure!(
                con_update::pending(&root)?.is_none(),
                "consent survived cancellation"
            );
        } else {
            ensure!(
                con_update::pending(&root)?
                    .context("lost cancelled plan")?
                    .stage
                    == stage
            );
        }
    } else {
        if scenario == Scenario::EarlyFailure {
            wait_for(|| {
                root.join("started-new").exists() && (!stage.exists() || helper_finished(&stage))
            })?;
            ensure!(
                stage.exists() && !stage.join("complete").exists(),
                "startup failure counted as success"
            );
        }
        wait_for(|| root.join("relaunched").exists() && helper_finished(&stage))?;
        if destination.is_some() {
            let expected_version = if installed {
                target
            } else {
                con_update::BUILD_VERSION
            };
            ensure!(
                fs::read_to_string(root.join("running-version"))? == expected_version,
                "relaunched the wrong version"
            );
            if scenario == Scenario::EarlyFailure {
                ensure!(
                    fs::read_to_string(root.join("started-new"))? == target,
                    "wrong version in failed launch"
                );
            }
        }
        let expected = if installed { "new" } else { "old" };
        let observed = fs::read_to_string(root.join("relaunched"))?;
        ensure!(
            observed == expected,
            "expected {expected} app, saw {observed}"
        );
    }
    let result = fs::read_to_string(root.join(".con-update-result"))?;
    let expected_message = match scenario {
        Scenario::Success | Scenario::MixedRetry => "Update installed",
        Scenario::Cancel => "cancelled",
        Scenario::InterruptedRetry | Scenario::CliBackupFailure => "Could not back up",
        Scenario::LaunchFailure | Scenario::EarlyFailure => "previous binaries were restored",
    };
    ensure!(
        result.contains(expected_message),
        "unexpected result: {result}"
    );
    ensure!(
        stage.join("complete").exists() == installed,
        "incorrect completion marker"
    );
    for name in [app_name, cli_name] {
        let expected = if installed { &replacement } else { &original };
        ensure!(
            &fs::read(root.join(name))? == expected,
            "unexpected bytes for {name}"
        );
    }
    ensure!(
        fs::read(root.join("preferences"))? == b"untouched",
        "unrelated data changed"
    );
    if switching && !installed {
        ensure!(
            con_update::pending(&root)?.is_none(),
            "failed channel choice leaked into routine updates"
        );
        ensure!(!stage.join("journal").exists(), "stale migration journal");
    }
    // On Windows the copied helper is briefly still mapped after relaunch.
    wait_for(|| fs::remove_dir_all(&root).is_ok())?;
    Ok(())
}

fn helper_finished(stage: &Path) -> bool {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(stage.join("helper.lock"))
        .is_ok_and(|file| file.try_lock().is_ok())
}
