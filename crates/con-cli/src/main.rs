use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use con_agent::{PaneCreateLocation, TmuxExecLocation};
use con_core::{
    ControlCommand, JSON_RPC_VERSION, JsonRpcRequest, JsonRpcResponse, PaneTarget, SurfaceTarget,
    control_socket_path,
};
use serde_json::{Value, json};

mod configuration;
mod handoff;
mod native_session;
#[cfg(any(unix, windows))]
mod program_resume;
mod pty_bridge;
use pty_bridge::{PtyBridgeArgs, run_pty_bridge};
mod ssh;
mod ssh_cache;

#[derive(Parser)]
#[command(
    name = "con-cli",
    version = con_update::BUILD_VERSION,
    about = "CLI control surface for a running con app"
)]
struct Cli {
    #[arg(long, global = true, value_name = "PATH")]
    socket: Option<PathBuf>,
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Capture and resume native conversations without copying their transcripts.
    NativeSession {
        #[command(subcommand)]
        command: native_session::NativeSessionCommand,
    },
    /// Print bundled font, icon and desktop runtime notices offline.
    AssetNotices,
    /// Identify the connected con instance.
    Identify,
    /// List supported socket methods.
    Capabilities,
    /// List, create, or close tabs.
    Tabs {
        #[command(subcommand)]
        command: TabsCommand,
    },
    /// Inspect and control visible panes.
    Panes {
        #[command(subcommand)]
        command: PanesCommand,
    },
    /// List tabs, panes, and their surfaces.
    Tree(TabArgs),
    /// Target individual terminal sessions inside panes.
    Surfaces {
        #[command(subcommand)]
        command: SurfacesCommand,
    },
    Tmux {
        #[command(subcommand)]
        command: TmuxCommand,
    },
    Agent {
        #[command(subcommand)]
        command: AgentCommand,
    },
    /// Import or export configuration without connecting to a running Con app.
    Config {
        #[command(subcommand)]
        command: configuration::ConfigurationCommand,
    },
    /// Hand off a task between installed agents, preserving the current worktree.
    Handoff {
        #[command(subcommand)]
        command: handoff::HandoffCommand,
    },
    PtyBridge(PtyBridgeArgs),
}

#[derive(Subcommand)]
enum TabsCommand {
    List,
    New {
        /// Leave the current tab selected.
        #[arg(long)]
        background: bool,
    },
    Close(TabArgs),
}

#[derive(Subcommand)]
enum PanesCommand {
    /// Observe explicit program reports on the active surface.
    Status(PaneTargetArgs),
    List(TabArgs),
    Read(PaneReadArgs),
    /// Run a program at a verified shell prompt. Pass its arguments as separate words.
    Exec(PaneExecArgs),
    SendKeys(PaneSendKeysArgs),
    /// Create a pane and return its identity and readiness.
    Create(PaneCreateArgs),
    Wait(PaneWaitArgs),
    ProbeShell(PaneTargetArgs),
}

#[derive(Subcommand)]
enum SurfacesCommand {
    /// Resume the exact saved native conversation in this terminal.
    ResumeAgent(SurfaceTargetArgs),
    /// Forget the saved link, leaving the native agent history untouched.
    ForgetAgent(SurfaceTargetArgs),
    /// Observe explicit OSC 7501 reports and a freshness cursor.
    Status(SurfaceTargetArgs),
    /// Wait for a fresh report, not inferred activity or task success.
    WaitStatus(SurfaceWaitStatusArgs),
    List(PaneTargetArgs),
    Create(SurfaceCreateArgs),
    Split(SurfaceSplitArgs),
    Focus(SurfaceTargetArgs),
    Rename(SurfaceRenameArgs),
    Close(SurfaceCloseArgs),
    Read(SurfaceReadArgs),
    /// Write literal text. Use --submit for a single line followed by Enter.
    SendText(SurfaceSendTextArgs),
    SendKey(SurfaceSendKeyArgs),
    /// Wait for a live terminal and shell integration, or for the PTY alone with --pty-only.
    WaitReady(SurfaceWaitReadyArgs),
}

#[derive(Subcommand)]
enum TmuxCommand {
    Inspect(PaneTargetArgs),
    List(PaneTargetArgs),
    Capture(TmuxCaptureArgs),
    SendKeys(TmuxSendKeysArgs),
    Run(TmuxRunArgs),
}

#[derive(Subcommand)]
enum AgentCommand {
    /// Send a request to the built-in con agent.
    Ask(AgentAskArgs),
    NewConversation(TabArgs),
    OpenPanelForRequest(TabArgs),
    /// Report the built-in agent panel state.
    PanelState(TabArgs),
}

#[derive(Args, Clone, Default)]
struct TabArgs {
    #[arg(long, value_name = "INDEX")]
    tab: Option<usize>,
}

#[derive(Args, Clone, Default)]
struct PaneTargetArgs {
    #[command(flatten)]
    tab: TabArgs,
    #[arg(long, value_name = "INDEX")]
    pane_index: Option<usize>,
    #[arg(long, value_name = "ID")]
    pane_id: Option<usize>,
}

impl PaneTargetArgs {
    fn target(&self) -> PaneTarget {
        PaneTarget::new(self.pane_index, self.pane_id)
    }
}

#[derive(Args, Clone, Default)]
struct SurfaceTargetArgs {
    #[command(flatten)]
    pane: PaneTargetArgs,
    #[arg(long, value_name = "ID")]
    surface_id: Option<usize>,
}

impl SurfaceTargetArgs {
    fn target(&self) -> SurfaceTarget {
        SurfaceTarget::new(self.pane.pane_index, self.pane.pane_id, self.surface_id)
    }
}

#[derive(Args, Clone)]
struct SurfaceWaitStatusArgs {
    #[command(flatten)]
    target: SurfaceTargetArgs,
    /// Cursor captured before submitting input.
    #[arg(long)]
    after: String,
    /// Exact OSC record id; empty string is the root.
    #[arg(long, default_value = "")]
    record_id: String,
    /// Repeat to select states; defaults to done, blocked, error.
    #[arg(long = "state")]
    states: Vec<con_core::program_observation::ReportedState>,
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=300))]
    timeout: u64,
}

#[derive(Args, Clone)]
struct SurfaceWaitReadyArgs {
    #[command(flatten)]
    target: SurfaceTargetArgs,
    #[arg(long)]
    timeout: Option<u64>,
    /// Do not require shell integration. This does not indicate TUI readiness.
    #[arg(long)]
    pty_only: bool,
}

#[derive(Args, Clone)]
struct PaneReadArgs {
    #[command(flatten)]
    target: PaneTargetArgs,
    #[arg(long, default_value_t = 80)]
    lines: usize,
}

#[derive(Args, Clone)]
struct PaneExecArgs {
    #[command(flatten)]
    target: PaneTargetArgs,
    #[arg(required = true, trailing_var_arg = true)]
    command: Vec<String>,
}

#[derive(Args, Clone)]
struct PaneSendKeysArgs {
    #[command(flatten)]
    target: PaneTargetArgs,
    #[arg(required = true)]
    keys: String,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
enum PaneCreateLocationArg {
    Right,
    Down,
}

impl From<PaneCreateLocationArg> for PaneCreateLocation {
    fn from(value: PaneCreateLocationArg) -> Self {
        match value {
            PaneCreateLocationArg::Right => PaneCreateLocation::Right,
            PaneCreateLocationArg::Down => PaneCreateLocation::Down,
        }
    }
}

#[derive(Args, Clone)]
struct CreateWaitArgs {
    /// Wait for a live PTY. The response keeps the created IDs on timeout.
    #[arg(long)]
    wait: bool,
    /// Seconds to wait for the PTY (1–300).
    #[arg(long, requires = "wait", value_parser = clap::value_parser!(u64).range(1..=300))]
    timeout: Option<u64>,
}

impl CreateWaitArgs {
    fn timeout_secs(&self) -> Option<u64> {
        self.wait.then(|| self.timeout.unwrap_or(30))
    }
}

#[derive(Args, Clone)]
struct PaneCreateArgs {
    #[command(flatten)]
    tab: TabArgs,
    #[arg(long, value_enum, default_value_t = PaneCreateLocationArg::Right)]
    location: PaneCreateLocationArg,
    /// Title for the first terminal in the new pane.
    #[arg(long)]
    title: Option<String>,
    /// Shell source to submit in the new pane.
    #[arg(long)]
    command: Option<String>,
    /// Label the first terminal for owner-checked cleanup.
    #[arg(long)]
    owner: Option<String>,
    /// Keep the current pane, surface, and keyboard focus.
    #[arg(long)]
    background: bool,
    #[command(flatten)]
    readiness: CreateWaitArgs,
}

#[derive(Args, Clone)]
struct PaneWaitArgs {
    #[command(flatten)]
    target: PaneTargetArgs,
    #[arg(long)]
    timeout: Option<u64>,
    #[arg(long)]
    pattern: Option<String>,
}

#[derive(Args, Clone)]
struct SurfaceCreateArgs {
    #[command(flatten)]
    pane: PaneTargetArgs,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    command: Option<String>,
    #[arg(long)]
    owner: Option<String>,
    /// Keep the current pane, surface, and keyboard focus.
    #[arg(long)]
    background: bool,
    #[arg(long)]
    close_pane_when_last: bool,
    #[command(flatten)]
    readiness: CreateWaitArgs,
}

#[derive(Args, Clone)]
struct SurfaceSplitArgs {
    #[command(flatten)]
    source: SurfaceTargetArgs,
    #[arg(long, value_enum, default_value_t = PaneCreateLocationArg::Right)]
    location: PaneCreateLocationArg,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    command: Option<String>,
    #[arg(long)]
    owner: Option<String>,
    /// Keep the current pane, surface, and keyboard focus.
    #[arg(long)]
    background: bool,
    #[arg(long = "keep-pane-when-last", action = clap::ArgAction::SetFalse, default_value_t = true)]
    close_pane_when_last: bool,
    #[command(flatten)]
    readiness: CreateWaitArgs,
}

#[derive(Args, Clone)]
struct SurfaceRenameArgs {
    #[command(flatten)]
    target: SurfaceTargetArgs,
    #[arg(required = true)]
    title: String,
}

#[derive(Args, Clone)]
struct SurfaceCloseArgs {
    #[command(flatten)]
    target: SurfaceTargetArgs,
    #[arg(long)]
    close_empty_owned_pane: bool,
    /// Require this owner label on the exact surface ID before closing.
    #[arg(long, requires = "surface_id", value_parser = clap::builder::NonEmptyStringValueParser::new())]
    owner: Option<String>,
}

#[derive(Args, Clone)]
struct SurfaceReadArgs {
    #[command(flatten)]
    target: SurfaceTargetArgs,
    #[arg(long, default_value_t = 80)]
    lines: usize,
}

#[derive(Args, Clone)]
struct SurfaceSendTextArgs {
    /// Append Enter in the same write. Requires --tab and --surface-id.
    #[arg(long)]
    submit: bool,
    #[command(flatten)]
    target: SurfaceTargetArgs,
    #[arg(required = true, trailing_var_arg = true)]
    text: Vec<String>,
}

#[derive(Args, Clone)]
struct SurfaceSendKeyArgs {
    #[command(flatten)]
    target: SurfaceTargetArgs,
    #[arg(required = true)]
    key: String,
}

#[derive(Args, Clone)]
struct TmuxCaptureArgs {
    #[command(flatten)]
    pane: PaneTargetArgs,
    #[arg(long)]
    target: Option<String>,
    #[arg(long, default_value_t = 120)]
    lines: usize,
}

#[derive(Args, Clone)]
struct TmuxSendKeysArgs {
    #[command(flatten)]
    pane: PaneTargetArgs,
    #[arg(long)]
    target: String,
    #[arg(long)]
    text: Option<String>,
    #[arg(long = "key")]
    key_names: Vec<String>,
    #[arg(long)]
    enter: bool,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
enum TmuxRunLocationArg {
    NewWindow,
    SplitHorizontal,
    SplitVertical,
}

impl From<TmuxRunLocationArg> for TmuxExecLocation {
    fn from(value: TmuxRunLocationArg) -> Self {
        match value {
            TmuxRunLocationArg::NewWindow => TmuxExecLocation::NewWindow,
            TmuxRunLocationArg::SplitHorizontal => TmuxExecLocation::SplitHorizontal,
            TmuxRunLocationArg::SplitVertical => TmuxExecLocation::SplitVertical,
        }
    }
}

#[derive(Args, Clone)]
struct TmuxRunArgs {
    #[command(flatten)]
    pane: PaneTargetArgs,
    #[arg(long)]
    target: Option<String>,
    #[arg(long, value_enum, default_value_t = TmuxRunLocationArg::NewWindow)]
    location: TmuxRunLocationArg,
    #[arg(long)]
    window_name: Option<String>,
    #[arg(long)]
    cwd: Option<String>,
    #[arg(long)]
    detached: bool,
    #[arg(required = true, trailing_var_arg = true)]
    command: Vec<String>,
}

#[derive(Args, Clone)]
struct AgentAskArgs {
    #[command(flatten)]
    tab: TabArgs,
    #[arg(long)]
    auto_approve_tools: bool,
    #[arg(long)]
    timeout: Option<u64>,
    #[arg(required = true, trailing_var_arg = true)]
    prompt: Vec<String>,
}

fn main() -> Result<()> {
    let raw_args: Vec<_> = std::env::args_os().collect();
    if raw_args.get(1).is_some_and(|arg| arg == "+ssh-cache") {
        std::process::exit(ssh_cache::run(&raw_args[2..]));
    }
    if raw_args.get(1).is_some_and(|arg| arg == "+ssh") {
        std::process::exit(ssh::run(&raw_args[2..]));
    }
    if raw_args.get(1).is_some_and(|arg| arg == "+update-helper") {
        let plan = raw_args.get(2).context("Missing update plan")?;
        return con_update::run_helper_args(Path::new(plan), &raw_args[3..]);
    }
    #[cfg(any(unix, windows))]
    if raw_args.get(1).is_some_and(|arg| arg == "+program-resume") {
        return program_resume::run(&raw_args[2..]);
    }
    let cli = Cli::parse();
    let socket_path = cli.socket.clone().unwrap_or_else(control_socket_path);

    match cli.command {
        Command::NativeSession {
            command: command @ native_session::NativeSessionCommand::Resume { .. },
        } => {
            if let Err(error) = native_session::run(command, &socket_path, cli.json) {
                eprintln!("con: {error:#}");
                std::process::exit(1);
            }
        }
        Command::NativeSession { command } => native_session::run(command, &socket_path, cli.json)?,
        Command::AssetNotices => {
            let notices = std::collections::BTreeMap::from([
                (
                    "Ghostty",
                    include_str!("../../../assets/notices/Ghostty.txt"),
                ),
                (
                    "Rust dependencies",
                    include_str!("../../../assets/notices/Rust.txt"),
                ),
                ("GPUI", include_str!("../../../assets/notices/GPUI.txt")),
                #[cfg(target_os = "macos")]
                (
                    "Sparkle",
                    include_str!("../../../assets/notices/Sparkle.txt"),
                ),
                (
                    "OpenMono",
                    include_str!("../../../assets/fonts/openmono/OFL.txt"),
                ),
                (
                    "Ioskeley Mono",
                    include_str!("../../../assets/fonts/IoskeleyMono-OFL.txt"),
                ),
                (
                    "Phosphor Icons",
                    include_str!("../../../assets/icons/phosphor/LICENSE.txt"),
                ),
                (
                    "LobeHub Icons",
                    include_str!("../../../assets/icons/providers/LICENSE.lobehub.txt"),
                ),
                (
                    "Magpie",
                    include_str!("../../../assets/icons/providers/LICENSE.magpie.txt"),
                ),
            ]);
            if cli.json {
                println!("{}", serde_json::to_string(&notices)?);
            } else {
                for (name, text) in notices {
                    println!("{name}\n{}", text.trim_end());
                }
            }
        }
        Command::Identify => {
            let result = send_command(&socket_path, ControlCommand::SystemIdentify)?;
            print_result(&result, cli.json, render_identify)?;
        }
        Command::Capabilities => {
            let result = send_command(&socket_path, ControlCommand::SystemCapabilities)?;
            print_result(&result, cli.json, render_capabilities)?;
        }
        Command::Tabs { command } => match command {
            TabsCommand::List => {
                let result = send_command(&socket_path, ControlCommand::TabsList)?;
                print_result(&result, cli.json, render_tabs_list)?;
            }
            TabsCommand::New { background } => {
                let result = send_command(&socket_path, ControlCommand::TabsNew { background })?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            TabsCommand::Close(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::TabsClose {
                        tab_index: args.tab,
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
        },
        Command::Panes { command } => match command {
            PanesCommand::Status(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesStatus {
                        tab_index: args.tab.tab,
                        target: SurfaceTarget::new(args.pane_index, args.pane_id, None),
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            PanesCommand::List(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::PanesList {
                        tab_index: args.tab,
                    },
                )?;
                print_result(&result, cli.json, render_panes_list)?;
            }
            PanesCommand::Read(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::PanesRead {
                        tab_index: args.target.tab.tab,
                        target: args.target.target(),
                        lines: args.lines,
                    },
                )?;
                print_result(&result, cli.json, render_content_only)?;
            }
            PanesCommand::Exec(args) => {
                let single_word_with_spaces =
                    matches!(args.command.as_slice(), [word] if word.contains(char::is_whitespace));
                let result = send_command(
                    &socket_path,
                    ControlCommand::PanesExec {
                        tab_index: args.target.tab.tab,
                        target: args.target.target(),
                        command: join_shell_words(args.command),
                    },
                )?;
                print_result(&result, cli.json, render_exec_result)?;
                match result["exit_code"].as_i64() {
                    Some(0) => {}
                    Some(127) if single_word_with_spaces => anyhow::bail!(
                        "Pane command exited with status 127. Pass the program and arguments separately, or use an explicit shell for a command string."
                    ),
                    Some(code) => anyhow::bail!("Pane command exited with status {code}."),
                    None => anyhow::bail!("The terminal did not report the command's exit status."),
                }
            }
            PanesCommand::SendKeys(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::PanesSendKeys {
                        tab_index: args.target.tab.tab,
                        target: args.target.target(),
                        keys: args.keys,
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
            PanesCommand::Create(args) => {
                let wait_timeout_secs = args.readiness.timeout_secs();
                let command = if args.background
                    || args.owner.is_some()
                    || args.title.is_some()
                    || wait_timeout_secs.is_some()
                {
                    ControlCommand::SurfacesSplit {
                        tab_index: args.tab.tab,
                        source: SurfaceTarget::new(None, None, None),
                        location: args.location.into(),
                        title: args.title,
                        wait_timeout_secs,
                        command: args.command,
                        close_pane_when_last: args.owner.is_some(),
                        owner: args.owner,
                        background: args.background,
                    }
                } else {
                    ControlCommand::PanesCreate {
                        tab_index: args.tab.tab,
                        location: args.location.into(),
                        command: args.command,
                    }
                };
                let result = send_command(&socket_path, command)?;
                print_result(&result, cli.json, render_create_result)?;
            }
            PanesCommand::Wait(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::PanesWait {
                        tab_index: args.target.tab.tab,
                        target: args.target.target(),
                        timeout_secs: args.timeout,
                        pattern: args.pattern,
                    },
                )?;
                print_result(&result, cli.json, render_wait_result)?;
            }
            PanesCommand::ProbeShell(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::PanesProbeShell {
                        tab_index: args.tab.tab,
                        target: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
        },
        Command::Tree(args) => {
            let result = send_command(
                &socket_path,
                ControlCommand::TreeGet {
                    tab_index: args.tab,
                },
            )?;
            print_result(&result, cli.json, render_tree)?;
        }
        Command::Surfaces { command } => match command {
            SurfacesCommand::ResumeAgent(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesResumeAgent {
                        tab_index: args.pane.tab.tab,
                        target: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            SurfacesCommand::ForgetAgent(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesForgetAgent {
                        tab_index: args.pane.tab.tab,
                        target: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            SurfacesCommand::Status(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesStatus {
                        tab_index: args.pane.tab.tab,
                        target: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            SurfacesCommand::WaitStatus(args) => {
                let states = if args.states.is_empty() {
                    con_core::control::default_reported_states()
                } else {
                    args.states
                };
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesWaitStatus {
                        tab_index: args.target.pane.tab.tab,
                        target: args.target.target(),
                        after: args.after,
                        record_id: args.record_id,
                        states,
                        timeout_secs: Some(args.timeout),
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            SurfacesCommand::List(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesList {
                        tab_index: args.tab.tab,
                        pane: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_surfaces_list)?;
            }
            SurfacesCommand::Create(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesCreate {
                        tab_index: args.pane.tab.tab,
                        pane: args.pane.target(),
                        title: args.title,
                        command: args.command,
                        owner: args.owner,
                        background: args.background,
                        wait_timeout_secs: args.readiness.timeout_secs(),
                        close_pane_when_last: args.close_pane_when_last,
                    },
                )?;
                print_result(&result, cli.json, render_surface_created)?;
            }
            SurfacesCommand::Split(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesSplit {
                        tab_index: args.source.pane.tab.tab,
                        source: args.source.target(),
                        location: args.location.into(),
                        title: args.title,
                        command: args.command,
                        owner: args.owner,
                        background: args.background,
                        wait_timeout_secs: args.readiness.timeout_secs(),
                        close_pane_when_last: args.close_pane_when_last,
                    },
                )?;
                print_result(&result, cli.json, render_surface_created)?;
            }
            SurfacesCommand::Focus(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesFocus {
                        tab_index: args.pane.tab.tab,
                        target: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
            SurfacesCommand::Rename(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesRename {
                        tab_index: args.target.pane.tab.tab,
                        target: args.target.target(),
                        title: args.title,
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
            SurfacesCommand::Close(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesClose {
                        tab_index: args.target.pane.tab.tab,
                        target: args.target.target(),
                        expected_owner: args.owner,
                        close_empty_owned_pane: args.close_empty_owned_pane,
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
            SurfacesCommand::Read(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesRead {
                        tab_index: args.target.pane.tab.tab,
                        target: args.target.target(),
                        lines: args.lines,
                    },
                )?;
                print_result(&result, cli.json, render_content_only)?;
            }
            SurfacesCommand::SendText(args) => {
                let mut text = join_words(args.text);
                if args.submit {
                    if args.target.pane.tab.tab.is_none() || args.target.surface_id.is_none() {
                        bail!("--submit requires both --tab and --surface-id");
                    }
                    if text.trim().is_empty() || text.chars().any(char::is_control) {
                        bail!("--submit requires one nonblank line without control characters");
                    }
                    // Match surfaces send-key enter, resolving the destination only once.
                    text.push('\n');
                }
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesSendText {
                        tab_index: args.target.pane.tab.tab,
                        target: args.target.target(),
                        text,
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
            SurfacesCommand::SendKey(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesSendKey {
                        tab_index: args.target.pane.tab.tab,
                        target: args.target.target(),
                        key: args.key,
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
            SurfacesCommand::WaitReady(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::SurfacesWaitReady {
                        tab_index: args.target.pane.tab.tab,
                        target: args.target.target(),
                        timeout_secs: args.timeout,
                        pty_only: args.pty_only,
                    },
                )?;
                print_result(&result, cli.json, render_surface_wait)?;
            }
        },
        Command::Tmux { command } => match command {
            TmuxCommand::Inspect(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::TmuxInspect {
                        tab_index: args.tab.tab,
                        target: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            TmuxCommand::List(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::TmuxList {
                        tab_index: args.tab.tab,
                        target: args.target(),
                    },
                )?;
                print_result(&result, cli.json, render_tmux_list)?;
            }
            TmuxCommand::Capture(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::TmuxCapture {
                        tab_index: args.pane.tab.tab,
                        pane: args.pane.target(),
                        target: args.target,
                        lines: args.lines,
                    },
                )?;
                print_result(&result, cli.json, render_tmux_capture)?;
            }
            TmuxCommand::SendKeys(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::TmuxSendKeys {
                        tab_index: args.pane.tab.tab,
                        pane: args.pane.target(),
                        target: args.target,
                        literal_text: args.text,
                        key_names: args.key_names,
                        append_enter: args.enter,
                    },
                )?;
                print_result(&result, cli.json, render_status_only)?;
            }
            TmuxCommand::Run(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::TmuxRun {
                        tab_index: args.pane.tab.tab,
                        pane: args.pane.target(),
                        target: args.target,
                        location: args.location.into(),
                        command: join_shell_words(args.command),
                        window_name: args.window_name,
                        cwd: args.cwd,
                        detached: args.detached,
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
        },
        Command::Agent { command } => match command {
            AgentCommand::Ask(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::AgentAsk {
                        tab_index: args.tab.tab,
                        prompt: join_words(args.prompt),
                        auto_approve_tools: args.auto_approve_tools,
                        timeout_secs: args.timeout,
                    },
                )?;
                print_result(&result, cli.json, render_agent_ask)?;
            }
            AgentCommand::NewConversation(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::AgentNewConversation {
                        tab_index: args.tab,
                    },
                )?;
                print_result(&result, cli.json, render_new_conversation)?;
            }
            AgentCommand::OpenPanelForRequest(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::AgentOpenPanelForRequest {
                        tab_index: args.tab,
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
            AgentCommand::PanelState(args) => {
                let result = send_command(
                    &socket_path,
                    ControlCommand::AgentPanelState {
                        tab_index: args.tab,
                    },
                )?;
                print_result(&result, cli.json, render_pretty_json)?;
            }
        },
        Command::Config { command } => configuration::run(command)?,
        Command::Handoff { command } => handoff::run(command, &socket_path, cli.json)?,
        Command::PtyBridge(args) => run_pty_bridge(args)?,
    }

    Ok(())
}

fn join_words(words: Vec<String>) -> String {
    words.join(" ")
}

fn join_shell_words(words: Vec<String>) -> String {
    words
        .into_iter()
        .map(shell_quote)
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote(word: String) -> String {
    if word.is_empty() {
        return "''".to_string();
    }

    if word
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || "@%_+=:,./-".contains(ch))
    {
        return word;
    }

    format!("'{}'", word.replace('\'', "'\"'\"'"))
}

/// A bidirectional, blocking byte stream connected to the con control
/// endpoint. Backed by a Unix domain socket on Unix and by a Named Pipe
/// (opened as a `File`) on Windows.
enum ControlStream {
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    #[cfg(windows)]
    Pipe(std::fs::File),
}

impl Read for ControlStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            #[cfg(unix)]
            ControlStream::Unix(stream) => stream.read(buf),
            #[cfg(windows)]
            ControlStream::Pipe(file) => file.read(buf),
        }
    }
}

impl Write for ControlStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            #[cfg(unix)]
            ControlStream::Unix(stream) => stream.write(buf),
            #[cfg(windows)]
            ControlStream::Pipe(file) => file.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            #[cfg(unix)]
            ControlStream::Unix(stream) => stream.flush(),
            #[cfg(windows)]
            ControlStream::Pipe(file) => file.flush(),
        }
    }
}

#[cfg(unix)]
fn connect_control_endpoint(path: &Path) -> std::io::Result<ControlStream> {
    std::os::unix::net::UnixStream::connect(path).map(ControlStream::Unix)
}

#[cfg(windows)]
fn connect_control_endpoint(path: &Path) -> std::io::Result<ControlStream> {
    // On Windows, a Named Pipe is opened via `CreateFileW` with the same
    // path that the server passed to `CreateNamedPipeW`. `OpenOptions`
    // wraps both, and the resulting `File` supports duplex I/O.
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map(ControlStream::Pipe)
}

#[cfg(not(any(unix, windows)))]
fn connect_control_endpoint(_path: &Path) -> std::io::Result<ControlStream> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "con-cli is not supported on this target — see docs/impl/windows-port.md",
    ))
}

fn send_command(socket_path: &Path, command: ControlCommand) -> Result<Value> {
    let mut stream = connect_control_endpoint(socket_path).with_context(|| {
        format!(
            "failed to connect to con at {}. Launch con first or pass --socket/CON_SOCKET_PATH.",
            socket_path.display()
        )
    })?;
    #[cfg(target_os = "macos")]
    if matches!(&command, ControlCommand::NativeSessionReport { .. }) {
        // A suspended desktop must not strand a TUI observer or block a hook.
        let ControlStream::Unix(socket) = &stream;
        let timeout = Some(std::time::Duration::from_secs(3));
        socket.set_read_timeout(timeout)?;
        socket.set_write_timeout(timeout)?;
    }
    let request = JsonRpcRequest {
        jsonrpc: JSON_RPC_VERSION.to_string(),
        id: Some(json!(request_id())),
        method: command.method_name().to_string(),
        params: command.params_json(),
    };

    let encoded = serde_json::to_string(&request)?;
    stream.write_all(encoded.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let read = reader.read_line(&mut line)?;
    if read == 0 {
        bail!("con closed the control connection without returning a response");
    }

    let response: JsonRpcResponse =
        serde_json::from_str(&line).context("failed to decode con control response")?;
    if response.jsonrpc != JSON_RPC_VERSION || Some(&response.id) != request.id.as_ref() {
        bail!(
            "Unexpected con control response version or request ID. Check the target before retrying."
        );
    }
    if response.result.is_some() && response.error.is_some() {
        bail!("Ambiguous con control response. Check the target before retrying.");
    }
    if let Some(error) = response.error {
        bail!("{} (code {})", error.message, error.code);
    }

    response
        .result
        .ok_or_else(|| anyhow::anyhow!("con returned an empty control response"))
}

fn request_id() -> String {
    format!(
        "concli-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default()
    )
}

fn print_result(
    value: &Value,
    json_mode: bool,
    plain_renderer: fn(&Value) -> Result<()>,
) -> Result<()> {
    if json_mode {
        println!("{}", serde_json::to_string(value)?);
        return Ok(());
    }
    plain_renderer(value)
}

fn render_identify(value: &Value) -> Result<()> {
    println!(
        "con {}",
        string_field(value, "version").unwrap_or("unknown-version")
    );
    println!(
        "socket: {}",
        string_field(value, "socket_path").unwrap_or("<unknown>")
    );
    println!(
        "active tab: {} of {}",
        value["active_tab_index"].as_u64().unwrap_or(0),
        value["tab_count"].as_u64().unwrap_or(0)
    );
    println!();
    render_capabilities(value)
}

fn render_capabilities(value: &Value) -> Result<()> {
    let methods = value
        .get("methods")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("missing methods array"))?;
    for method in methods {
        let name = method["method"].as_str().unwrap_or("<unknown>");
        let description = method["description"].as_str().unwrap_or("");
        println!("{name:<24} {description}");
    }
    Ok(())
}

fn render_tabs_list(value: &Value) -> Result<()> {
    let tabs = value
        .get("tabs")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("missing tabs array"))?;
    for tab in tabs {
        let marker = if tab["is_active"].as_bool().unwrap_or(false) {
            "*"
        } else {
            " "
        };
        let index = tab["index"].as_u64().unwrap_or(0);
        let pane_count = tab["pane_count"].as_u64().unwrap_or(0);
        let conversation_id = tab["conversation_id"].as_str().unwrap_or("");
        let title = tab["title"].as_str().unwrap_or("Untitled");
        println!(
            "{marker} tab {index:<3} panes={pane_count:<2} conversation={conversation_id}  {title}"
        );
    }
    Ok(())
}

fn render_panes_list(value: &Value) -> Result<()> {
    let panes = value
        .get("panes")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("missing panes array"))?;
    for pane in panes {
        let marker = if pane["is_focused"].as_bool().unwrap_or(false) {
            "*"
        } else {
            " "
        };
        let index = pane["index"].as_u64().unwrap_or(0);
        let pane_id = pane["pane_id"].as_u64().unwrap_or(0);
        let state = pane["terminal_state"].as_str().unwrap_or("unknown");
        let mode = pane["mode"].as_str().unwrap_or("unknown");
        let target = pane
            .get("visible_target")
            .and_then(|v| v.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let cwd = pane["cwd"].as_str().unwrap_or("");
        let title = pane["title"].as_str().unwrap_or("Pane");
        let caps = pane
            .get("control_capabilities")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        println!(
            "{marker} pane {index:<3} id={pane_id:<3} state={state} mode={mode:<14} target={target:<16} cwd={cwd}"
        );
        if !title.is_empty() {
            println!("    title: {title}");
        }
        if let Some(details) = format_pty_details(pane) {
            println!("    {details}");
        }
        if !caps.is_empty() {
            println!("    capabilities: {caps}");
        }
    }
    Ok(())
}

fn format_pty_details(value: &Value) -> Option<String> {
    let foreground_process_group_id = value
        .get("foreground_process_group_id")
        .and_then(Value::as_u64);
    let tty_name = value.get("tty_name").and_then(Value::as_str);
    let support = value.get("observation_support");
    let process_group_id_support = support
        .and_then(|support| support.get("foreground_process_group_id"))
        .and_then(Value::as_bool);
    let tty_name_support = support
        .and_then(|support| support.get("tty_name"))
        .and_then(Value::as_bool);

    let mut details = Vec::with_capacity(2);
    match (process_group_id_support, foreground_process_group_id) {
        (Some(false), _) => {}
        (_, Some(process_group_id)) => {
            details.push(format!("foreground_process_group_id: {process_group_id}"))
        }
        (Some(true), None) => details.push("foreground_process_group_id: unavailable".to_string()),
        (None, None) => {}
    }
    match (tty_name_support, tty_name) {
        (Some(false), _) => {}
        (_, Some(tty_name)) => details.push(format!("tty: {tty_name}")),
        (Some(true), None) => details.push("tty: unavailable".to_string()),
        (None, None) => {}
    }

    (!details.is_empty()).then(|| details.join("  "))
}

fn render_tree(value: &Value) -> Result<()> {
    let tabs = value
        .get("tabs")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("missing tabs array"))?;
    for tab in tabs {
        let marker = if tab["is_active"].as_bool().unwrap_or(false) {
            "*"
        } else {
            " "
        };
        let tab_index = tab["tab_index"].as_u64().unwrap_or(0);
        let title = tab["title"].as_str().unwrap_or("Untitled");
        println!("{marker} tab {tab_index}  {title}");
        let panes = tab
            .get("panes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for pane in panes {
            let pane_marker = if pane["is_focused"].as_bool().unwrap_or(false) {
                "*"
            } else {
                " "
            };
            let pane_index = pane["pane_index"].as_u64().unwrap_or(0);
            let pane_id = pane["pane_id"].as_u64().unwrap_or(0);
            let active_surface_id = pane["active_surface_id"].as_u64().unwrap_or(0);
            println!(
                "  {pane_marker} pane {pane_index:<3} id={pane_id:<3} active_surface={active_surface_id}"
            );
            if let Some(surfaces) = pane.get("surfaces").and_then(Value::as_array) {
                render_surface_rows(surfaces, "      ");
            }
        }
    }
    Ok(())
}

fn render_surfaces_list(value: &Value) -> Result<()> {
    let surfaces = value
        .get("surfaces")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("missing surfaces array"))?;
    render_surface_rows(surfaces, "");
    Ok(())
}

fn render_surface_rows(surfaces: &[Value], prefix: &str) {
    for surface in surfaces {
        let marker = if surface["is_active"].as_bool().unwrap_or(false) {
            "*"
        } else {
            " "
        };
        let pane_index = surface["pane_index"].as_u64().unwrap_or(0);
        let pane_id = surface["pane_id"].as_u64().unwrap_or(0);
        let surface_index = surface["surface_index"].as_u64().unwrap_or(0);
        let surface_id = surface["surface_id"].as_u64().unwrap_or(0);
        let title = surface["title"].as_str().unwrap_or("Surface");
        let cwd = surface["cwd"].as_str().unwrap_or("");
        let state = surface["terminal_state"].as_str().unwrap_or("unknown");
        let owner = surface["owner"].as_str().unwrap_or("");
        println!(
            "{prefix}{marker} surface {surface_index:<3} id={surface_id:<3} pane={pane_index} pane_id={pane_id} state={state} owner={owner} cwd={cwd}"
        );
        if !title.is_empty() {
            println!("{prefix}    title: {title}");
        }
        if let Some(details) = format_pty_details(surface) {
            println!("{prefix}    {details}");
        }
    }
}

fn render_content_only(value: &Value) -> Result<()> {
    print!("{}", value["content"].as_str().unwrap_or(""));
    Ok(())
}

fn render_exec_result(value: &Value) -> Result<()> {
    let output = value["output"].as_str().unwrap_or("");
    print!("{output}");
    if let Some(code) = value.get("exit_code").and_then(Value::as_i64) {
        if !output.ends_with('\n') && !output.is_empty() {
            println!();
        }
        println!("[exit_code={code}]");
    }
    Ok(())
}

fn render_status_only(value: &Value) -> Result<()> {
    if let Some(status) = value["status"].as_str() {
        println!("{status}");
    } else {
        println!("{}", serde_json::to_string_pretty(value)?);
    }
    Ok(())
}

fn render_create_result(value: &Value) -> Result<()> {
    println!(
        "Created pane {} (id {}) in tab {}",
        value["pane_index"].as_u64().unwrap_or(0),
        value["pane_id"].as_u64().unwrap_or(0),
        value["tab_index"].as_u64().unwrap_or(0)
    );
    if let Some(changed) = value["focus_changed"].as_bool() {
        println!(
            "    focus: {}",
            if changed {
                "moved to new terminal"
            } else {
                "unchanged"
            }
        );
    }
    if let Some(status) = value["status"].as_str() {
        println!("    wait: {status}");
    }
    if let Some(state) = value["terminal_state"].as_str() {
        println!("    terminal: {state}");
    }
    if value["terminal_state"] == "starting"
        && let Some(wait) = value["wait_ready"].as_str()
    {
        println!("    wait: {wait}");
    }
    if let Some(details) = format_pty_details(value) {
        println!("    {details}");
    }
    Ok(())
}

fn render_surface_created(value: &Value) -> Result<()> {
    let created_pane = value["created_pane"].as_bool().unwrap_or(false);
    let noun = if created_pane {
        "Created pane surface"
    } else {
        "Created surface"
    };
    println!(
        "{noun} {} (id {}) in pane {} (id {}) on tab {}",
        value["surface_index"].as_u64().unwrap_or(0),
        value["surface_id"].as_u64().unwrap_or(0),
        value["pane_index"].as_u64().unwrap_or(0),
        value["pane_id"].as_u64().unwrap_or(0),
        value["tab_index"].as_u64().unwrap_or(0)
    );
    if let Some(changed) = value["focus_changed"].as_bool() {
        println!(
            "    focus: {}",
            if changed {
                "moved to new terminal"
            } else {
                "unchanged"
            }
        );
    }
    if let Some(status) = value["status"].as_str() {
        println!("    wait: {status}");
    }
    if let Some(state) = value["terminal_state"].as_str() {
        println!("    terminal: {state}");
    }
    if let Some(details) = format_pty_details(value) {
        println!("    {details}");
    }
    Ok(())
}

fn render_wait_result(value: &Value) -> Result<()> {
    let status = value["status"].as_str().unwrap_or("unknown");
    println!("status: {status}");
    let output = value["output"].as_str().unwrap_or("");
    if !output.is_empty() {
        println!();
        print!("{output}");
    }
    Ok(())
}

fn render_surface_wait(value: &Value) -> Result<()> {
    println!(
        "surface {} in pane {}: status={} ready={} alive={} shell={} busy={}",
        value["surface_id"].as_u64().unwrap_or(0),
        value["pane_id"].as_u64().unwrap_or(0),
        value["status"].as_str().unwrap_or("unknown"),
        value["surface_ready"].as_bool().unwrap_or(false),
        value["is_alive"].as_bool().unwrap_or(false),
        value["has_shell_integration"].as_bool().unwrap_or(false),
        value["is_busy"].as_bool().unwrap_or(false)
    );
    if let Some(details) = format_pty_details(value) {
        println!("    {details}");
    }
    Ok(())
}

fn render_tmux_list(value: &Value) -> Result<()> {
    let Some(panes) = value
        .get("snapshot")
        .and_then(|snapshot| snapshot.get("panes"))
        .and_then(Value::as_array)
    else {
        return render_pretty_json(value);
    };

    for pane in panes {
        let session = pane["session_name"].as_str().unwrap_or("?");
        let window = pane["window_index"].as_u64().unwrap_or(0);
        let window_name = pane["window_name"].as_str().unwrap_or("");
        let pane_index = pane["pane_index"].as_u64().unwrap_or(0);
        let target = pane["target"].as_str().unwrap_or("");
        let command = pane["current_command"].as_str().unwrap_or("");
        let cwd = pane["current_path"].as_str().unwrap_or("");
        println!(
            "{session}:{window}.{pane_index}  target={target:<12} command={command:<16} cwd={cwd}"
        );
        if !window_name.is_empty() {
            println!("    window: {window_name}");
        }
    }
    Ok(())
}

fn render_tmux_capture(value: &Value) -> Result<()> {
    let content = value
        .get("capture")
        .and_then(|capture| capture.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("");
    print!("{content}");
    Ok(())
}

fn render_agent_ask(value: &Value) -> Result<()> {
    let content = value
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("");
    print!("{content}");
    if !content.ends_with('\n') && !content.is_empty() {
        println!();
    }
    Ok(())
}

fn render_new_conversation(value: &Value) -> Result<()> {
    println!(
        "Started new conversation {} on tab {}",
        value["conversation_id"].as_str().unwrap_or(""),
        value["tab_index"].as_u64().unwrap_or(0)
    );
    Ok(())
}

fn render_pretty_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn string_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pty_bridge_literal_command_keeps_leading_dash_arguments() {
        let cli = Cli::try_parse_from([
            "con-cli",
            "pty-bridge",
            "--socket",
            "/tmp/con bridge.sock",
            "--program",
            "/bin/sh",
            "--literal-command",
            "--",
            "-c",
            "printf '%s' ready",
        ])
        .expect("parse literal PTY bridge command");

        let Command::PtyBridge(args) = cli.command else {
            panic!("expected PTY bridge command");
        };
        assert!(args.literal_command);
        assert_eq!(
            args.program.as_deref(),
            Some(std::ffi::OsStr::new("/bin/sh"))
        );
        assert_eq!(
            args.args,
            [
                std::ffi::OsString::from("-c"),
                std::ffi::OsString::from("printf '%s' ready"),
            ]
        );
    }

    #[test]
    fn pty_bridge_accepts_hyphen_prefixed_cwd_and_program() {
        let cli = Cli::try_parse_from([
            "con-cli",
            "pty-bridge",
            "--socket",
            "/tmp/con.sock",
            "--cwd",
            "-workspace",
            "--program",
            "-tool",
            "--literal-command",
        ])
        .expect("parse hyphen-prefixed PTY bridge operands");

        let Command::PtyBridge(args) = cli.command else {
            panic!("expected PTY bridge command");
        };
        assert_eq!(args.cwd, Some(PathBuf::from("-workspace")));
        assert_eq!(args.program, Some(std::ffi::OsString::from("-tool")));
    }

    #[test]
    fn pty_details_render_values_capabilities_and_legacy_responses() {
        assert_eq!(
            format_pty_details(&json!({
                "foreground_process_group_id": 42,
                "tty_name": "/dev/ttys001",
                "observation_support": {
                    "foreground_process_group_id": true,
                    "tty_name": true,
                },
            }))
            .as_deref(),
            Some("foreground_process_group_id: 42  tty: /dev/ttys001")
        );
        assert_eq!(
            format_pty_details(&json!({ "tty_name": "/dev/ttys001" })).as_deref(),
            Some("tty: /dev/ttys001")
        );
        assert_eq!(
            format_pty_details(&json!({
                "observation_support": {
                    "foreground_process_group_id": true,
                    "tty_name": true,
                },
            }))
            .as_deref(),
            Some("foreground_process_group_id: unavailable  tty: unavailable")
        );
        assert_eq!(
            format_pty_details(&json!({
                "foreground_process_group_id": 42,
                "tty_name": "/dev/ttys001",
                "observation_support": {
                    "foreground_process_group_id": false,
                    "tty_name": false,
                },
            })),
            None
        );
        assert_eq!(format_pty_details(&json!({})), None);
    }
}

#[cfg(test)]
mod program_status_cli_tests {
    use super::*;

    #[test]
    fn wait_status_requires_cursor_and_validates_states_and_deadlines() {
        assert!(Cli::try_parse_from(["con-cli", "surfaces", "wait-status"]).is_err());
        for invalid in ["0", "301"] {
            assert!(
                Cli::try_parse_from([
                    "con-cli",
                    "surfaces",
                    "wait-status",
                    "--after",
                    "cursor",
                    "--timeout",
                    invalid
                ])
                .is_err()
            );
        }
        assert!(
            Cli::try_parse_from([
                "con-cli",
                "surfaces",
                "wait-status",
                "--after",
                "cursor",
                "--state",
                "bogus"
            ])
            .is_err()
        );
        let cli = Cli::try_parse_from([
            "con-cli",
            "surfaces",
            "wait-status",
            "--tab",
            "2",
            "--surface-id",
            "7",
            "--after",
            "cursor",
            "--state",
            "done",
            "--state",
            "blocked",
        ])
        .unwrap();
        let Command::Surfaces {
            command: SurfacesCommand::WaitStatus(args),
        } = cli.command
        else {
            panic!("wrong command")
        };
        assert_eq!(args.target.pane.tab.tab, Some(2));
        assert_eq!(args.target.surface_id, Some(7));
        assert_eq!(
            args.states,
            vec![
                con_core::program_observation::ReportedState::Done,
                con_core::program_observation::ReportedState::Blocked
            ]
        );
    }
}
