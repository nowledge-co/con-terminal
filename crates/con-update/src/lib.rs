//! Signed portable updates. No scripts, package-manager writes, or process killing.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

mod transaction;
pub use transaction::{run_helper, run_helper_args, spawn_channel_helper, spawn_helper};

pub const PUBLIC_KEY: &str = match option_env!("CON_SPARKLE_PUBLIC_ED_KEY") {
    Some(key) => key,
    None => "",
};
pub const BUILD_VERSION: &str = match option_env!("CON_RELEASE_VERSION") {
    Some(version) => version,
    None => "0.1.0",
};
pub const MAX_ARCHIVE: u64 = 1024 * 1024 * 1024;
const SPARKLE: &str = "http://www.andymatuschak.org/xml-namespaces/sparkle";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub signature: String,
    pub length: u64,
    pub notes: String,
}

/// Parse fields from the same item, never combine a version with another item's URL.
pub fn parse_feed(xml: &str, platform: &str, arch: &str) -> Result<Release> {
    ensure!(
        matches!(platform, "windows" | "linux"),
        "Unsupported portable update platform"
    );
    read_item(xml, platform, arch)
}

fn read_item(xml: &str, platform: &str, arch: &str) -> Result<Release> {
    ensure!(xml.len() <= 2 * 1024 * 1024, "Update feed is too large");
    let document = roxmltree::Document::parse(xml)?;
    let channel = document
        .root_element()
        .children()
        .find(|n| n.has_tag_name("channel"))
        .context("Missing update channel")?;
    let item = channel
        .children()
        .find(|n| n.has_tag_name("item"))
        .context("Missing update item")?;
    let text = |name| {
        item.children()
            .find(|n| n.has_tag_name((SPARKLE, name)))
            .and_then(|n| n.text())
    };
    let version = text("shortVersionString")
        .context("Missing update version")?
        .trim()
        .to_owned();
    semver::Version::parse(version.trim_start_matches('v'))?;
    let enclosure = item
        .children()
        .find(|n| n.has_tag_name("enclosure"))
        .context("Missing update archive")?;
    let url = enclosure
        .attribute("url")
        .context("Missing archive URL")?
        .to_owned();
    let parsed = url::Url::parse(&url)?;
    ensure!(
        parsed.scheme() == "https" && parsed.username().is_empty() && parsed.password().is_none(),
        "Update archive requires HTTPS"
    );
    let suffix = match platform {
        "macos" => format!("-macos-{arch}.dmg"),
        "windows" => format!("-windows-{arch}.zip"),
        "linux" => format!("-linux-{arch}.tar.gz"),
        _ => bail!("Unsupported portable update platform"),
    };
    ensure!(
        parsed.path().ends_with(&suffix),
        "Archive platform does not match this installation"
    );
    let signature = enclosure
        .attribute((SPARKLE, "edSignature"))
        .context("Missing update signature")?
        .to_owned();
    ensure!(
        STANDARD.decode(&signature)?.len() == 64,
        "Invalid update signature"
    );
    let length: u64 = enclosure
        .attribute("length")
        .context("Missing archive length")?
        .parse()?;
    ensure!(
        length > 0 && length <= MAX_ARCHIVE,
        "Invalid archive length"
    );
    let notes = item
        .children()
        .find(|n| n.has_tag_name("description"))
        .and_then(|n| n.text())
        .unwrap_or_default()
        .to_owned();
    Ok(Release {
        version,
        url,
        signature,
        length,
        notes,
    })
}

fn desktop_version(value: &str) -> Result<(semver::Version, &'static str)> {
    let version = semver::Version::parse(value.strip_prefix('v').unwrap_or(value))?;
    ensure!(
        version.build.is_empty(),
        "Unexpected release build metadata"
    );
    let channel = if version.pre.is_empty() {
        "stable"
    } else {
        ensure!(
            version
                .pre
                .as_str()
                .strip_prefix("beta.")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
            "Unsupported desktop release channel"
        );
        "beta"
    };
    Ok((version, channel))
}

/// A read-only comparison. Never return an installable release to this caller.
#[derive(Debug)]
pub struct ChannelPreview {
    pub macos_dmg: Option<String>,
    pub version: String,
    pub newer: bool,
    pub notes: Vec<NoteBlock>,
}

pub fn preview_channel(
    xml: &str,
    platform: &str,
    arch: &str,
    running: &str,
    requested: &str,
) -> Result<ChannelPreview> {
    let item = read_item(xml, platform, arch)?;
    // Sparkle shortVersionString omits the prerelease suffix on macOS.
    // The release tag carries the full semver on every platform.
    let url = reqwest::Url::parse(&item.url)?;
    let (tag, file) = url
        .path()
        .strip_prefix("/nowledge-co/con-terminal/releases/download/v")
        .and_then(|rest| rest.split_once('/'))
        .context("Missing desktop release tag")?;
    ensure!(
        url.host_str() == Some("github.com")
            && !file.contains('/')
            && file.contains(&format!("-{tag}-{platform}-")),
        "Unexpected release asset"
    );
    let (candidate, target) = desktop_version(tag)?;
    let (current, installed) = desktop_version(running)?;
    ensure!(
        target == requested && installed != target,
        "Unexpected preview channel"
    );
    let marketing = format!(
        "{}.{}.{}",
        candidate.major, candidate.minor, candidate.patch
    );
    ensure!(
        item.version == tag || (platform == "macos" && item.version == marketing),
        "Conflicting release versions"
    );
    let macos_dmg = if platform == "macos" {
        let app = if target == "beta" { "con-Beta" } else { "con" };
        ensure!(
            matches!(arch, "arm64" | "x86_64"),
            "Unknown Mac architecture"
        );
        let expected = format!(
            "https://github.com/nowledge-co/con-terminal/releases/download/v{tag}/{app}-{tag}-macos-{arch}.dmg"
        );
        ensure!(item.url == expected, "Unexpected Mac installer");
        (candidate > current).then_some(expected)
    } else {
        None
    };
    Ok(ChannelPreview {
        macos_dmg,
        version: tag.to_owned(),
        newer: candidate > current,
        notes: notes_blocks(&item.notes),
    })
}

/// A normal feed check never authorizes a channel migration.
pub fn routine_upgrade(candidate: &str, running: &str) -> Result<bool> {
    let (next, target) = desktop_version(candidate)?;
    let (current, installed) = desktop_version(running)?;
    ensure!(
        target == installed,
        "The update feed does not match the installed channel"
    );
    Ok(next > current)
}

fn eligible_plan(plan: &Prepared, running: &str) -> Result<bool> {
    // A crash between the two replacements may leave one binary at the target.
    // Only that exact version can be retried. A journal cannot permit a downgrade.
    let newer = routine_upgrade(&plan.release.version, running)?;
    Ok(newer
        || (plan.stage.join("journal").exists()
            && !plan.stage.join("complete").exists()
            && desktop_version(&plan.release.version)?.0 == desktop_version(running)?.0))
}

pub fn verify(bytes: &[u8], release: &Release, key: &str) -> Result<()> {
    ensure!(release.length <= MAX_ARCHIVE, "Update archive is too large");
    ensure!(
        bytes.len() as u64 == release.length,
        "Incomplete update download"
    );
    let key: [u8; 32] = STANDARD
        .decode(key.trim())
        .context("Update signing key is unavailable")?
        .try_into()
        .map_err(|_| anyhow::anyhow!("Invalid update signing key"))?;
    let signature = Signature::from_slice(&STANDARD.decode(&release.signature)?)?;
    VerifyingKey::from_bytes(&key)?
        .verify_strict(bytes, &signature)
        .context("Update signature verification failed")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installation {
    Direct(PathBuf),
    Managed(&'static str),
}

/// Existing per-user script installs migrate without re-installing. Unknown,
/// symlinked, system and package-manager layouts are never silently adopted.
pub fn installation(
    exe: &Path,
    home: &Path,
    local_app_data: Option<&Path>,
    flatpak: bool,
) -> Installation {
    if flatpak {
        return Installation::Managed("Update con through your software manager or Flatpak.");
    }
    let Some(root) = exe.parent() else {
        return Installation::Managed("Update con using its original installation method.");
    };
    let allowed = con_paths::portable_installation_dir(home, local_app_data);
    let canonical = fs::canonicalize(root).ok();
    let expected = allowed.as_ref().and_then(|p| fs::canonicalize(p).ok());
    let redirected = root.ancestors().any(Path::is_symlink);
    if canonical.is_some() && canonical == expected && !exe.is_symlink() && !redirected {
        Installation::Direct(canonical.unwrap())
    } else {
        Installation::Managed("Update con using its original installation method.")
    }
}

pub fn host_installation() -> Installation {
    let home = dirs::home_dir().unwrap_or_default();
    installation(
        &std::env::current_exe().unwrap_or_default(),
        &home,
        std::env::var_os("LOCALAPPDATA").as_deref().map(Path::new),
        std::env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists(),
    )
}

pub fn binary_names() -> [&'static str; 2] {
    if cfg!(target_os = "windows") {
        ["con-app.exe", "con-cli.exe"]
    } else {
        ["con", "con-cli"]
    }
}

/// Held for the lifetime of each application instance. The helper waits for all
/// updated clients sharing this installation; it never terminates another app.
pub fn hold_installation(root: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(".con-update.lock"))?;
    file.lock_shared()?;
    Ok(file)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prepared {
    pub root: PathBuf,
    pub stage: PathBuf,
    pub release: Release,
}

/// Unique private staging on the destination filesystem; no live files change.
pub async fn prepare(
    root: &Path,
    release: Release,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<Prepared> {
    ensure!(
        routine_upgrade(&release.version, BUILD_VERSION)?,
        "Update is already installed or older"
    );
    prepare_with_key(
        root,
        release,
        cancel,
        progress,
        PUBLIC_KEY,
        BUILD_VERSION,
        false,
    )
    .await
}

/// Explicitly stage a selected newer release on the other channel. Download
/// consent does not authorize restart or replacement.
pub async fn prepare_channel_switch(
    root: &Path,
    selected: Release,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<Prepared> {
    prepare_with_key(
        root,
        selected,
        cancel,
        progress,
        PUBLIC_KEY,
        BUILD_VERSION,
        true,
    )
    .await
}

async fn prepare_with_key(
    root: &Path,
    release: Release,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
    key: &str,
    running: &str,
    switching: bool,
) -> Result<Prepared> {
    ensure!(
        !key.is_empty(),
        "This build has no update verification key; download the release manually"
    );
    ensure!(!cancel.load(Ordering::Relaxed), "Download cancelled");
    let download_lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(".con-update-download.lock"))?;
    download_lock
        .try_lock()
        .context("Another con instance is downloading an update")?;
    if switching {
        transaction::allow_switch(&release, running)?;
        if let Some(plan) = recover_switch_for(root, &release, running, key)? {
            ensure!(!cancel.load(Ordering::Relaxed), "Download cancelled");
            return Ok(plan);
        }
    } else {
        ensure!(
            pending_for(root, running, key)?.is_none(),
            "An update is already prepared; reopen con to finish it"
        );
    }
    let stage = root.join(format!(".con-update-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage).context("Installation is not writable")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o700))?;
    }
    let result = async {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()?;
        let mut response = tokio::select! {
            result=client.get(&release.url).send()=>result?.error_for_status()?,
            _=cancelled(cancel)=>bail!("Download cancelled"),
        };
        ensure!(
            response.url().scheme() == "https" || (cfg!(test) && response.url().host_str()==Some("127.0.0.1")),
            "Update redirected away from HTTPS"
        );
        let mut bytes = Vec::new();
        loop {
            let chunk=tokio::select! {result=response.chunk()=>result?,_=cancelled(cancel)=>bail!("Download cancelled")};
            let Some(chunk)=chunk else{break;};
            ensure!(!cancel.load(Ordering::Relaxed), "Download cancelled");
            ensure!(
                bytes.len() as u64 + chunk.len() as u64 <= release.length,
                "Update exceeds signed archive length"
            );
            bytes.extend_from_slice(&chunk);
            progress(bytes.len() as u64, release.length);
        }
        verify(&bytes, &release, key)?;
        ensure!(!cancel.load(Ordering::Relaxed),"Download cancelled");
        fs::write(stage.join("archive"), &bytes)?;
        extract(&bytes, &stage)?;
        validate_identity(&stage, &release)?;
        ensure!(!cancel.load(Ordering::Relaxed),"Download cancelled");
        let prepared = Prepared {
            root: root.to_owned(),
            stage: stage.clone(),
            release,
        };
        durable_write(&stage.join("plan.json"), &serde_json::to_vec(&prepared)?)?;
        Ok(prepared)
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

/// Extract only the two shipped executables. Reject ambiguous duplicates, links,
/// traversal and unbounded expansion; never unpack arbitrary archive paths.
pub fn extract(bytes: &[u8], stage: &Path) -> Result<()> {
    extract_format(bytes, stage, cfg!(target_os = "windows"))
}
fn extract_format(bytes: &[u8], stage: &Path, zipped: bool) -> Result<()> {
    let names = [binary_names()[0], binary_names()[1], "update.json"];
    let mut seen = [false; 3];
    let mut expanded = 0_u64;
    let mut accept = |path: &Path, size: u64, reader: &mut dyn Read| -> Result<()> {
        expanded = expanded
            .checked_add(size)
            .context("Update expansion overflow")?;
        ensure!(
            expanded <= MAX_ARCHIVE * 2,
            "Update expands beyond its limit"
        );
        ensure!(
            path.as_os_str().len() <= 1024,
            "Update entry path is too long"
        );
        ensure!(
            !path.is_absolute()
                && path
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
            "Unsafe update archive path"
        );
        let Some(index) = names
            .iter()
            .position(|name| path.file_name().is_some_and(|n| n == *name))
        else {
            return Ok(());
        };
        ensure!(!seen[index], "Duplicate update binary");
        ensure!(
            index != 2 || size <= 16 * 1024,
            "Update identity is too large"
        );
        ensure!(
            size > 0 && size <= MAX_ARCHIVE,
            "Invalid extracted binary size"
        );
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stage.join(names[index]))?;
        let copied = std::io::copy(&mut reader.take(size + 1), &mut file)?;
        ensure!(copied == size, "Invalid update entry length");
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(stage.join(names[index]), fs::Permissions::from_mode(0o755))?;
        }
        seen[index] = true;
        Ok(())
    };
    if zipped {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        ensure!(archive.len() <= 1024, "Too many update entries");
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            ensure!(!entry.is_symlink(), "Links in update archive");
            if entry.is_dir() {
                continue;
            }
            let path = entry
                .enclosed_name()
                .context("Unsafe update archive path")?
                .to_owned();
            let size = entry.size();
            accept(&path, size, &mut entry)?;
        }
    } else {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        for (index, entry) in archive.entries()?.enumerate() {
            ensure!(index < 1024, "Too many update entries");
            let mut entry = entry?;
            if entry.header().entry_type().is_dir() {
                continue;
            }
            ensure!(
                entry.header().entry_type().is_file(),
                "Links in update archive"
            );
            let path = entry.path()?.into_owned();
            let size = entry.size();
            accept(&path, size, &mut entry)?;
        }
    }
    ensure!(
        seen.iter().all(|v| *v),
        "Update archive must include the app, companion CLI and signed identity"
    );
    Ok(())
}

/// Bounded plain-text reading surface; release HTML is never executed by GPUI.
pub fn notes_text(html: &str) -> String {
    // Full documents contain style/title content. Prefer the semantic article.
    if let Some(start) = html.find("<article>") {
        let rest = &html[start + 9..];
        return notes_text(rest.split("</article>").next().unwrap_or(rest));
    }
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars().take(64 * 1024) {
        match c {
            '<' => {
                in_tag = true;
                text.push('\n');
            }
            '>' => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    text.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#x27;", "'")
        .replace("&quot;", "\"")
}

#[derive(Serialize, Deserialize)]
struct Identity {
    protocol: u32,
    version: String,
    platform: String,
    arch: String,
}
pub fn validate_identity(stage: &Path, release: &Release) -> Result<()> {
    let identity: Identity = serde_json::from_slice(&fs::read(stage.join("update.json"))?)?;
    let platform = if cfg!(windows) { "windows" } else { "linux" };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        other => other,
    };
    ensure!(
        identity.protocol == 1
            && identity.version == release.version.trim_start_matches('v')
            && identity.platform == platform
            && identity.arch == arch,
        "Signed archive identity does not match this update"
    );
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteBlock {
    Heading(String),
    Subheading(String),
    Body(String),
    Credit(String),
}
pub fn notes_blocks(html: &str) -> Vec<NoteBlock> {
    let Some(start) = html.find("<article>") else {
        return vec![NoteBlock::Body(notes_text(html))];
    };
    let Some(end) = html[start..].find("</article>") else {
        return vec![NoteBlock::Body(notes_text(html))];
    };
    let Ok(document) = roxmltree::Document::parse(&html[start..start + end + 10]) else {
        return vec![NoteBlock::Body(notes_text(html))];
    };
    let text = |node: roxmltree::Node| {
        node.descendants()
            .filter(|n| n.is_text())
            .filter_map(|n| n.text())
            .collect::<Vec<_>>()
            .join("")
    };
    let mut blocks = Vec::new();
    for node in document.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "h2" => blocks.push(NoteBlock::Heading(text(node))),
            "h3" => blocks.push(NoteBlock::Subheading(text(node))),
            "li" => {
                let body = node
                    .descendants()
                    .filter(|n| {
                        n.is_text()
                            && !n
                                .ancestors()
                                .any(|a| a.attribute("class") == Some("credit"))
                    })
                    .filter_map(|n| n.text())
                    .collect::<String>();
                blocks.push(NoteBlock::Body(body));
            }
            "span" if node.attribute("class") == Some("credit") => {
                blocks.push(NoteBlock::Credit(text(node)))
            }
            "p" if node.attribute("class") != Some("version") => {
                blocks.push(NoteBlock::Body(text(node)))
            }
            _ => {}
        }
    }
    blocks
}

/// Resume a completed download or interrupted transaction without trusting
/// cached unpacked executables. The helper always re-verifies and re-extracts.
pub fn pending(root: &Path) -> Result<Option<Prepared>> {
    pending_for(root, BUILD_VERSION, PUBLIC_KEY)
}

fn pending_for(root: &Path, running: &str, key: &str) -> Result<Option<Prepared>> {
    match scan_pending(root, running, key)? {
        Pending::Routine(plan) => Ok(plan),
        Pending::Switch(_) => {
            bail!("Interrupted channel switch. Review the same release again before continuing.")
        }
    }
}

enum Pending {
    Routine(Option<Prepared>),
    Switch(Prepared),
}

/// Resolve an interrupted switch only against the destination selected anew.
/// Never return a routine download or turn a cached plan into consent.
pub fn recover_channel_switch(root: &Path, selected: &Release) -> Result<Option<Prepared>> {
    recover_switch_for(root, selected, BUILD_VERSION, PUBLIC_KEY)
}

fn recover_switch_for(
    root: &Path,
    selected: &Release,
    running: &str,
    key: &str,
) -> Result<Option<Prepared>> {
    match scan_pending(root, running, key)? {
        Pending::Switch(plan) => {
            ensure!(
                &plan.release == selected,
                "The interrupted switch requires its original release. Recovery files retained."
            );
            Ok(Some(plan))
        }
        Pending::Routine(None) => Ok(None),
        Pending::Routine(Some(_)) => bail!("Finish the existing update before switching channels"),
    }
}

fn scan_pending(root: &Path, running: &str, key: &str) -> Result<Pending> {
    let mut candidates = Vec::new();
    let mut interrupted = None;
    for entry in fs::read_dir(root)? {
        let stage = entry?.path();
        if stage.is_symlink()
            || !stage.is_dir()
            || !stage.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.strip_prefix(".con-update-")
                    .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
            })
        {
            continue;
        }
        let Ok(bytes) = fs::read(stage.join("plan.json")) else {
            continue;
        };
        let Ok(plan) = serde_json::from_slice::<Prepared>(&bytes) else {
            continue;
        };
        if plan.root != root || plan.stage != stage {
            continue;
        }
        let journal = stage.join("journal");
        let complete = stage.join("complete");
        let recovering = journal.try_exists()?;
        if let Err(error) = read_archive(&plan).and_then(|bytes| verify(&bytes, &plan.release, key))
        {
            if recovering {
                return Err(error
                    .context("Interrupted update could not be verified. Recovery files retained"));
            }
            continue;
        }
        if complete.try_exists()? {
            ensure!(
                transaction::marker(&complete, b"complete"),
                "Invalid update completion marker. Recovery files retained."
            );
            let Ok(guard) = OpenOptions::new()
                .read(true)
                .write(true)
                .open(stage.join("helper.lock"))
            else {
                continue;
            };
            if guard.try_lock().is_err() {
                continue;
            }
            // Release the handle before renaming the completed stage on Windows.
            drop(guard);
            let garbage = root.join(format!(".con-cleanup-{}", uuid::Uuid::new_v4()));
            if fs::rename(&stage, &garbage).is_ok() {
                let _ = fs::remove_dir_all(garbage);
            }
            continue;
        }
        if recovering {
            ensure!(
                transaction::marker(&journal, b"replacing") && interrupted.is_none(),
                "Conflicting interrupted update. Recovery files retained. Check the installation before updating."
            );
            interrupted = Some(if eligible_plan(&plan, running).unwrap_or(false) {
                Pending::Routine(Some(plan))
            } else {
                transaction::allow_switch(&plan.release, running)?;
                Pending::Switch(plan)
            });
        } else if eligible_plan(&plan, running).unwrap_or(false) {
            candidates.push(plan);
        }
    }
    candidates.sort_by(|a, b| {
        semver::Version::parse(a.release.version.trim_start_matches('v'))
            .ok()
            .cmp(&semver::Version::parse(b.release.version.trim_start_matches('v')).ok())
    });
    Ok(interrupted.unwrap_or_else(|| Pending::Routine(candidates.pop())))
}

#[cfg(test)]
mod tests;

fn durable_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().context("Missing update directory")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".con-write-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        #[cfg(unix)]
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    durable_write(path, bytes)
}

async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn read_archive(plan: &Prepared) -> Result<Vec<u8>> {
    let path = plan.stage.join("archive");
    ensure!(
        plan.release.length <= MAX_ARCHIVE && fs::metadata(&path)?.len() == plan.release.length,
        "Invalid cached archive length"
    );
    Ok(fs::read(path)?)
}

/// Only a successful session snapshot followed by explicit restart may commit.
pub fn authorize_exit(plan: &Prepared) -> Result<()> {
    ensure!(
        transaction::marker(
            &plan.stage.join("ready"),
            &transaction::receipt(plan, "ready")?
        ),
        "Update helper is not ready"
    );
    durable_write(
        &plan.stage.join("commit"),
        &transaction::receipt(plan, "apply")?,
    )
}
