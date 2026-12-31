use super::*;
use std::{
    process::{Command, Stdio},
    time::Instant,
};

fn validate(plan: &Prepared) -> Result<()> {
    ensure!(
        plan.root.is_absolute() && fs::canonicalize(&plan.root)? == plan.root,
        "Invalid installation root"
    );
    ensure!(
        plan.stage.parent() == Some(plan.root.as_path())
            && plan
                .stage
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s
                    .strip_prefix(".con-update-")
                    .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())),
        "Invalid update staging path"
    );
    ensure!(
        !plan.stage.is_symlink() && fs::canonicalize(&plan.stage)? == plan.stage,
        "Invalid update staging directory"
    );
    for name in binary_names() {
        ensure!(
            !plan.root.join(name).is_symlink()
                && plan.root.join(name).is_file()
                && !fs::metadata(plan.root.join(name))?.permissions().readonly(),
            "Installation changed; refusing update"
        );
    }
    Ok(())
}

fn reset_handoff(stage: &Path) -> Result<()> {
    for token in ["ready", "commit", "helper-error"] {
        match fs::remove_file(stage.join(token)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(e).with_context(|| format!("Could not reset update marker {token}"));
            }
        }
    }
    Ok(())
}

pub(super) fn marker(path: &Path, expected: &[u8]) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == expected.len() as u64)
        && fs::read(path).is_ok_and(|bytes| bytes == expected)
}

// Both processes derive these independently. A different signed archive or
// a different version must not inherit approval for the original download.
pub(super) fn receipt(plan: &Prepared, phase: &str) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&(
        phase,
        &plan.stage,
        &plan.release.version,
        &plan.release.signature,
        plan.release.length,
    ))?)
}

/// Launch a copy of the existing trusted companion, never code from an
/// unverified download. The caller may quit only after the helper acknowledges.
pub fn spawn_helper(plan: &Prepared) -> Result<()> {
    spawn(plan, None)
}

/// Only an explicit choice of the exact release from the opposite channel
/// can take this path. The consent is never read from a saved plan.
pub fn spawn_channel_helper(plan: &Prepared, approved: &Release) -> Result<()> {
    ensure!(
        plan.release == *approved,
        "The selected release has changed"
    );
    spawn(plan, Some(approved))
}

pub(super) fn allow_switch(release: &Release, running: &str) -> Result<()> {
    let (current, installed) = desktop_version(running)?;
    let (next, target) = desktop_version(&release.version)?;
    ensure!(
        installed != target && next > current,
        "Expected a newer release on the other channel"
    );
    Ok(())
}

fn spawn(plan: &Prepared, approved: Option<&Release>) -> Result<()> {
    validate(plan)?;
    if let Some(release) = approved {
        allow_switch(release, BUILD_VERSION)?;
    } else {
        ensure!(
            eligible_plan(plan, BUILD_VERSION)?,
            "Update no longer applies"
        );
    }
    let expected = receipt(plan, "ready")?;
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(plan.stage.join("helper.lock"))?;
    guard
        .try_lock()
        .context("This update is already waiting for con to close")?;
    reset_handoff(&plan.stage)?;
    drop(guard);
    let helper = plan.stage.join(if cfg!(windows) {
        "helper.exe"
    } else {
        "helper"
    });
    fs::copy(plan.root.join(binary_names()[1]), &helper)?;
    let mut command = Command::new(helper);
    command
        .arg("+update-helper")
        .arg(plan.stage.join("plan.json"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(approved) = approved {
        command.arg(&approved.version).arg(&approved.signature);
    } else if desktop_version(&plan.release.version)? == desktop_version(BUILD_VERSION)? {
        // The app was replaced first. The installed CLI can still belong to
        // the previous channel, so identify this exact interrupted target.
        command
            .arg("retry")
            .arg(&plan.release.version)
            .arg(&plan.release.signature);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().context("Could not start update helper")?;
    let started = Instant::now();
    loop {
        if marker(&plan.stage.join("ready"), &expected) {
            return Ok(());
        }
        if let Some(status) = child.try_wait()? {
            if let Ok(message) = fs::read_to_string(plan.stage.join("helper-error")) {
                bail!("{message}");
            }
            bail!("Update helper stopped before handoff: {status}");
        }
        ensure!(
            started.elapsed() < Duration::from_secs(15),
            "Update helper did not acknowledge; con remains open"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn run_helper(path: &Path) -> Result<()> {
    run_helper_with_choice(path, None)
}

enum Choice<'a> {
    Switch(&'a str, &'a str),
    Retry(&'a str, &'a str),
}

fn check_choice(plan: &Prepared, running: &str, choice: Choice<'_>) -> Result<()> {
    let (Choice::Switch(version, signature) | Choice::Retry(version, signature)) = choice;
    ensure!(
        plan.release.version == version && plan.release.signature == signature,
        "Update does not match the selected release"
    );
    if matches!(choice, Choice::Retry(..)) {
        ensure!(
            marker(&plan.stage.join("journal"), b"replacing")
                && !plan.stage.join("complete").exists(),
            "No interrupted update to retry"
        );
        if eligible_plan(plan, running).unwrap_or(false) {
            return Ok(());
        }
    }
    allow_switch(&plan.release, running)
}

/// Parse only the private helper arguments following the plan path.
pub fn run_helper_args(path: &Path, args: &[std::ffi::OsString]) -> Result<()> {
    match args {
        [] => run_helper(path),
        [version, signature] => run_helper_with_choice(
            path,
            Some(Choice::Switch(
                version.to_str().context("Invalid target version")?,
                signature.to_str().context("Invalid target signature")?,
            )),
        ),
        [mode, version, signature] if mode == "retry" => run_helper_with_choice(
            path,
            Some(Choice::Retry(
                version.to_str().context("Invalid retry version")?,
                signature.to_str().context("Invalid retry signature")?,
            )),
        ),
        _ => bail!("Invalid update helper arguments"),
    }
}

fn run_helper_with_choice(path: &Path, choice: Option<Choice<'_>>) -> Result<()> {
    let plan: Prepared = serde_json::from_slice(&fs::read(path)?)?;
    validate(&plan)?;
    ensure!(
        path == plan.stage.join("plan.json"),
        "Unexpected update plan"
    );
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(plan.stage.join("helper.lock"))?;
    guard
        .try_lock()
        .context("Another helper owns this update")?;
    if let Some(choice) = choice {
        check_choice(&plan, BUILD_VERSION, choice)?;
    } else {
        ensure!(
            eligible_plan(&plan, BUILD_VERSION)?,
            "Update no longer applies to the installed helper"
        );
    }
    let mut restart = false;
    let result = apply_after_exit(&plan, PUBLIC_KEY, Duration::from_secs(120), &mut restart);
    let message = match &result {
        Ok(()) => "Update installed".to_owned(),
        Err(error) => format!(
            "Update could not finish: {error:#}. Recovery files were retained; retry from Settings."
        ),
    };
    if result.is_err() {
        let _ = durable_write(&plan.stage.join("helper-error"), message.as_bytes());
    }
    let _ = durable_write(&plan.root.join(".con-update-result"), message.as_bytes());
    // A prior interrupted attempt can leave a journal. Only this attempt's
    // successful installation or completed rollback may request a restart.
    if restart {
        let launch = launch_app(&plan.root).and_then(|mut child| {
            if result.is_ok() {
                check_initial_exit(&mut child)?;
            }
            Ok(())
        });
        if let Err(error) = launch {
            // A failed replacement already rolled back. Never restore or
            // retry a second time if the original binary itself cannot run.
            let recovery = if result.is_ok() {
                restore_after_launch_failure(&plan.root, &plan.stage, &error)
            } else {
                Err(error.context("Could not restart the previous application"))
            };
            if let Err(failure) = recovery {
                let message = format!("Update recovery needs attention. {failure:#}");
                let _ = durable_write(&plan.root.join(".con-update-result"), message.as_bytes());
                let _ = durable_write(&plan.stage.join("helper-error"), message.as_bytes());
                return Err(failure);
            }
            bail!("The new application failed to start. Previous binaries restored.")
        }
    }
    result
}

// Only the detached helper waits, retaining helper.lock so the app's
// startup scan cannot discard the originals during this interval.
fn check_initial_exit(child: &mut std::process::Child) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        match child.try_wait() {
            Ok(Some(status)) => {
                ensure!(status.success(), "con exited during startup ({status})");
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            // A failed observation does not establish that the app exited.
            Err(_) => break,
        }
    }
    Ok(())
}

fn launch_app(root: &Path) -> Result<std::process::Child> {
    Command::new(root.join(binary_names()[0]))
        .current_dir(dirs::home_dir().unwrap_or_else(|| root.to_owned()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not launch con")
}

fn restore_after_launch_failure(root: &Path, stage: &Path, error: &anyhow::Error) -> Result<()> {
    // Prevent cleanup of the only backups even if another instance holds
    // the installation lock, or the helper exits partway through rollback.
    fs::remove_file(stage.join("complete")).context("Could not mark update for recovery")?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(root.join(".con-update.lock"))?;
    lock.try_lock()
        .context("Could not lock installation for launch-failure recovery")?;
    rollback(root, stage).context("Could not restore the previous binaries")?;
    fs::remove_file(stage.join("journal")).context("Could not finish launch recovery")?;
    let message = format!(
        "The new application could not start ({error:#}). The previous binaries were restored."
    );
    let _ = durable_write(&root.join(".con-update-result"), message.as_bytes());
    drop(lock);
    launch_app(root)
        .map(|_| ())
        .context("Previous binaries restored. Open con manually")
}

fn apply_after_exit(plan: &Prepared, key: &str, wait: Duration, restart: &mut bool) -> Result<()> {
    // Re-read and verify signed bytes after handoff; stage files are not trusted
    // just because a prior process verified them.
    let bytes = read_archive(plan)?;
    verify(&bytes, &plan.release, key)?;
    let verified = plan.stage.join("verified");
    if verified.exists() {
        fs::remove_dir_all(&verified)?;
    }
    fs::create_dir(&verified)?;
    extract(&bytes, &verified)?;
    validate_identity(&verified, &plan.release)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(plan.root.join(".con-update.lock"))?;
    durable_write(&plan.stage.join("ready"), &receipt(plan, "ready")?)?;
    let started = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) => {}
            Err(error) => return Err(error.into()),
        }
        ensure!(
            started.elapsed() < wait,
            "Other con instances are still open; no files were replaced"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    // Only the authenticated app exit authorizes replacement. A caller that
    // failed/cancelled handoff leaves no commit token.
    ensure!(
        marker(&plan.stage.join("commit"), &receipt(plan, "apply")?),
        "Update handoff was cancelled"
    );
    recover(&plan.root, &plan.stage)?;
    let _ = fs::remove_file(plan.stage.join("rollback-failed"));
    replace_pair(&plan.root, &plan.stage, &verified, restart)?;
    Ok(())
}

/// Recoverable two-file transaction. The write-ahead marker and backups survive
/// helper interruption. No unrelated installation files are removed.
fn replace_pair(root: &Path, stage: &Path, verified: &Path, restart: &mut bool) -> Result<()> {
    durable_write(&stage.join("journal"), b"replacing")?;
    let result = (|| {
        for name in binary_names() {
            let current = root.join(name);
            let backup = stage.join(format!("{name}.old"));
            let pending = stage.join(format!("{name}.pending"));
            fs::copy(&current, &pending).with_context(|| format!("Could not back up {name}"))?;
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&pending)?
                .sync_all()?;
            fs::rename(pending, &backup)?;
            fs::rename(verified.join(name), &current)?;
        }
        #[cfg(unix)]
        File::open(root)?.sync_all()?;
        durable_write(&stage.join("complete"), b"complete")?;
        Ok(())
    })();
    if result.is_err()
        && let Err(error) = rollback(root, stage)
    {
        fs::write(stage.join("rollback-failed"), format!("{error:#}"))?;
        return Err(error.context(
            "Could not restore installation; backups retained in update staging directory",
        ));
    }
    if result.is_err() {
        // Rollback consumed all backups. A stale journal would now block
        // normal checks in the restored installation on the other channel.
        fs::remove_file(stage.join("journal")).context("Could not finish rollback")?;
    }
    *restart = true;
    result
}

pub fn rollback(root: &Path, stage: &Path) -> Result<()> {
    for name in binary_names().into_iter().rev() {
        let backup = stage.join(format!("{name}.old"));
        if backup.exists() {
            let current = root.join(name);
            fs::rename(backup, current)?;
        }
    }
    Ok(())
}

/// Called before new downloads. A partial previous transaction must be recovered
/// under the same exclusive lock before any replacement is attempted.
fn recover(root: &Path, stage: &Path) -> Result<()> {
    ensure!(
        stage.parent() == Some(root) && !stage.is_symlink(),
        "Invalid recovery staging"
    );
    // Only the current, re-verified plan can authorize recovery. Never scan
    // similarly named directories and treat their backups as executable code.
    if stage.join("journal").exists() && !stage.join("complete").exists() {
        rollback(root, stage)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocked_launch_recovery_preserves_previous_pair_for_the_next_helper() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let stage = root.join("stage");
        let verified = stage.join("verified");
        fs::create_dir_all(&verified).unwrap();
        for name in binary_names() {
            fs::write(root.join(name), "old").unwrap();
            fs::write(verified.join(name), "new").unwrap();
        }
        replace_pair(root, &stage, &verified, &mut false).unwrap();
        let running = hold_installation(root).unwrap();
        let error = restore_after_launch_failure(root, &stage, &anyhow::anyhow!("could not start"))
            .unwrap_err();
        assert!(error.to_string().contains("lock installation"));
        assert!(!stage.join("complete").exists());
        for name in binary_names() {
            assert_eq!(fs::read(root.join(name)).unwrap(), b"new");
            assert_eq!(fs::read(stage.join(format!("{name}.old"))).unwrap(), b"old");
        }
        drop(running);
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .open(root.join(".con-update.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        recover(root, &stage).unwrap();
        for name in binary_names() {
            assert_eq!(fs::read(root.join(name)).unwrap(), b"old");
        }
    }

    #[test]
    fn second_file_failure_restores_both_originals() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let stage = root.join("stage");
        let verified = stage.join("verified");
        fs::create_dir_all(&verified).unwrap();
        for name in binary_names() {
            fs::write(root.join(name), format!("old {name}")).unwrap();
        }
        fs::write(verified.join(binary_names()[0]), "new").unwrap();
        assert!(replace_pair(root, &stage, &verified, &mut false).is_err());
        for name in binary_names() {
            assert_eq!(
                fs::read_to_string(root.join(name)).unwrap(),
                format!("old {name}")
            );
        }
    }
    #[test]
    fn partial_journal_recovers_and_success_preserves_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let stage = root.join(".con-update-test");
        let verified = stage.join("verified");
        fs::create_dir_all(&verified).unwrap();
        for name in binary_names() {
            fs::write(root.join(name), "old").unwrap();
            fs::write(verified.join(name), "new").unwrap();
        }
        fs::write(root.join("preferences"), "keep").unwrap();
        fs::rename(
            root.join(binary_names()[0]),
            stage.join(format!("{}.old", binary_names()[0])),
        )
        .unwrap();
        fs::write(stage.join("journal"), "replacing").unwrap();
        recover(root, &stage).unwrap();
        assert_eq!(
            fs::read_to_string(root.join(binary_names()[0])).unwrap(),
            "old"
        );
        replace_pair(root, &stage, &verified, &mut false).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("preferences")).unwrap(),
            "keep"
        );
        recover(root, &stage).unwrap();
        for name in binary_names() {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "new");
        }
    }
}

#[cfg(test)]
mod handoff_tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    fn signed_fixture() -> (tempfile::TempDir, Prepared, String) {
        signed_version("0.1.0-beta.174")
    }

    fn signed_version(version: &str) -> (tempfile::TempDir, Prepared, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let stage = root.join(format!(".con-update-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&stage).unwrap();
        for name in binary_names() {
            fs::write(root.join(name), format!("old {name}")).unwrap();
        }
        let bytes = crate::tests::versioned_archive(false, cfg!(windows), version);
        let key = SigningKey::from_bytes(&[31; 32]);
        let public = STANDARD.encode(key.verifying_key().to_bytes());
        let release = Release {
            version: version.into(),
            url: "https://example.com/archive".into(),
            signature: STANDARD.encode(key.sign(&bytes).to_bytes()),
            length: bytes.len() as u64,
            notes: String::new(),
        };
        fs::write(stage.join("archive"), bytes).unwrap();
        let plan = Prepared {
            root: root.clone(),
            stage: stage.clone(),
            release,
        };
        (dir, plan, public)
    }

    #[test]
    fn signed_stable_switch_requires_consent_and_recovers_a_split_install() {
        let (_dir, plan, key) = signed_version("1.0.0");
        let beta = "0.1.0-beta.256";
        validate(&plan).unwrap();
        assert!(eligible_plan(&plan, beta).is_err());
        let approve = || Choice::Switch("1.0.0", &plan.release.signature);
        check_choice(&plan, beta, approve()).unwrap();
        durable_write(
            &plan.stage.join("plan.json"),
            &serde_json::to_vec(&plan).unwrap(),
        )
        .unwrap();
        let [app, cli] = binary_names();
        // Power loss after the new app lands, before the CLI is replaced.
        durable_write(&plan.stage.join("journal"), b"replacing").unwrap();
        fs::copy(plan.root.join(app), plan.stage.join(format!("{app}.old"))).unwrap();
        fs::write(plan.root.join(app), format!("new {app}")).unwrap();
        assert!(pending_for(&plan.root, beta, &key).is_err());
        let recovered = recover_switch_for(&plan.root, &plan.release, beta, &key)
            .unwrap()
            .unwrap();
        check_choice(&recovered, beta, approve()).unwrap();
        durable_write(
            &plan.stage.join("commit"),
            &receipt(&recovered, "apply").unwrap(),
        )
        .unwrap();
        let mut restart = false;
        apply_after_exit(&recovered, &key, Duration::from_secs(5), &mut restart).unwrap();
        assert!(restart);
        for name in [app, cli] {
            assert_eq!(
                fs::read_to_string(plan.root.join(name)).unwrap(),
                format!("new {name}")
            );
            assert_eq!(
                fs::read_to_string(plan.stage.join(format!("{name}.old"))).unwrap(),
                format!("old {name}")
            );
        }
    }

    #[test]
    fn mixed_retry_requires_an_interruption_and_never_downgrades() {
        let (_dir, mut plan, _) = signed_fixture();
        plan.release.version = "1.0.0".into();
        let retry = || Choice::Retry("1.0.0", &plan.release.signature);
        let beta = "0.1.0-beta.173";
        assert!(check_choice(&plan, beta, retry()).is_err());
        fs::write(plan.stage.join("journal"), "replacing").unwrap();
        assert!(check_choice(&plan, beta, retry()).is_ok());
        assert!(check_choice(&plan, "1.0.0", retry()).is_ok());
        assert!(check_choice(&plan, "1.1.0-beta.1", retry()).is_err());
        assert!(check_choice(&plan, "1.0.1", retry()).is_err());
        assert!(check_choice(&plan, beta, Choice::Retry("1.0.0", "changed")).is_err());
        fs::write(plan.stage.join("complete"), "complete").unwrap();
        assert!(check_choice(&plan, beta, retry()).is_err());
    }

    #[test]
    fn consent_is_bound_to_an_exact_newer_opposite_channel_release() {
        let (_dir, mut plan, _) = signed_fixture();
        plan.release.version = "1.0.0".into();
        assert!(allow_switch(&plan.release, "1.0.0-beta.9").is_ok());
        for running in ["1.1.0-beta.1", "0.9.0", "0.9.0-rc.1"] {
            assert!(allow_switch(&plan.release, running).is_err());
        }
        let approved = plan.release.clone();
        durable_write(&plan.stage.join("ready"), &receipt(&plan, "ready").unwrap()).unwrap();
        plan.release.signature = STANDARD.encode([12; 64]);
        assert!(spawn_channel_helper(&plan, &approved).is_err());
        assert!(authorize_exit(&plan).is_err());
        assert!(!plan.stage.join("commit").exists());
    }

    #[test]
    fn another_signed_payload_cannot_reuse_a_commit() {
        let (_dir, plan, key) = signed_fixture();
        let mut other = plan.clone();
        other.release.signature = STANDARD.encode([12; 64]);
        durable_write(
            &plan.stage.join("commit"),
            &receipt(&other, "apply").unwrap(),
        )
        .unwrap();
        let mut restart = false;
        assert!(
            apply_after_exit(&plan, &key, Duration::ZERO, &mut restart)
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
        assert!(!restart && !plan.stage.join("journal").exists());
    }

    #[test]
    fn stale_markers_must_be_cleared_before_another_handoff() {
        let (_dir, plan, _) = signed_fixture();
        fs::create_dir(plan.stage.join("commit")).unwrap();
        assert!(reset_handoff(&plan.stage).is_err());
        fs::remove_dir(plan.stage.join("commit")).unwrap();
        fs::write(plan.stage.join("ready"), b"").unwrap();
        assert!(authorize_exit(&plan).is_err());
        fs::write(plan.stage.join("commit"), b"apply").unwrap();
        reset_handoff(&plan.stage).unwrap();
        assert!(!plan.stage.join("commit").exists());
        assert!(!plan.stage.join("ready").exists());
    }

    #[test]
    fn cancelled_or_timed_out_retry_cannot_restart_from_a_previous_journal() {
        let (_dir, plan, key) = signed_fixture();
        fs::write(plan.stage.join("journal"), "replacing").unwrap();
        let mut restart = false;
        for token in [None, Some(""), Some("wrong")] {
            if let Some(value) = token {
                fs::write(plan.stage.join("commit"), value).unwrap();
            }
            let error = apply_after_exit(&plan, &key, Duration::ZERO, &mut restart).unwrap_err();
            assert!(error.to_string().contains("cancelled"));
            assert!(!restart);
        }
        let _running = hold_installation(&plan.root).unwrap();
        authorize_exit(&plan).unwrap();
        let error = apply_after_exit(&plan, &key, Duration::ZERO, &mut restart).unwrap_err();
        assert!(error.to_string().contains("still open"));
        assert!(!restart);
        for name in binary_names() {
            assert_eq!(
                fs::read_to_string(plan.root.join(name)).unwrap(),
                format!("old {name}")
            );
        }
    }

    #[test]
    fn signed_update_rolls_back_before_retrying_the_same_archive() {
        let (_dir, plan, key) = signed_fixture();
        let [app, cli] = binary_names();
        // The app has been replaced by the time the helper tries to back up the CLI.
        let obstacle = plan.stage.join(format!("{cli}.pending"));
        fs::create_dir(&obstacle).unwrap();
        durable_write(
            &plan.stage.join("commit"),
            &receipt(&plan, "apply").unwrap(),
        )
        .unwrap();
        let error = apply_after_exit(&plan, &key, Duration::from_secs(5), &mut false).unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("Could not back up {cli}"))
        );
        assert!(!plan.stage.join("journal").exists());
        assert!(!plan.stage.join("complete").exists());
        for name in [app, cli] {
            assert_eq!(
                fs::read_to_string(plan.root.join(name)).unwrap(),
                format!("old {name}")
            );
        }
        fs::remove_dir(obstacle).unwrap();
        apply_after_exit(&plan, &key, Duration::from_secs(5), &mut false).unwrap();
        assert!(plan.stage.join("complete").is_file());
        for name in [app, cli] {
            assert_eq!(
                fs::read_to_string(plan.root.join(name)).unwrap(),
                format!("new {name}")
            );
        }
    }

    #[test]
    fn signed_handoff_waits_for_running_apps_then_installs_both_files() {
        let (_dir, plan, public) = signed_fixture();
        let root = plan.root.clone();
        let stage = plan.stage.clone();
        let running = hold_installation(&root).unwrap();
        let approved = plan.clone();
        let worker = std::thread::spawn(move || {
            apply_after_exit(&plan, &public, Duration::from_secs(5), &mut false)
        });
        let start = Instant::now();
        while !stage.join("ready").exists() {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(10));
        }
        for name in binary_names() {
            assert_eq!(
                fs::read_to_string(root.join(name)).unwrap(),
                format!("old {name}")
            );
        }
        authorize_exit(&approved).unwrap();
        drop(running);
        worker.join().unwrap().unwrap();
        for name in binary_names() {
            assert_eq!(
                fs::read_to_string(root.join(name)).unwrap(),
                format!("new {name}")
            );
        }
        assert!(stage.join("complete").exists());
    }
    #[test]
    fn invalid_signature_cannot_acknowledge_or_modify_installation() {
        let dir = tempfile::tempdir().unwrap();
        let stage = dir.path().join(".con-update-fixture");
        fs::create_dir(&stage).unwrap();
        fs::write(stage.join("archive"), b"changed").unwrap();
        let plan = Prepared {
            root: dir.path().to_owned(),
            stage: stage.clone(),
            release: Release {
                version: "0.1.0-beta.174".into(),
                url: String::new(),
                signature: STANDARD.encode([0; 64]),
                length: 7,
                notes: String::new(),
            },
        };
        assert!(
            apply_after_exit(
                &plan,
                &STANDARD.encode([0; 32]),
                Duration::from_millis(1),
                &mut false
            )
            .is_err()
        );
        assert!(!stage.join("ready").exists());
        assert!(!stage.join("journal").exists());
    }
}
