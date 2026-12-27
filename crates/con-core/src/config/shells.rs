//! Discovery is opt-in (Settings or command palette), never part of startup.
//! A saved choice is a snapshot, so later PATH changes cannot silently retarget it.
use super::{ProfilesConfig, TerminalProfileConfig, TerminalProfileKind};
use std::path::PathBuf;
use std::sync::OnceLock;

fn shell(id: &str, name: &str, path: PathBuf, args: &[&str]) -> Option<TerminalProfileConfig> {
    Some(TerminalProfileConfig {
        id: format!("local:{id}"),
        name: name.into(),
        kind: TerminalProfileKind::Shell,
        program: Some(path.into_os_string().into_string().ok()?),
        args: args.iter().map(|s| s.to_string()).collect(),
        starting_directory: None,
        startup_command: None,
        distribution: None,
        theme: None,
    })
}

#[cfg(any(windows, test))]
fn distributions(mut entries: Vec<(String, String)>, default: &str) -> Vec<TerminalProfileConfig> {
    entries.retain(|(_, name)| {
        !name.trim().is_empty()
            && !name.to_ascii_lowercase().starts_with("docker-desktop")
            && !name.starts_with('-')
    });
    entries.sort_by_key(|(key, name)| (!key.eq_ignore_ascii_case(default), name.to_lowercase()));
    entries
        .into_iter()
        .filter_map(|(key, name)| {
            let key = key.trim_matches(['{', '}']);
            let id = uuid::Uuid::parse_str(key).ok()?;
            Some(TerminalProfileConfig {
                id: format!("wsl:{id}"),
                name: format!("{name} (WSL)"),
                kind: TerminalProfileKind::Wsl,
                distribution: Some(name),
                program: None,
                args: vec![],
                starting_directory: None,
                startup_command: None,
                theme: None,
            })
        })
        .collect()
}

#[cfg(windows)]
fn wsl() -> Vec<TerminalProfileConfig> {
    let Ok(root) =
        windows_registry::CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
    else {
        return vec![];
    };
    let default = root.get_string("DefaultDistribution").unwrap_or_default();
    let Ok(keys) = root.keys() else { return vec![] };
    let entries = keys
        .filter_map(|key| {
            let distro = root.open(&key).ok()?.get_string("DistributionName").ok()?;
            Some((key, distro))
        })
        .collect();
    distributions(entries, &default)
}

fn discover() -> Vec<TerminalProfileConfig> {
    let paths: Vec<_> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    #[cfg(windows)]
    let candidates: &[(&str, &str, &str, &[&str])] = &[
        ("pwsh", "PowerShell", "pwsh.exe", &["-NoLogo"]),
        (
            "powershell",
            "Windows PowerShell",
            "powershell.exe",
            &["-NoLogo"],
        ),
        ("cmd", "Command Prompt", "cmd.exe", &[]),
        ("nu", "Nushell", "nu.exe", &[]),
    ];
    #[cfg(not(windows))]
    let candidates: &[(&str, &str, &str, &[&str])] = &[
        ("bash", "Bash", "bash", &["-l"]),
        ("zsh", "Zsh", "zsh", &["-l"]),
        ("fish", "Fish", "fish", &["-l"]),
        ("nu", "Nushell", "nu", &["-l"]),
    ];
    #[cfg(not(windows))]
    let paths: Vec<_> = paths
        .into_iter()
        .chain([PathBuf::from("/usr/bin"), PathBuf::from("/bin")])
        .collect();
    let mut found = Vec::new();
    for &(id, name, exe, args) in candidates {
        if let Some(path) = paths.iter().map(|p| p.join(exe)).find(|p| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            {
                p.is_file()
            }
        }) {
            found.extend(shell(id, name, path, args));
        }
    }
    #[cfg(windows)]
    {
        for var in ["ProgramW6432", "ProgramFiles", "LOCALAPPDATA"] {
            let Some(root) = std::env::var_os(var) else {
                continue;
            };
            let path = PathBuf::from(root).join(if var == "LOCALAPPDATA" {
                r"Programs\Git\bin\bash.exe"
            } else {
                r"Git\bin\bash.exe"
            });
            if path.is_absolute() && path.is_file() {
                found.extend(shell("git-bash", "Git Bash", path, &["--login", "-i"]));
                break;
            }
        }
        if std::env::var_os("SystemRoot")
            .is_some_and(|root| PathBuf::from(root).join(r"System32\wsl.exe").is_file())
        {
            found.extend(wsl());
        }
    }
    found
}

impl ProfilesConfig {
    pub fn choices(&self) -> Vec<TerminalProfileConfig> {
        static FOUND: OnceLock<Vec<TerminalProfileConfig>> = OnceLock::new();
        let mut choices = self.list.clone();
        for profile in FOUND.get_or_init(discover) {
            if !choices.iter().any(|p| {
                p.id == profile.id
                    || (p.kind == profile.kind
                        && p.program == profile.program
                        && p.args == profile.args
                        && p.distribution == profile.distribution
                        && p.starting_directory.is_none())
            }) {
                choices.push(profile.clone());
            }
        }
        choices.retain(|p| cfg!(windows) || p.kind != TerminalProfileKind::Wsl);
        choices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_guest_first_without_internal_or_invalid_distributions() {
        let entries = ["A", "My Linux", "docker-desktop-data", "--shutdown"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| (format!("{{00000000-0000-0000-0000-{i:012}}}"), name.into()))
            .collect();
        let profiles = distributions(entries, "{00000000-0000-0000-0000-000000000001}");
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].distribution.as_deref(), Some("My Linux"));
        assert_eq!(profiles[0].id, "wsl:00000000-0000-0000-0000-000000000001");
    }
    #[test]
    fn user_identity_beats_discovery_without_mutating_config() {
        let mut cfg = ProfilesConfig::default();
        let Some(mut first) = cfg.choices().into_iter().next() else {
            return;
        };
        first.name = "Custom".into();
        cfg.list.push(first.clone());
        let choices = cfg.choices();
        assert_eq!(choices[0], first);
        assert_eq!(choices.iter().filter(|p| p.id == first.id).count(), 1);
        assert_eq!(cfg.list.len(), 1);
    }
}

impl ProfilesConfig {
    pub fn active(&self) -> Option<&TerminalProfileConfig> {
        if !cfg!(any(windows, target_os = "linux")) {
            return None;
        }
        let id = self.default.as_ref()?;
        self.list
            .iter()
            .find(|p| &p.id == id && (cfg!(windows) || p.kind != TerminalProfileKind::Wsl))
    }

    pub fn named_choices(&self) -> Vec<(TerminalProfileConfig, String)> {
        let choices = self.choices();
        let mut names = std::collections::HashSet::from(["Automatic".to_string()]);
        choices
            .into_iter()
            .map(|p| {
                let mut label = p.name.clone();
                while !names.insert(label.clone()) {
                    label = format!("{label} ({})", p.id);
                }
                (p, label)
            })
            .collect()
    }
}
