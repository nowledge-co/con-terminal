use std::path::Path;

#[cfg(target_family = "unix")]
use std::os::unix::fs as unix_fs;

pub fn ensure_cli_shim() {
    if let Err(err) = ensure_cli_shim_inner() {
        log::warn!("con-cli shim: {err}");
    }
}

fn ensure_cli_shim_inner() -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|err| format!("could not resolve current executable: {err}"))?;
    let Some(macos_dir) = exe.parent() else {
        return Ok(());
    };
    if !is_app_bundle_macos_dir(macos_dir) {
        return Ok(());
    }

    let cli = macos_dir.join("con-cli");
    if !cli.is_file() {
        return Ok(());
    }
    if !is_installed_con_app_cli_target(&cli) {
        log::info!(
            "con-cli shim: not linking from transient app bundle at {}",
            cli.display()
        );
        return Ok(());
    }

    let Some(home) = dirs::home_dir() else {
        return Ok(());
    };
    let bin_dir = home.join(".local/bin");
    ensure_link(&bin_dir, &cli, is_installed_con_app_cli_target)
}

fn ensure_link(bin_dir: &Path, cli: &Path, managed: impl Fn(&Path) -> bool) -> Result<(), String> {
    let link = bin_dir.join("con-cli");

    match std::fs::symlink_metadata(&link) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            let target = std::fs::read_link(&link)
                .map_err(|err| format!("could not inspect {}: {err}", link.display()))?;
            if target == cli {
                return Ok(());
            }
            if !managed(&target) {
                log::info!(
                    "con-cli shim: preserving user-managed symlink at {} -> {}",
                    link.display(),
                    target.display()
                );
                return Ok(());
            }
            // Opening another channel is not consent to change the default CLI.
            // A temporarily missing helper during an update is not an uninstall.
            let Some(bundle) = target.ancestors().nth(3) else {
                return Ok(());
            };
            if !matches!(bundle.try_exists(), Ok(false)) {
                return Ok(());
            }
            let staged = bin_dir.join(format!(".con-cli-{}", uuid::Uuid::new_v4()));
            unix_fs::symlink(cli, &staged)
                .map_err(|err| format!("could not stage CLI link: {err}"))?;
            let result = match std::fs::read_link(&link) {
                Ok(current) if current == target => std::fs::rename(&staged, &link),
                _ => {
                    let _ = std::fs::remove_file(&staged);
                    return Ok(());
                }
            };
            if let Err(err) = result {
                let _ = std::fs::remove_file(&staged);
                return Err(format!("could not repair {}: {err}", link.display()));
            }
            return Ok(());
        }
        Ok(_) => {
            log::info!(
                "con-cli shim: preserving user-managed file at {}",
                link.display()
            );
            return Ok(());
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(format!("could not inspect {}: {err}", link.display()));
        }
    }

    std::fs::create_dir_all(bin_dir)
        .map_err(|err| format!("could not create {}: {err}", bin_dir.display()))?;
    unix_fs::symlink(cli, &link).map_err(|err| {
        format!(
            "could not link {} -> {}: {err}",
            link.display(),
            cli.display()
        )
    })?;
    log::info!(
        "con-cli shim: linked {} -> {}",
        link.display(),
        cli.display()
    );
    Ok(())
}

fn is_app_bundle_macos_dir(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some("MacOS")
        && path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            == Some("Contents")
        && path
            .parent()
            .and_then(Path::parent)
            .and_then(Path::extension)
            .and_then(|ext| ext.to_str())
            == Some("app")
}

fn is_con_app_cli_target(target: &Path) -> bool {
    if target.file_name().and_then(|name| name.to_str()) != Some("con-cli") {
        return false;
    }

    let Some(macos_dir) = target.parent() else {
        return false;
    };
    if !is_app_bundle_macos_dir(macos_dir) {
        return false;
    }

    // Keep ownership intentionally narrow. Sparkle/manual installs should
    // repair stale links to Con's own app bundles, but we must not replace a
    // user-managed symlink to another app that happens to ship `con-cli`.
    matches!(
        macos_dir
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|name| name.to_str()),
        Some("con.app" | "con Beta.app" | "con Dev.app")
    )
}

fn is_installed_con_app_cli_target(target: &Path) -> bool {
    if !is_con_app_cli_target(target) {
        return false;
    }

    let Some(app_bundle) = target
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
    else {
        return false;
    };

    // Only app bundles in normal install locations are considered managed.
    // A mounted DMG or copied test bundle with the same app name must not steal
    // ~/.local/bin/con-cli away from the installed app.
    app_bundle.starts_with("/Applications")
        || dirs::home_dir()
            .map(|home| app_bundle.starts_with(home.join("Applications")))
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_bundle_macos_dir_is_recognized() {
        assert!(is_app_bundle_macos_dir(Path::new(
            "/Applications/con Beta.app/Contents/MacOS"
        )));
        assert!(!is_app_bundle_macos_dir(Path::new("/tmp/target/release")));
    }

    #[test]
    fn only_con_app_cli_symlinks_are_managed() {
        assert!(is_con_app_cli_target(Path::new(
            "/Applications/con Beta.app/Contents/MacOS/con-cli"
        )));
        assert!(is_con_app_cli_target(Path::new(
            "/Applications/con Dev.app/Contents/MacOS/con-cli"
        )));
        assert!(!is_con_app_cli_target(Path::new(
            "/opt/homebrew/bin/con-cli"
        )));
        assert!(!is_con_app_cli_target(Path::new(
            "/Applications/Other.app/Contents/MacOS/other-cli"
        )));
        assert!(!is_con_app_cli_target(Path::new(
            "/Applications/Other.app/Contents/MacOS/con-cli"
        )));
    }

    #[test]
    fn only_installed_con_app_cli_symlinks_are_managed() {
        assert!(is_installed_con_app_cli_target(Path::new(
            "/Applications/con Beta.app/Contents/MacOS/con-cli"
        )));
        assert!(is_installed_con_app_cli_target(Path::new(
            "/Applications/con Dev.app/Contents/MacOS/con-cli"
        )));
        assert!(!is_installed_con_app_cli_target(Path::new(
            "/Volumes/con Beta/con Beta.app/Contents/MacOS/con-cli"
        )));
        assert!(!is_installed_con_app_cli_target(Path::new(
            "/tmp/con Beta.app/Contents/MacOS/con-cli"
        )));
    }

    #[test]
    fn launches_keep_the_installed_owner_until_its_bundle_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let link = bin.join("con-cli");
        let bundled = |name: &str| {
            let cli = dir.path().join(name).join("Contents/MacOS/con-cli");
            std::fs::create_dir_all(cli.parent().unwrap()).unwrap();
            std::fs::write(&cli, name).unwrap();
            cli
        };
        let stable = bundled("con.app");
        let beta = bundled("con Beta.app");
        let dev = bundled("con Dev.app");
        let launch = |cli: &Path| ensure_link(&bin, cli, is_con_app_cli_target).unwrap();
        launch(&beta);
        launch(&stable);
        launch(&dev);
        assert_eq!(std::fs::read_link(&link).unwrap(), beta);
        std::fs::remove_file(&beta).unwrap();
        launch(&stable);
        assert_eq!(std::fs::read_link(&link).unwrap(), beta);
        std::fs::remove_dir_all(dir.path().join("con Beta.app")).unwrap();
        launch(&stable);
        assert_eq!(std::fs::read_link(&link).unwrap(), stable);
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1);
    }

    #[test]
    fn user_owned_cli_survives_launch_even_if_its_target_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path();
        let link = bin.join("con-cli");
        let launch = || {
            ensure_link(
                bin,
                Path::new("/Applications/con.app/Contents/MacOS/con-cli"),
                is_con_app_cli_target,
            )
            .unwrap()
        };
        unix_fs::symlink("my-cli", &link).unwrap();
        launch();
        assert_eq!(std::fs::read_link(&link).unwrap(), Path::new("my-cli"));
        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, "personal wrapper").unwrap();
        launch();
        assert_eq!(std::fs::read_to_string(link).unwrap(), "personal wrapper");
    }
}
