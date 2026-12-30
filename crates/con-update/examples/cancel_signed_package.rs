//! Offline, host-native check of a real signed portable package. Never launch
//! downloaded code. Only copies of this fixture run in the temporary install.
use anyhow::{Context, Result, ensure};
use con_update::{Prepared, binary_names};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|s| s == "+update-helper") {
        return con_update::run_helper_args(
            Path::new(args.get(2).context("missing plan")?),
            &args[3..],
        );
    }
    ensure!(args.len() == 3, "expected an appcast and its local archive");
    let platform = if cfg!(windows) { "windows" } else { "linux" };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        a => a,
    };
    let release = con_update::parse_feed(&fs::read_to_string(&args[1])?, platform, arch)?;
    let bytes = fs::read(&args[2])?;
    let verify_start = Instant::now();
    con_update::verify(&bytes, &release, con_update::PUBLIC_KEY)?;
    println!("Archive signature checked in {:?}", verify_start.elapsed());
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let stage = root.join(format!(".con-update-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage)?;
    let exe = std::env::current_exe()?;
    for name in binary_names() {
        fs::copy(&exe, root.join(name))?;
    }
    let plan = Prepared {
        root,
        stage,
        release,
    };
    fs::write(plan.stage.join("archive"), bytes)?;
    fs::write(plan.stage.join("plan.json"), serde_json::to_vec(&plan)?)?;
    let lock = con_update::hold_installation(&plan.root)?;
    let started = Instant::now();
    con_update::spawn_channel_helper(&plan, &plan.release)?;
    println!("Helper verified and unpacked in {:?}", started.elapsed());
    con_update::validate_identity(&plan.stage.join("verified"), &plan.release)?;
    // Simulate a cancelled shutdown by withholding the commit receipt.
    drop(lock);
    let start = Instant::now();
    let result = plan.root.join(".con-update-result");
    while !result.exists()
        || fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(plan.stage.join("helper.lock"))?
            .try_lock()
            .is_err()
    {
        ensure!(
            start.elapsed() < Duration::from_secs(15),
            "helper did not exit"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    ensure!(fs::read_to_string(result)?.contains("handoff was cancelled"));
    ensure!(!plan.stage.join("journal").exists());
    let original = fs::read(exe)?;
    for name in binary_names() {
        ensure!(fs::read(plan.root.join(name))? == original);
    }
    ensure!(con_update::pending(&plan.root)?.is_none());
    println!(
        "PASS: {} {platform} {arch} verified, extracted and cancelled",
        plan.release.version
    );
    temp.close()?;
    Ok(())
}
