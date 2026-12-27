//! Terminal launch profiles. These are private preferences, separate from
//! shareable workspace layouts. Loading a profile never executes it.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProfilesConfig {
    /// Stable profile id used when a new terminal does not explicitly choose one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Explicit user profiles in menu order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<TerminalProfileConfig>,
}

impl ProfilesConfig {
    pub(super) fn is_empty(&self) -> bool {
        self.default.is_none() && self.list.is_empty()
    }
}

/// One terminal launch profile.
///
/// `id` and `name` are intentionally required. Optional values inherit Con's
/// global terminal settings or the platform's normal shell discovery behavior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalProfileConfig {
    /// Stable, user-controlled identifier referenced by [`ProfilesConfig::default`].
    pub id: String,
    /// Human-readable name shown by future profile pickers.
    pub name: String,
    /// Native shell or WSL launch behavior.
    #[serde(default, skip_serializing_if = "TerminalProfileKind::is_shell")]
    pub kind: TerminalProfileKind,
    /// Local executable, or the shell executable inside WSL for a WSL profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// Arguments passed to `program` without platform-specific quoting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Initial working directory. Platform environment variables may be used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starting_directory: Option<String>,
    /// Command to run once the interactive shell is ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup_command: Option<String>,
    /// WSL distribution name, used only when `kind = "wsl"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distribution: Option<String>,
    /// Per-profile terminal theme. `None` inherits the terminal theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalProfileKind {
    #[default]
    Shell,
    Wsl,
}

impl TerminalProfileKind {
    fn is_shell(&self) -> bool {
        matches!(self, Self::Shell)
    }
}

impl ProfilesConfig {
    pub fn validate(&self) -> Result<()> {
        let mut ids = HashSet::new();
        for profile in &self.list {
            let id = &profile.id;
            ensure!(
                !id.is_empty()
                    && id
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')),
                "profiles: invalid profile id"
            );
            ensure!(ids.insert(id), "profiles: duplicate id `{id}`");
            ensure!(
                !profile.name.trim().is_empty(),
                "profiles.{id}: name is required"
            );
            if let Some(program) = &profile.program {
                ensure!(
                    !program.trim().is_empty(),
                    "profiles.{id}: program cannot be blank"
                );
            } else {
                ensure!(
                    profile.args.is_empty(),
                    "profiles.{id}: args require a program"
                );
            }
            if let Some(dir) = &profile.starting_directory {
                ensure!(
                    !dir.trim().is_empty(),
                    "profiles.{id}: directory cannot be blank"
                );
            }
            if let Some(distro) = &profile.distribution {
                ensure!(
                    profile.kind == TerminalProfileKind::Wsl
                        && !distro.trim().is_empty()
                        && !distro.trim_start().starts_with('-'),
                    "profiles.{id}: expected a WSL distribution name on a WSL profile"
                );
            }
        }
        if let Some(default) = &self.default {
            ensure!(
                ids.contains(default),
                "profiles.default: unknown profile `{default}`"
            );
        }
        Ok(())
    }
}

/// A plan for a PTY adapter, never a command string or script. None for the
/// program delegates to the existing platform shell and its integration.
#[derive(Debug, PartialEq, Eq)]
pub struct ProfileLaunch<'a> {
    pub id: &'a str,
    pub program: Option<&'a str>,
    pub args: Vec<&'a str>,
    pub host_directory: Option<&'a str>,
}

impl ProfilesConfig {
    /// Select an explicit profile before the default. No selection preserves
    /// the current command / OS discovery path. Do not probe or spawn here.
    pub fn resolve<'a>(
        &'a self,
        requested: Option<&str>,
        cwd: Option<&'a str>,
    ) -> Result<Option<ProfileLaunch<'a>>> {
        self.resolve_for(requested, cwd, cfg!(windows))
    }

    fn resolve_for<'a>(
        &'a self,
        requested: Option<&str>,
        cwd: Option<&'a str>,
        windows: bool,
    ) -> Result<Option<ProfileLaunch<'a>>> {
        self.validate()?;
        let Some(id) = requested.or(self.default.as_deref()) else {
            return Ok(None);
        };
        let profile = self
            .list
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| anyhow::anyhow!("unknown terminal profile `{id}`"))?;
        ensure!(
            windows || profile.kind != TerminalProfileKind::Wsl,
            "WSL profiles require Windows"
        );
        Ok(Some(profile.launch(cwd)))
    }
}

impl TerminalProfileConfig {
    pub fn launch<'a>(&'a self, cwd: Option<&'a str>) -> ProfileLaunch<'a> {
        let mut launch = ProfileLaunch {
            id: &self.id,
            program: self.program.as_deref(),
            args: Vec::new(),
            host_directory: cwd.or(self.starting_directory.as_deref()),
        };
        if self.kind == TerminalProfileKind::Wsl {
            launch.program = Some("wsl.exe");
            if let Some(distro) = &self.distribution {
                launch.args.extend(["--distribution", distro]);
            }
            // Linux paths belong to the guest, never to CreateProcessW.
            let directory = launch.host_directory.take().unwrap_or("~");
            launch.args.extend(["--cd", directory]);
            if let Some(program) = &self.program {
                launch.args.extend(["--exec", program.as_str()]);
            }
        }
        launch.args.extend(self.args.iter().map(String::as_str));
        launch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, ghostty};
    #[test]
    fn legacy_configs_receive_empty_profiles() {
        let content = r#"
[terminal]
font_size = 14.0
"#;
        let config: Config = toml::from_str(content).unwrap();

        assert!(config.profiles.default.is_none());
        assert!(config.profiles.list.is_empty());
    }

    #[test]
    fn default_config_omits_empty_profiles_table() {
        let encoded = toml::to_string(&Config::default()).unwrap();
        let document: toml::Value = toml::from_str(&encoded).unwrap();

        assert!(document.get("profiles").is_none());
    }

    #[test]
    fn terminal_profile_defaults_inherit_platform_behavior() {
        let content = r#"
[[profiles.list]]
id = "fish"
name = "Fish"
"#;
        let config: Config = toml::from_str(content).unwrap();
        let profile = &config.profiles.list[0];

        assert_eq!(profile.kind, TerminalProfileKind::Shell);
        assert!(profile.program.is_none());
        assert!(profile.args.is_empty());
        assert!(profile.starting_directory.is_none());
        assert!(profile.startup_command.is_none());
        assert!(profile.distribution.is_none());
        assert!(profile.theme.is_none());
    }

    #[test]
    fn terminal_profiles_parse_shell_and_wsl_fields() {
        let content = r#"
[profiles]
default = "ubuntu"

[[profiles.list]]
id = "pwsh"
name = "PowerShell"
program = "pwsh.exe"
args = ["-NoLogo"]
starting_directory = "%USERPROFILE%"
startup_command = "Invoke-ConBootstrap"
theme = "flexoki-light"

[[profiles.list]]
id = "ubuntu"
name = "Ubuntu 24.04"
kind = "wsl"
distribution = "Ubuntu-24.04"
program = "/bin/zsh"
args = ["-l"]
starting_directory = "/home/eric"
startup_command = "source ~/.config/con/bootstrap.sh"
theme = "flexoki-dark"
"#;
        let config: Config = toml::from_str(content).unwrap();
        let pwsh = &config.profiles.list[0];
        let ubuntu = &config.profiles.list[1];

        assert_eq!(config.profiles.default.as_deref(), Some("ubuntu"));
        assert_eq!(pwsh.kind, TerminalProfileKind::Shell);
        assert_eq!(pwsh.program.as_deref(), Some("pwsh.exe"));
        assert_eq!(pwsh.args, ["-NoLogo"]);
        assert_eq!(pwsh.starting_directory.as_deref(), Some("%USERPROFILE%"));
        assert_eq!(pwsh.startup_command.as_deref(), Some("Invoke-ConBootstrap"));
        assert_eq!(pwsh.theme.as_deref(), Some("flexoki-light"));
        assert_eq!(ubuntu.kind, TerminalProfileKind::Wsl);
        assert_eq!(ubuntu.distribution.as_deref(), Some("Ubuntu-24.04"));
        assert_eq!(ubuntu.program.as_deref(), Some("/bin/zsh"));
        assert_eq!(ubuntu.args, ["-l"]);
        assert_eq!(ubuntu.starting_directory.as_deref(), Some("/home/eric"));
        assert_eq!(
            ubuntu.startup_command.as_deref(),
            Some("source ~/.config/con/bootstrap.sh")
        );
        assert_eq!(ubuntu.theme.as_deref(), Some("flexoki-dark"));
    }

    #[test]
    fn terminal_profiles_round_trip_through_toml() {
        let content = r#"
[profiles]
default = "ubuntu"

[[profiles.list]]
id = "pwsh"
name = "PowerShell"
program = "pwsh.exe"
args = ["-NoLogo"]
starting_directory = "%USERPROFILE%"
startup_command = "Invoke-ConBootstrap"
theme = "flexoki-light"

[[profiles.list]]
id = "ubuntu"
name = "Ubuntu 24.04"
kind = "wsl"
distribution = "Ubuntu-24.04"
program = "/bin/zsh"
args = ["-l"]
theme = "flexoki-dark"
"#;
        let original: Config = toml::from_str(content).unwrap();
        let encoded = toml::to_string_pretty(&original).unwrap();
        let decoded: Config = toml::from_str(&encoded).unwrap();

        assert_eq!(decoded.profiles, original.profiles);
        let native = ghostty::render(&decoded).unwrap();
        assert_eq!(
            Config::parse_ghostty(&native).unwrap().profiles,
            original.profiles
        );
        assert!(encoded.contains("[[profiles.list]]"));
        assert!(encoded.contains("kind = \"wsl\""));
        assert!(!encoded.contains("kind = \"shell\""));
    }

    #[test]
    fn native_edit_preserves_order_and_literal_argv() {
        let source = r#"# retain
command = cmd.exe
con.profiles.default = ubuntu.24
con.profiles.zsh.name = Z Shell
con.profiles.ubuntu.24.kind = wsl
con.profiles.zsh.program = C:\Program Files\zsh.exe
con.profiles.zsh.args = reset
con.profiles.zsh.args =
con.profiles.zsh.args = ""
con.profiles.zsh.args = "  目录 = #1  "
con.profiles.zsh.args = "say "hi""
con.profiles.ubuntu.24.name = Ubuntu
con.profiles.ubuntu.24.distribution = Ubuntu-24.04
con.profiles.ubuntu.24.startup_command = do-not-run
"#;
        let mut config = Config::parse_ghostty(source).unwrap().clone();
        assert_eq!(
            config.profiles.list[0].args,
            ["", "  目录 = #1  ", "say \"hi\""]
        );
        assert_eq!(
            config.profiles.list[0].program.as_deref(),
            Some(r"C:\Program Files\zsh.exe")
        );
        assert_eq!(config.terminal.shell.as_deref(), Some("cmd.exe"));
        assert!(!config.native_config_text().unwrap().contains("do-not-run"));
        config.terminal.font_size = 19.0;
        assert!(ghostty::render(&config).unwrap().starts_with(source));
        config.profiles.list.reverse();
        let saved = ghostty::render(&config).unwrap();
        assert_eq!(
            Config::parse_ghostty(&saved).unwrap().profiles,
            config.profiles
        );
        config.profiles = ProfilesConfig::default();
        let removed = ghostty::render(&config).unwrap();
        assert!(!removed.contains("con.profiles."));
        assert!(removed.starts_with("# retain\ncommand = cmd.exe"));
    }

    #[test]
    fn reject_ambiguous_profiles_before_persisting() {
        for extra in [
            "con.profiles.default = absent",
            "con.profiles.a.name = other",
            "con.profiles.a.kind = ssh",
            "con.profiles.a.args = bad",
            "con.profiles.a.distribution = wrong-kind",
            "con.profiles.b.program = missing-name",
            "con.profiles.a.arg = typo",
            "con.profiles.a.id = shadow",
            "con.profiles.a.kind = wsl\ncon.profiles.a.distribution = --shutdown",
        ] {
            assert!(
                Config::parse_ghostty(&format!("con.profiles.a.name = A\n{extra}")).is_err(),
                "{extra}"
            );
        }
        let mut config = Config::parse_ghostty("con.profiles.a.name = A").unwrap();
        config.profiles.list.push(config.profiles.list[0].clone());
        assert!(ghostty::render(&config).is_err());
    }
    #[test]
    fn selection_is_explicit_and_cwd_is_not_confused_with_the_guest() {
        let cfg = Config::parse_ghostty(
            r#"
con.profiles.work.name = Work
con.profiles.work.program = /bin/bash
con.profiles.work.args = --login
con.profiles.work.starting_directory = /home/me
con.profiles.vm.name = Ubuntu
con.profiles.vm.kind = wsl
con.profiles.vm.distribution = Ubuntu-24.04
con.profiles.vm.program = /bin/zsh
con.profiles.vm.args = -l
con.profiles.vm.starting_directory = /home/my project
"#,
        )
        .unwrap();
        let mut profiles = cfg.profiles;
        assert_eq!(profiles.resolve(None, None).unwrap(), None);
        assert!(profiles.resolve(Some("unknown"), None).is_err());
        profiles.default = Some("work".into());
        let shell = profiles.resolve(None, Some("/restored")).unwrap().unwrap();
        assert_eq!(shell.host_directory, Some("/restored"));
        assert_eq!(shell.program, Some("/bin/bash"));
        assert_eq!(shell.args, ["--login"]);
        assert!(profiles.resolve_for(Some("vm"), None, false).is_err());
        let vm = profiles
            .resolve_for(Some("vm"), None, true)
            .unwrap()
            .unwrap();
        assert_eq!(vm.host_directory, None);
        assert_eq!(vm.program, Some("wsl.exe"));
        assert_eq!(
            vm.args,
            [
                "--distribution",
                "Ubuntu-24.04",
                "--cd",
                "/home/my project",
                "--exec",
                "/bin/zsh",
                "-l"
            ]
        );
        profiles.list[1].program = None;
        profiles.list[1].args.clear();
        profiles.list[1].distribution = None;
        profiles.list[1].starting_directory = None;
        assert_eq!(
            profiles
                .resolve_for(Some("vm"), None, true)
                .unwrap()
                .unwrap()
                .args,
            ["--cd", "~"]
        );
    }

    #[test]
    fn legacy_migration_is_private_and_non_destructive() {
        let temp = std::env::temp_dir().join(format!("profiles-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&temp).unwrap();
        let legacy = temp.join("config.toml");
        let primary = temp.join("test.conf");
        let text = r#"[profiles]
default = "local"
[[profiles.list]]
id = "local"
name = "Local"
program = 'C:\My Shell\shell.exe'
args = ["-l", "", "two words"]
startup_command = "never-execute"
"#;
        std::fs::write(&legacy, text).unwrap();
        let migrated = Config::load_from_paths(&primary, &legacy).unwrap();
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), text);
        assert_eq!(
            Config::load_from_path(&primary).unwrap().profiles,
            migrated.profiles
        );
        assert!(
            !migrated
                .native_config_text()
                .unwrap()
                .contains("never-execute")
        );
        std::fs::remove_dir_all(temp).unwrap();
    }
}
