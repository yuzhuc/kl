use kl_policy::ExecPolicy;
use kl_tui::client::{
    ClientError, ClientOptions, HandshakeInfo, RpcClient, connect_or_start, handshake, locate_core,
};
use kl_tui::protocol::exec::{ExecEvent, TurnItemProjector};
use kl_tui::protocol::{
    self, ApprovalDecision, CoreEvent, HookListResult, MCP_EVENT_METHOD, McpEventKind,
    McpEventParams, McpInspectResult, McpPromptGetResult, McpResourceReadResult,
    McpResourceSubscribeResult, McpResourceUnsubscribeResult, PROTOCOL_VERSION,
    PermissionGrantScope, PermissionGrantScope as GrantScope, RequestPermissionProfile,
    SessionContextResult, SessionNewContextResult, StructuredOutputMode, UserInputAction,
    UserInputAnswer, UserQuestion, methods,
};
use kl_tui::runtime::{self, RuntimeError, RuntimeOptions};
use kl_tui::session::{EventPoll, SessionClient, SessionOptions};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const COMMANDS: [&str; 37] = [
    "chat",
    "run",
    "exec",
    "resume",
    "fork",
    "doctor",
    "features",
    "debug",
    "ping",
    "provider",
    "auth",
    "model",
    "plugin",
    "review",
    "audit",
    "config",
    "serve",
    "daemon",
    "agents",
    "subagent",
    "side",
    "hooks",
    "mcp",
    "sandbox",
    "completion",
    "archive",
    "unarchive",
    "delete",
    "search",
    "context",
    "new-context",
    "worktree",
    "queue",
    "goal",
    "execpolicy",
    "version",
    "help",
];

#[derive(Debug)]
pub enum CliError {
    Usage(String),
    Client(ClientError),
    Io(io::Error),
    Config(String),
    Validation(String),
    Cancelled,
}

impl From<ClientError> for CliError {
    fn from(error: ClientError) -> Self {
        Self::Client(error)
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage(message) => write!(formatter, "{message}"),
            Self::Client(error) => write!(formatter, "{error}"),
            Self::Io(error) => write!(formatter, "{error}"),
            Self::Config(message) => write!(formatter, "{message}"),
            Self::Validation(message) => write!(formatter, "{message}"),
            Self::Cancelled => write!(formatter, "cancelled"),
        }
    }
}

impl From<io::Error> for CliError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub command: String,
    pub positionals: Vec<String>,
    pub core_path: Option<String>,
    pub config_path: Option<String>,
    pub home_path: Option<String>,
    pub workspace: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub session: Option<String>,
    pub socket_name: Option<String>,
    pub base_ref: Option<String>,
    pub strict: bool,
    pub review_mode: Option<String>,
    pub quality: Option<String>,
    pub agent: Option<String>,
    pub auto_approve: bool,
    pub archived: bool,
    pub verbose: bool,
    pub json: bool,
    pub include_hidden: bool,
    pub no_alt_screen: bool,
    pub images: Vec<String>,
    pub output_last_message: Option<String>,
    pub output_schema: Option<String>,
    pub skip_git_repo_check: bool,
    pub last: bool,
    pub all_sessions: bool,
    pub ephemeral: bool,
    pub uncommitted: bool,
    pub commit: Option<String>,
    pub review_title: Option<String>,
    pub rules: Vec<String>,
    pub pretty: bool,
    pub resolve_host_executables: bool,
    pub trust: bool,
    pub help: bool,
    pub version: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            command: "chat".to_owned(),
            positionals: Vec::new(),
            core_path: None,
            config_path: None,
            home_path: None,
            workspace: None,
            provider: None,
            model: None,
            session: None,
            socket_name: None,
            base_ref: None,
            strict: false,
            review_mode: None,
            quality: None,
            agent: None,
            auto_approve: false,
            archived: false,
            verbose: false,
            json: false,
            include_hidden: false,
            no_alt_screen: false,
            images: Vec::new(),
            output_last_message: None,
            output_schema: None,
            skip_git_repo_check: false,
            last: false,
            all_sessions: false,
            ephemeral: false,
            uncommitted: false,
            commit: None,
            review_title: None,
            rules: Vec::new(),
            pretty: false,
            resolve_host_executables: false,
            trust: false,
            help: false,
            version: false,
        }
    }
}

impl Options {
    fn client_options(&self) -> ClientOptions {
        ClientOptions {
            client_name: Some("kl-tui".to_owned()),
            core_path: self.core_path.as_ref().map(PathBuf::from),
            config_path: self.config_path.as_ref().map(PathBuf::from),
            home_path: self.home_path.as_ref().map(PathBuf::from),
            verbose: self.verbose,
            ..ClientOptions::default()
        }
    }

    fn session_options(&self) -> SessionOptions {
        SessionOptions {
            session_id: self.session.clone(),
            workspace: self.workspace.as_ref().map(PathBuf::from),
            provider: self.provider.clone(),
            model: self.model.clone(),
            quality: self.quality.clone(),
            agent: self.agent.clone(),
            reasoning_effort: None,
            prompt_cache_key: None,
            ephemeral: self.ephemeral,
            skip_initial_replay: true,
        }
    }

    fn task_text(&self) -> String {
        self.positionals.join(" ").trim().to_owned()
    }

    fn to_client_options(&self) -> ClientOptions {
        self.client_options()
    }
}

pub fn parse_args(args: Vec<String>) -> Result<Options, String> {
    let mut options = Options::default();
    let mut command_set = false;
    let mut trailing_args = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].clone();
        if trailing_args {
            options.positionals.push(arg);
            index += 1;
            continue;
        }
        match arg.as_str() {
            "--" => trailing_args = true,
            "--core" => options.core_path = Some(take_value(&args, &mut index, &arg)?),
            "--config" => options.config_path = Some(take_value(&args, &mut index, &arg)?),
            "--home" => options.home_path = Some(take_value(&args, &mut index, &arg)?),
            "--workspace" | "--cd" | "-C" => {
                options.workspace = Some(take_value(&args, &mut index, &arg)?)
            }
            "--provider" => options.provider = Some(take_value(&args, &mut index, &arg)?),
            "--model" => options.model = Some(take_value(&args, &mut index, &arg)?),
            "--session" => options.session = Some(take_value(&args, &mut index, &arg)?),
            "--socket" => options.socket_name = Some(take_value(&args, &mut index, &arg)?),
            "--base" => options.base_ref = Some(take_value(&args, &mut index, &arg)?),
            "--strict" => options.strict = true,
            "--mode" => {
                let value = take_value(&args, &mut index, &arg)?;
                if !matches!(value.as_str(), "quick" | "standard" | "strict") {
                    return Err(format!("unknown review mode: {value}"));
                }
                options.review_mode = Some(value);
            }
            "--quality" => {
                let value = take_value(&args, &mut index, &arg)?;
                if !matches!(value.as_str(), "fast" | "balanced" | "deep") {
                    return Err(format!("unknown quality mode: {value}"));
                }
                options.quality = Some(value);
            }
            "--agent" => {
                let value = take_value(&args, &mut index, &arg)?;
                if value.trim().is_empty() {
                    return Err("--agent requires an id".to_owned());
                }
                options.agent = Some(value);
            }
            "--image" | "-i" => options.images.push(take_value(&args, &mut index, &arg)?),
            "--output-last-message" | "-o" => {
                options.output_last_message = Some(take_value(&args, &mut index, &arg)?)
            }
            "--output-schema" => options.output_schema = Some(take_value(&args, &mut index, &arg)?),
            "--skip-git-repo-check" => options.skip_git_repo_check = true,
            "--last" => options.last = true,
            "--all" => options.all_sessions = true,
            "--ephemeral" => options.ephemeral = true,
            "--uncommitted" => options.uncommitted = true,
            "--commit" => options.commit = Some(take_value(&args, &mut index, &arg)?),
            "--title" => options.review_title = Some(take_value(&args, &mut index, &arg)?),
            "--rules" => options.rules.push(take_value(&args, &mut index, &arg)?),
            "--pretty" => options.pretty = true,
            "--resolve-host-executables" => options.resolve_host_executables = true,
            "--trust" => options.trust = true,
            "--json" => options.json = true,
            "--hidden" => options.include_hidden = true,
            "--no-alt-screen" => options.no_alt_screen = true,
            "--archived" => options.archived = true,
            "--yes" | "-y" => options.auto_approve = true,
            "--verbose" | "-v" => options.verbose = true,
            "--help" | "-h" => options.help = true,
            "--version" | "-V" => options.version = true,
            "-" => options.positionals.push(arg),
            _ if arg.starts_with('-') => {
                if options.command == "execpolicy"
                    && options.positionals.len() == 1
                    && options.positionals[0] == "check"
                {
                    options.positionals.push(arg);
                    trailing_args = true;
                } else {
                    return Err(format!("unknown option: {arg}"));
                }
            }
            _ => {
                if !command_set && COMMANDS.contains(&arg.as_str()) {
                    options.command = arg;
                    command_set = true;
                } else {
                    let starts_execpolicy_command = options.command == "execpolicy"
                        && options.positionals.len() == 1
                        && options.positionals[0] == "check";
                    options.positionals.push(arg);
                    if starts_execpolicy_command {
                        trailing_args = true;
                    }
                }
            }
        }
        index += 1;
    }
    if options.version {
        options.command = "version".to_owned();
    } else if options.help {
        options.command = "help".to_owned();
    }
    Ok(options)
}

fn take_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    if *index + 1 >= args.len() {
        return Err(format!("missing value for {flag}"));
    }
    *index += 1;
    Ok(args[*index].clone())
}

pub fn run(mut options: Options) -> Result<i32, CliError> {
    if options.command == "resume"
        && !options.last
        && options
            .session
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none()
        && !options.positionals.is_empty()
    {
        options.session = Some(options.positionals.remove(0));
    }
    let ui = Ui::new();
    if options.trust
        && !matches!(
            options.command.as_str(),
            "help" | "version" | "completion" | "serve"
        )
    {
        trust_workspace(&options)?;
    }
    match options.command.as_str() {
        "version" => {
            ui.line(&format!(
                "kl {} (protocol {PROTOCOL_VERSION})",
                protocol::CLIENT_VERSION
            ));
            Ok(0)
        }
        "help" => {
            print_help(&ui);
            Ok(0)
        }
        "doctor" => doctor(&options, &ui),
        "features" => features_command(&options, &ui),
        "debug" => debug_command(&options, &ui),
        "ping" => ping(&options, &ui),
        "run" | "exec" => run_task(&options, &ui),
        "chat" => chat(&options, &ui),
        "resume" => resume(&options, &ui),
        "fork" => fork_command(&options, &ui),
        "archive" => archive_command(&options, &ui, true),
        "unarchive" => archive_command(&options, &ui, false),
        "delete" => delete_command(&options, &ui),
        "search" => search_command(&options, &ui),
        "context" => context_command(&options, &ui),
        "new-context" => new_context_command(&options, &ui),
        "agents" => agents_command(&options, &ui),
        "subagent" => subagent_command(&options, &ui),
        "side" => side_command(&options, &ui),
        "hooks" => hooks_command(&options, &ui),
        "mcp" => mcp_command(&options, &ui),
        "sandbox" => sandbox_command(&options, &ui),
        "completion" => completion_command(&options),
        "provider" => provider_command(&options, &ui),
        "auth" => auth_command(&options, &ui),
        "model" => model_command(&options, &ui),
        "plugin" => plugin_command(&options, &ui),
        "review" => review_command(&options, &ui),
        "audit" => audit_command(&options, &ui),
        "config" => config_command(&options, &ui),
        "worktree" => worktree_command(&options, &ui),
        "queue" => queue_command(&options, &ui),
        "goal" => goal_command(&options, &ui),
        "execpolicy" => execpolicy_command(&options, &ui),
        "serve" => serve_command(&options),
        "daemon" => daemon_command(&options, &ui),
        other => {
            ui.error(&format!("unknown command: {other}"));
            print_help(&ui);
            Ok(64)
        }
    }
}

struct Ui {
    color_out: bool,
    color_err: bool,
    silent: bool,
}

impl Ui {
    fn new() -> Self {
        let color = std::env::var_os("NO_COLOR").is_none();
        Self {
            color_out: color && io::stdout().is_terminal(),
            color_err: color && io::stderr().is_terminal(),
            silent: false,
        }
    }

    fn header(&self, text: &str) {
        if self.silent {
            return;
        }
        println!("{}", self.paint_out("1", text));
    }

    fn line(&self, text: &str) {
        if self.silent {
            return;
        }
        println!("{text}");
    }

    fn error(&self, text: &str) {
        eprintln!("{}", self.paint_err("31", text));
    }

    fn warning(&self, text: &str) {
        eprintln!("{}", self.paint_err("33", text));
    }

    fn check(&self, name: &str, ok: bool, detail: &str) {
        if self.silent {
            return;
        }
        let status = if ok {
            self.paint_out("32", "ok")
        } else {
            self.paint_out("31", "fail")
        };
        println!("  [{status}] {name:<20} {detail}");
    }

    fn delta(&self, text: &str) {
        if self.silent {
            return;
        }
        print!("{text}");
        let _ = io::stdout().flush();
    }

    fn diff(&self, diff: &str) {
        if self.silent {
            return;
        }
        for line in diff.split('\n') {
            if line.starts_with('+') && !line.starts_with("+++") {
                println!("{}", self.paint_out("32", line));
            } else if line.starts_with('-') && !line.starts_with("---") {
                println!("{}", self.paint_out("31", line));
            } else if line.starts_with("@@") {
                println!("{}", self.paint_out("36", line));
            } else {
                println!("{line}");
            }
        }
    }

    fn paint_out(&self, code: &str, text: &str) -> String {
        if self.color_out {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    fn paint_err(&self, code: &str, text: &str) -> String {
        if self.color_err {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }
}

struct CoreClient {
    rpc: Arc<RpcClient>,
    handshake: HandshakeInfo,
    events: mpsc::Receiver<Value>,
    server_mode: bool,
}

impl CoreClient {
    fn connect(options: &Options) -> Result<Self, CliError> {
        let client_options = options.to_client_options();
        let (tx, rx) = mpsc::channel();
        let (rpc, server_mode) = connect_or_start(&client_options, tx)?;
        let handshake = handshake(&rpc, &client_options)?;
        Ok(Self {
            rpc,
            handshake,
            events: rx,
            server_mode,
        })
    }

    fn request(&self, method: &str, params: Option<Value>) -> Result<Value, CliError> {
        self.rpc.request(method, params).map_err(CliError::Client)
    }

    fn recv_event(&self, timeout: Duration) -> Result<Value, mpsc::RecvTimeoutError> {
        self.events.recv_timeout(timeout)
    }
}

fn print_help(ui: &Ui) {
    ui.line(HELP_TEXT.trim_end());
}

const HELP_TEXT: &str = r#"
kl - terminal client for the KL coding agent

Usage:
  kl                         interactive chat (alias: kl chat)
  kl chat                    start or continue a session
  kl run "<task>"            run one task and exit
  kl exec [task]             run one task non-interactively (alias: run; stdin if omitted or -)
  kl exec resume [session] [prompt]  resume a saved session (--last picks newest)
  kl exec fork [session] [prompt]    fork and optionally run a prompt
  kl exec review (--uncommitted|--base <ref>|--commit <sha>|prompt)
  kl resume [session]        resume a session or list saved sessions (--last)
  kl fork [session]          fork a session (defaults to the most recent)
  kl doctor                  check the core and environment
  kl features                list capabilities advertised by Core
  kl debug                   show Core features, diagnostics and redacted config
  kl ping                    verify the core handshake
  kl provider list           list configured providers
  kl provider models <id>    discover models exposed by a provider
  kl provider add            add a provider interactively
  kl provider enable <id>    enable a provider
  kl provider disable <id>   disable a provider
  kl auth set <provider>     save a masked API key
  kl model list              list configured models
  kl model select            choose the default provider/model
  kl plugin list             list installed sidecar plugins
  kl plugin install <path>   install a local plugin directory
  kl plugin reload <id>      reload a plugin without restarting core
  kl plugin enable <id>      enable a plugin
  kl plugin disable <id>     drain and disable a plugin
  kl agents                  open the local agent command center
  kl agents list             print sessions with agent status and pin metadata
  kl agents presets          list agent presets
  kl agents pin <id> [on|off]  pin or unpin a session
  kl agents hide <id> [on|off] hide or show a session
  kl agents stop <id>        stop a running session turn
  kl agents rename <id> <name> rename a session
  kl agents fork <id>        fork a session
  kl agents archive <id>     archive a session
  kl agents unarchive <id>   restore an archived session
  kl agents delete <id>      permanently delete a session
  kl subagent list [--session <parent>]        list persistent subagents
  kl subagent spawn <prompt> [--session <id>]  spawn a read-only child session
  kl subagent show <id>                        inspect one subagent
  kl subagent message <id> <prompt>            continue or steer a subagent
  kl subagent wait <id> [timeout_ms]           wait for a subagent turn
  kl subagent interrupt <id>                   cancel a running subagent
  kl subagent close <id>                       stop and close a subagent
  kl subagent resume <id>                      reopen a closed subagent
  kl side list [--session <parent>]            list persistent side conversations
  kl side start <parent> [reuse]               start or reuse a side conversation
  kl side close <id>                           discard an idle side conversation
  kl hooks [event]           list configured lifecycle hooks
  kl mcp [list]              list MCP tools
  kl mcp inspect             show MCP servers, resources, templates and prompts
  kl mcp reload              reload mcp.toml and reconnect MCP servers
  kl mcp read <server> <uri> read an MCP resource
  kl mcp subscribe <server> <uri>    subscribe to MCP resource updates
  kl mcp unsubscribe <server> <uri>  stop MCP resource updates
  kl mcp watch [timeout_ms]  stream MCP notifications as events
  kl mcp prompt <server> <name> [key=value ...]  get an MCP prompt
  kl sandbox                 show sandbox capabilities and approval mode
  kl archive <session>       archive a saved session
  kl unarchive <session>     unarchive a saved session
  kl delete <session>        permanently delete a saved session (asks first)
  kl search <query>          search conversation text across sessions
  kl context <session>       show context budget, remaining tokens and sources
  kl new-context <session>   start a fresh context window without deleting history
  kl review [--base <ref>]   review the current diff
  kl audit [limit]           show recent audit records
  kl config                  show the redacted configuration
  kl worktree [list] --session <id>       list managed git worktrees
  kl worktree create <name> --session <id>  create a detached worktree
  kl worktree remove <name> --session <id>  remove a worktree (asks first)
  kl queue <session> [list]        list persisted queued prompts
  kl queue <session> add <prompt>  append a queued prompt
  kl queue <session> remove <id>   remove a queued prompt
  kl queue <session> run           start the next queued prompt
  kl queue <session> steer <prompt> steer the active turn or queue it
  kl goal <session> [get]          show the persisted session goal
  kl goal <session> set <objective> create or activate a goal
  kl goal <session> pause|resume|complete  update goal status
  kl goal <session> clear          clear the persisted session goal
  kl execpolicy check --rules <path>... <command...>  evaluate execpolicy rules
  kl serve [--socket name]   run the local core server in the foreground
  kl daemon [status]         show background core status (default)
  kl daemon start            start the background core daemon
  kl daemon stop             stop the background core daemon
  kl daemon restart          restart the background core daemon
  kl completion [shell]      print shell completion (bash|zsh|fish|powershell)
  kl version                 print versions

Options:
  --core <path>              path to kl-core
  --config <path>            KL config file (TOML)
  --home <path>              session/audit home (default ~/.kl)
  --workspace <path>, -C     workspace root (alias: --cd)
  --provider <id>            override provider
  --model <id>               override model
  --session <id>             target a specific session
  --image <path>, -i         attach a file to run/exec (repeatable)
  --output-last-message <path>, -o  write the final reply to a file (run/exec)
  --output-schema <path>     request structured JSON output and validate it against a schema
  --skip-git-repo-check      accept non-git workspaces (KL already allows them)
  --last                     select the most recent session
  --all                      disable workspace filtering for session lookup
  --ephemeral                keep run/exec session files in memory only
  --json                     emit JSONL for run/exec; JSON where supported
  --hidden                   include hidden sessions in kl agents
  --no-alt-screen            keep the interactive UI in the primary terminal screen
  --archived                 search archived sessions instead of active ones
  --socket <name>            local server endpoint name (serve/daemon)
  --base <ref>               review changes since a git ref
  --uncommitted              review staged, unstaged and untracked changes
  --commit <sha>             review changes introduced by a commit
  --title <title>            display a commit review title (requires --commit)
  --rules <path>             execpolicy rule file (repeatable)
  --pretty                   pretty-print execpolicy JSON
  --resolve-host-executables resolve absolute command paths for execpolicy
  --trust                    save this project as trusted for project .kl/rules
  --strict                   show low-confidence review findings
  --mode <mode>              review mode: quick|standard|strict
  --quality <mode>           quality mode: fast|balanced|deep
  --agent <preset>           agent: build|plan|explore|review|verify|deep
  --yes, -y                  auto-confirm prompts and tool requests
  --verbose, -v              show core diagnostics
"#;

fn trust_workspace(options: &Options) -> Result<(), CliError> {
    let client = CoreClient::connect(options)?;
    let raw = match options.workspace.as_deref() {
        Some(path) if path.trim().starts_with('~') => path.trim().to_owned(),
        Some(path) => std::path::absolute(path)?.to_string_lossy().into_owned(),
        None => std::env::current_dir()?.to_string_lossy().into_owned(),
    };
    client.request(methods::WORKSPACE_TRUST, Some(json!({"workspace": raw})))?;
    Ok(())
}

fn doctor(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let ping = client.request(methods::PING, Some(json!({"nonce": "doctor"})))?;
    let doctor = client.request(methods::DOCTOR, None)?;
    ui.header("KL doctor");
    ui.check(
        "core",
        true,
        &format!(
            "{} {}",
            client.handshake.server_name, client.handshake.server_version
        ),
    );
    ui.check(
        "protocol",
        true,
        &format!("v{}", client.handshake.protocol_version),
    );
    ui.check(
        "ping",
        ping["pong"].as_bool().unwrap_or(false),
        &ping["server_time_unix_ms"]
            .as_i64()
            .unwrap_or(0)
            .to_string(),
    );
    if let Some(checks) = doctor["checks"].as_array() {
        for check in checks {
            ui.check(
                check["name"].as_str().unwrap_or("?"),
                check["ok"].as_bool().unwrap_or(false),
                check["detail"].as_str().unwrap_or(""),
            );
        }
    }
    Ok(if doctor["ok"].as_bool().unwrap_or(false) {
        0
    } else {
        2
    })
}

fn features_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let handshake = &client.handshake;
    if options.json {
        println!(
            "{}",
            json!({
                "server_name": handshake.server_name,
                "server_version": handshake.server_version,
                "protocol_version": handshake.protocol_version,
                "features": handshake.features,
            })
        );
        return Ok(0);
    }
    ui.header("Core features");
    ui.line(&format!(
        "{} {} (protocol v{})",
        handshake.server_name, handshake.server_version, handshake.protocol_version
    ));
    if handshake.features.is_empty() {
        ui.line("no features advertised");
    } else {
        for feature in &handshake.features {
            ui.line(&format!("  {feature}"));
        }
    }
    Ok(0)
}

fn debug_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let doctor = client.request(methods::DOCTOR, None)?;
    let config = client.request(methods::CONFIG_GET, Some(json!({})))?;
    let handshake = &client.handshake;
    if options.json {
        println!(
            "{}",
            json!({
                "server_name": handshake.server_name,
                "server_version": handshake.server_version,
                "protocol_version": handshake.protocol_version,
                "features": handshake.features,
                "doctor": doctor,
                "config": config,
            })
        );
        return Ok(0);
    }
    ui.header("KL debug");
    ui.line(&format!(
        "core: {} {} (protocol v{})",
        handshake.server_name, handshake.server_version, handshake.protocol_version
    ));
    ui.line(&format!("features: {}", handshake.features.join(", ")));
    ui.line(&format!(
        "doctor: {} ({} check(s))",
        if doctor["ok"].as_bool().unwrap_or(false) {
            "ok"
        } else {
            "failed"
        },
        doctor["checks"].as_array().map_or(0, Vec::len)
    ));
    if let Some(checks) = doctor["checks"].as_array() {
        for check in checks {
            ui.line(&format!(
                "  [{}] {}: {}",
                if check["ok"].as_bool().unwrap_or(false) {
                    "ok"
                } else {
                    "fail"
                },
                check["name"].as_str().unwrap_or("?"),
                check["detail"].as_str().unwrap_or("")
            ));
        }
    }
    ui.line("config:");
    ui.line(&pretty_json(&config));
    Ok(0)
}

fn ping(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let start = Instant::now();
    let ping = client.request(methods::PING, Some(json!({"nonce": "ping"})))?;
    let elapsed = start.elapsed();
    if !ping["pong"].as_bool().unwrap_or(false) {
        ui.error("core did not pong");
        return Ok(1);
    }
    ui.line(&format!(
        "pong from {} {} in {} ms (protocol {})",
        client.handshake.server_name,
        client.handshake.server_version,
        elapsed.as_millis(),
        client.handshake.protocol_version
    ));
    Ok(0)
}

fn run_task(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    if options.command == "exec" {
        match options.positionals.first().map(String::as_str) {
            Some("resume") => return exec_resume(options, ui),
            Some("fork") => return exec_fork(options, ui),
            Some("review") => return exec_review(options, ui),
            _ => {}
        }
        if options.last {
            return exec_resume_source(options, ui, None, true);
        }
        if options.ephemeral && options.session.is_some() {
            return exec_resume_source(options, ui, options.session.clone(), false);
        }
    }
    let task = resolve_task_text(options)?;
    let output_schema = options
        .output_schema
        .as_deref()
        .map(load_output_schema)
        .transpose()?;
    let session = open_session(options)?;
    let mut attachment_ids = Vec::new();
    for image in &options.images {
        let (name, media_type, bytes) =
            kl_tui::attachments::prepare_file(Path::new(image)).map_err(CliError::Usage)?;
        let reference = session.upload_attachment(&name, &media_type, &bytes)?;
        attachment_ids.push(reference.attachment_id);
    }
    let snapshot = session.snapshot();
    if options.json {
        let outcome = match run_turn_json(
            &session,
            &snapshot.session_id,
            &task,
            attachment_ids,
            output_schema.clone(),
            options.auto_approve,
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                cleanup_ephemeral(&session, options);
                return Err(error);
            }
        };
        if let Err(message) = validate_outcome(&outcome, output_schema.as_ref()) {
            let message = format!("output schema validation failed: {message}");
            write_exec_event(&ExecEvent::Error {
                message: message.clone(),
            })?;
            cleanup_ephemeral(&session, options);
            return Err(CliError::Validation(message));
        }
        if outcome.status != "failed" {
            if let Some(path) = options.output_last_message.as_deref() {
                std::fs::write(path, &outcome.text)?;
            }
        }
        write_exec_event(&ExecEvent::KlResult {
            session_id: snapshot.session_id.clone(),
            status: outcome.status.clone(),
            text: outcome.text.clone(),
        })?;
        cleanup_ephemeral(&session, options);
        return Ok(match outcome.status.as_str() {
            "failed" => 1,
            "cancelled" => 130,
            _ => 0,
        });
    }
    ui.line(&format!(
        "session {} | {}/{}",
        snapshot.session_id, snapshot.provider, snapshot.model
    ));
    let outcome = match run_turn_plain(
        &session,
        &task,
        attachment_ids,
        output_schema.as_ref(),
        ui,
        options.auto_approve,
        options.verbose,
    ) {
        Ok(outcome) => outcome,
        Err(error) => {
            cleanup_ephemeral(&session, options);
            return Err(error);
        }
    };
    if outcome.status == "failed" {
        ui.error(&outcome.text);
        cleanup_ephemeral(&session, options);
        return Ok(1);
    }
    if let Err(message) = validate_outcome(&outcome, output_schema.as_ref()) {
        cleanup_ephemeral(&session, options);
        return Err(CliError::Validation(format!(
            "output schema validation failed: {message}"
        )));
    }
    if let Some(path) = options.output_last_message.as_deref() {
        std::fs::write(path, &outcome.text)?;
    }
    ui.line(&format!("turn {}", outcome.status));
    cleanup_ephemeral(&session, options);
    Ok(if outcome.status == "cancelled" {
        130
    } else {
        0
    })
}

fn cleanup_ephemeral(session: &SessionClient, options: &Options) {
    if options.ephemeral {
        let _ = session.request(
            methods::SESSION_DELETE,
            Some(json!({"session_id": session.session_id()})),
        );
    }
}

fn exec_resume(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let mut effective = options.clone();
    if effective.positionals.first().map(String::as_str) == Some("resume") {
        effective.positionals.remove(0);
    }
    if options.last && options.session.is_some() {
        return Err(CliError::Usage(
            "--last cannot be combined with --session".to_owned(),
        ));
    }
    let (selector, last) = if options.last {
        (None, true)
    } else if let Some(session) = options
        .session
        .clone()
        .filter(|value| !value.trim().is_empty())
    {
        (Some(session), false)
    } else if !effective.positionals.is_empty() {
        (Some(effective.positionals.remove(0)), false)
    } else {
        return Err(CliError::Usage(
            "exec resume requires a session id or --last".to_owned(),
        ));
    };
    effective.command = "run".to_owned();
    exec_resume_source(&effective, ui, selector, last)
}

fn exec_resume_source(
    options: &Options,
    ui: &Ui,
    selector: Option<String>,
    last: bool,
) -> Result<i32, CliError> {
    let mut effective = options.clone();
    effective.command = "run".to_owned();
    effective.last = false;
    if io::stdin().is_terminal() {
        let supplied = effective.task_text();
        if supplied.trim().is_empty() || supplied.trim() == "-" {
            return Err(CliError::Usage(
                "resuming in exec requires a prompt".to_owned(),
            ));
        }
    }
    let client = CoreClient::connect(options)?;
    let source = resolve_session_id(&client, options, selector.as_deref(), last)?;
    let target = if options.ephemeral {
        let result = client.request(
            methods::SESSION_FORK,
            Some(json!({"session_id": source, "ephemeral": true})),
        )?;
        result["session_id"]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| CliError::Config("session.fork returned no session_id".to_owned()))?
            .to_owned()
    } else {
        source
    };
    effective.session = Some(target);
    run_task(&effective, ui)
}

fn exec_fork(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let mut effective = options.clone();
    if effective.positionals.first().map(String::as_str) == Some("fork") {
        effective.positionals.remove(0);
    }
    if options.last && options.session.is_some() {
        return Err(CliError::Usage(
            "--last cannot be combined with --session".to_owned(),
        ));
    }
    let selector = if options.last {
        None
    } else if let Some(session) = options
        .session
        .clone()
        .filter(|value| !value.trim().is_empty())
    {
        Some(session)
    } else if !effective.positionals.is_empty() {
        Some(effective.positionals.remove(0))
    } else {
        return Err(CliError::Usage(
            "exec fork requires a session id or --last".to_owned(),
        ));
    };
    let has_prompt = !effective.positionals.is_empty() || !io::stdin().is_terminal();
    if !has_prompt {
        if options.ephemeral {
            return Err(CliError::Usage(
                "ephemeral forks require a prompt".to_owned(),
            ));
        }
        if effective.output_schema.is_some()
            || effective.output_last_message.is_some()
            || !effective.images.is_empty()
        {
            return Err(CliError::Usage(
                "forking with output options requires a prompt".to_owned(),
            ));
        }
    }
    let client = CoreClient::connect(options)?;
    let source = resolve_session_id(&client, options, selector.as_deref(), options.last)?;
    let result = client.request(
        methods::SESSION_FORK,
        Some(json!({"session_id": source, "ephemeral": options.ephemeral})),
    )?;
    let fork_id = result["session_id"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| CliError::Config("session.fork returned no session_id".to_owned()))?
        .to_owned();
    if !has_prompt {
        if options.json {
            ui.line(&result.to_string());
        } else {
            ui.line(&format!("forked {source} -> {fork_id}"));
        }
        return Ok(0);
    }
    effective.command = "run".to_owned();
    effective.session = Some(fork_id);
    effective.last = false;
    run_task(&effective, ui)
}

fn exec_review(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    if options.output_schema.is_some() {
        return Err(CliError::Usage(
            "--output-schema is not supported with `exec review`; use `exec --output-schema` with a review prompt"
                .to_owned(),
        ));
    }
    let mut effective = options.clone();
    if effective.positionals.first().map(String::as_str) == Some("review") {
        effective.positionals.remove(0);
    }
    let has_prompt = !effective.positionals.is_empty();
    let targets = usize::from(options.uncommitted)
        + usize::from(options.base_ref.is_some())
        + usize::from(options.commit.is_some())
        + usize::from(has_prompt);
    if targets == 0 {
        return Err(CliError::Usage(
            "exec review requires --uncommitted, --base, --commit, or custom instructions"
                .to_owned(),
        ));
    }
    if targets > 1 {
        return Err(CliError::Usage(
            "review target options are mutually exclusive".to_owned(),
        ));
    }
    if options.review_title.is_some() && options.commit.is_none() {
        return Err(CliError::Usage("--title requires --commit".to_owned()));
    }
    if let Some(commit) = options.commit.as_deref() {
        let commit = commit.trim();
        if commit.is_empty() || commit.starts_with('-') {
            return Err(CliError::Usage(
                "--commit requires a revision, not an option".to_owned(),
            ));
        }
        effective.base_ref = Some(format!("{commit}^!"));
    } else if options.uncommitted {
        effective.base_ref = None;
    }
    review_command(&effective, ui)
}

fn resolve_session_id(
    client: &CoreClient,
    options: &Options,
    selector: Option<&str>,
    last: bool,
) -> Result<String, CliError> {
    let mut params = json!({
        "sort": "updated",
        "archived": false,
        "include_hidden": true
    });
    if !options.all_sessions {
        let workspace = options
            .workspace
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let workspace = std::path::absolute(&workspace).unwrap_or(workspace);
        params["workspace"] = json!(workspace.to_string_lossy());
    }
    let result = client.request(methods::SESSION_LIST, Some(params))?;
    let sessions = result["sessions"].as_array().cloned().unwrap_or_default();
    select_session_id(&sessions, selector, last)
}

fn select_session_id(
    sessions: &[Value],
    selector: Option<&str>,
    last: bool,
) -> Result<String, CliError> {
    if let Some(selector) = selector {
        if looks_like_session_id(selector) {
            return Ok(selector.to_owned());
        }
        return sessions
            .iter()
            .find(|session| session["session_id"].as_str() == Some(selector))
            .or_else(|| {
                sessions.iter().find(|session| {
                    session["name"]
                        .as_str()
                        .is_some_and(|name| name.eq_ignore_ascii_case(selector))
                })
            })
            .and_then(|session| session["session_id"].as_str())
            .map(str::to_owned)
            .ok_or_else(|| CliError::Usage(format!("session not found: {selector}")));
    }
    if !last {
        return Err(CliError::Usage(
            "session selection requires an id, name, or --last".to_owned(),
        ));
    }
    sessions
        .first()
        .and_then(|session| session["session_id"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| CliError::Usage("no sessions available to resume".to_owned()))
}

fn looks_like_session_id(value: &str) -> bool {
    value.len() == 36
        && value.chars().filter(|ch| *ch == '-').count() == 4
        && value.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-')
}

fn resolve_task_text(options: &Options) -> Result<String, CliError> {
    let supplied = options.task_text();
    if io::stdin().is_terminal() {
        return compose_task_text(&supplied, None);
    }
    let mut stdin = String::new();
    io::stdin().read_to_string(&mut stdin)?;
    compose_task_text(&supplied, Some(&stdin))
}

fn compose_task_text(supplied: &str, stdin: Option<&str>) -> Result<String, CliError> {
    let supplied = supplied.trim();
    let stdin = stdin
        .map(|text| text.trim_end_matches(['\r', '\n']))
        .unwrap_or_default();
    if supplied.is_empty() || supplied == "-" {
        if stdin.trim().is_empty() {
            return Err(CliError::Usage(
                "run requires a task, e.g. kl run \"fix the failing test\"".to_owned(),
            ));
        }
        return Ok(stdin.to_owned());
    }
    if stdin.trim().is_empty() {
        return Ok(supplied.to_owned());
    }
    Ok(format!("{supplied}\n\n<stdin>\n{stdin}\n</stdin>"))
}

fn load_output_schema(path: &str) -> Result<Value, CliError> {
    let text = std::fs::read_to_string(path)?;
    let schema: Value = serde_json::from_str(&text)
        .map_err(|error| CliError::Validation(format!("invalid output schema JSON: {error}")))?;
    if !schema.is_object() {
        return Err(CliError::Validation(
            "output schema must be a JSON object".to_owned(),
        ));
    }
    Ok(schema)
}

fn validate_outcome(outcome: &PlainOutcome, schema: Option<&Value>) -> Result<(), String> {
    if outcome.status != "completed" {
        return Ok(());
    }
    let Some(schema) = schema else {
        return Ok(());
    };
    validate_output_schema(&outcome.text, schema)
}

fn validate_output_schema(text: &str, schema: &Value) -> Result<(), String> {
    let value: Value = serde_json::from_str(text.trim())
        .map_err(|error| format!("response is not valid JSON: {error}"))?;
    validate_json_schema(&value, schema, "$")
}

fn validate_json_schema(value: &Value, schema: &Value, path: &str) -> Result<(), String> {
    let Some(object) = schema.as_object() else {
        if schema == &Value::Bool(false) {
            return Err(format!("{path} is forbidden by schema"));
        }
        return Ok(());
    };
    if let Some(kind) = object.get("type") {
        let kinds = match kind {
            Value::String(kind) => vec![kind.as_str()],
            Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if !kinds.is_empty() && !kinds.iter().any(|kind| json_type_matches(value, kind)) {
            return Err(format!("{path} must have type {}", kinds.join(" or ")));
        }
    }
    if let Some(expected) = object.get("const") {
        if value != expected {
            return Err(format!("{path} does not match const"));
        }
    }
    if let Some(options) = object.get("enum").and_then(Value::as_array) {
        if !options.iter().any(|candidate| candidate == value) {
            return Err(format!("{path} is not an allowed enum value"));
        }
    }
    if let Some(value_object) = value.as_object() {
        if let Some(required) = object.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if !value_object.contains_key(key) {
                    return Err(format!("{path}.{key} is required"));
                }
            }
        }
        let properties = object.get("properties").and_then(Value::as_object);
        if let Some(properties) = properties {
            for (key, property_schema) in properties {
                if let Some(property_value) = value_object.get(key) {
                    validate_json_schema(
                        property_value,
                        property_schema,
                        &format!("{path}.{key}"),
                    )?;
                }
            }
        }
        if object.get("additionalProperties") == Some(&Value::Bool(false)) {
            for key in value_object.keys() {
                if !properties.is_some_and(|properties| properties.contains_key(key)) {
                    return Err(format!("{path}.{key} is not allowed by schema"));
                }
            }
        }
    }
    if let Some(items) = object.get("items") {
        if let Some(array) = value.as_array() {
            for (index, item) in array.iter().enumerate() {
                validate_json_schema(item, items, &format!("{path}[{index}]"))?;
            }
        }
    }
    for keyword in ["anyOf", "oneOf", "allOf"] {
        if let Some(options) = object.get(keyword).and_then(Value::as_array) {
            let matches = options
                .iter()
                .filter(|option| validate_json_schema(value, option, path).is_ok())
                .count();
            let valid = match keyword {
                "anyOf" => matches > 0,
                "oneOf" => matches == 1,
                _ => matches == options.len(),
            };
            if !valid {
                return Err(format!("{path} does not satisfy {keyword}"));
            }
        }
    }
    Ok(())
}

fn json_type_matches(value: &Value, kind: &str) -> bool {
    match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        _ => false,
    }
}

fn chat(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    if runtime::can_use_tui() {
        let result = runtime::run_interactive(RuntimeOptions {
            client: options.to_client_options(),
            session: options.session_options(),
            auto_approve: options.auto_approve,
            verbose: options.verbose,
            start_in_agent_center: false,
            no_alt_screen: options.no_alt_screen,
        });
        return result.map_err(|error| match error {
            RuntimeError::Client(error) => CliError::Client(error),
            RuntimeError::Config(message) => CliError::Config(message),
            RuntimeError::Io(error) => CliError::Io(error),
        });
    }
    plain_chat(options, ui)
}

fn plain_chat(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let session = open_session(options)?;
    let snapshot = session.snapshot();
    ui.header(&format!("KL session {}", snapshot.session_id));
    ui.line(&format!("workspace: {}", snapshot.workspace));
    ui.line(&format!(
        "provider: {}/{} ({} messages)",
        snapshot.provider, snapshot.model, snapshot.message_count
    ));
    if options
        .session
        .as_deref()
        .is_some_and(|session| !session.trim().is_empty())
    {
        print_history(&session, ui);
    }
    ui.line("Type /exit to quit, Ctrl+C to cancel the current turn.");

    loop {
        print!("\nkl> ");
        io::stdout().flush()?;
        let mut line = String::new();
        let read = io::stdin().read_line(&mut line)?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("/exit") || trimmed.eq_ignore_ascii_case("/quit") {
            break;
        }
        if trimmed.eq_ignore_ascii_case("/settings") || trimmed == "/设置" {
            ui.line(
                "settings are managed by the CLI: kl provider|model|config|plugin; run kl help",
            );
            continue;
        }
        if trimmed.starts_with('/') {
            ui.line("available commands: /exit, /quit, /settings");
            continue;
        }
        let outcome = run_turn_plain(
            &session,
            trimmed,
            Vec::new(),
            None,
            ui,
            options.auto_approve,
            options.verbose,
        )?;
        if outcome.status == "failed" {
            ui.error(&outcome.text);
        } else if outcome.status == "cancelled" {
            ui.error("cancelled");
        }
    }
    Ok(0)
}

fn print_history(session: &SessionClient, ui: &Ui) {
    let result = match session.request(
        methods::SESSION_HISTORY,
        Some(json!({"session_id": session.session_id(), "limit": 20})),
    ) {
        Ok(result) => result,
        Err(error) => {
            ui.error(&format!("history unavailable: {error}"));
            return;
        }
    };
    let Some(messages) = result["messages"].as_array() else {
        return;
    };
    for message in messages {
        let role = message["role"].as_str().unwrap_or_default();
        let text = message["text"].as_str().unwrap_or_default();
        match role {
            "user" if !text.trim().is_empty() => ui.line(&format!("You: {text}")),
            "assistant" if !text.trim().is_empty() => ui.line(&format!("KL: {text}")),
            "tool" => {
                let tool = &message["tool"];
                if let Some(name) = tool["name"].as_str() {
                    let summary = tool["summary"].as_str().unwrap_or_default();
                    let marker = match tool["ok"].as_bool() {
                        Some(true) => "[ok] ",
                        Some(false) => "[fail] ",
                        None => "",
                    };
                    let label = if summary.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{name}: {summary}")
                    };
                    ui.line(&format!("[tool] {marker}{label}"));
                }
            }
            _ => {}
        }
    }
}

fn resume(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    if options.last
        || options
            .session
            .as_deref()
            .is_some_and(|session| !session.trim().is_empty())
    {
        let client = CoreClient::connect(options)?;
        let resolved =
            resolve_session_id(&client, options, options.session.as_deref(), options.last)?;
        let mut effective = options.clone();
        effective.last = false;
        effective.positionals.clear();
        effective.session = Some(if options.ephemeral {
            let result = client.request(
                methods::SESSION_FORK,
                Some(json!({"session_id": resolved, "ephemeral": true})),
            )?;
            result["session_id"]
                .as_str()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| CliError::Config("session.fork returned no session_id".to_owned()))?
                .to_owned()
        } else {
            resolved
        });
        return chat(&effective, ui);
    }
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::SESSION_LIST, None)?;
    let sessions = result["sessions"].as_array().cloned().unwrap_or_default();
    if sessions.is_empty() {
        ui.line("no sessions yet");
        return Ok(0);
    }
    ui.header("Sessions");
    for session in sessions {
        ui.line(&format!(
            "{}  {}  {}/{}  {} msgs  {}",
            session["session_id"].as_str().unwrap_or(""),
            session["updated_at"].as_str().unwrap_or(""),
            session["provider"].as_str().unwrap_or(""),
            session["model"].as_str().unwrap_or(""),
            session["message_count"].as_u64().unwrap_or(0),
            session["workspace"].as_str().unwrap_or("")
        ));
    }
    ui.line("\nuse: kl resume <session-id>");
    Ok(0)
}
fn fork_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let selector = options
        .positionals
        .first()
        .cloned()
        .or_else(|| options.session.clone())
        .filter(|value| !value.trim().is_empty());
    let source = resolve_session_id(
        &client,
        options,
        selector.as_deref(),
        options.last || selector.is_none(),
    )?;
    let result = client.request(
        methods::SESSION_FORK,
        Some(json!({"session_id": source, "ephemeral": options.ephemeral})),
    )?;
    if options.json {
        ui.line(&result.to_string());
    } else {
        ui.line(&format!(
            "forked {} -> {}",
            source,
            result["session_id"].as_str().unwrap_or("")
        ));
    }
    Ok(0)
}

fn archive_command(options: &Options, ui: &Ui, archived: bool) -> Result<i32, CliError> {
    let Some(session) = options
        .positionals
        .first()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    else {
        return Err(CliError::Usage(format!(
            "{} requires a session id",
            if archived { "archive" } else { "unarchive" }
        )));
    };
    let client = CoreClient::connect(options)?;
    let result = client.request(
        methods::SESSION_ARCHIVE,
        Some(json!({"session_id": session, "archived": archived})),
    )?;
    let archived = result["archived"].as_bool().unwrap_or(archived);
    ui.line(&format!(
        "session {session} {}",
        if archived { "archived" } else { "unarchived" }
    ));
    Ok(0)
}

fn delete_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let Some(session) = options
        .positionals
        .first()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    else {
        return Err(CliError::Usage("delete requires a session id".to_owned()));
    };
    if !options.auto_approve {
        if !io::stdin().is_terminal() {
            return Err(CliError::Usage(
                "delete requires --yes when stdin is not interactive".to_owned(),
            ));
        }
        if !ask_yes_no(
            &format!("Permanently delete session {session}? [y/N] "),
            false,
        )? {
            return Err(CliError::Cancelled);
        }
    }
    let client = CoreClient::connect(options)?;
    let result = client.request(
        methods::SESSION_DELETE,
        Some(json!({"session_id": session})),
    )?;
    ui.line(&format!(
        "session {session} deleted={}",
        result["deleted"].as_bool().unwrap_or(true)
    ));
    Ok(0)
}

fn search_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let query = options.positionals.join(" ");
    let query = query.trim();
    if query.is_empty() {
        return Err(CliError::Usage("search requires a query".to_owned()));
    }
    let mut params = json!({
        "query": query,
        "archived": options.archived,
        "limit": 50
    });
    if let Some(session) = options
        .session
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        params["session_id"] = json!(session);
    }
    if let Some(workspace) = options
        .workspace
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        params["workspace"] = json!(workspace);
    }
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::SESSION_SEARCH, Some(params))?;
    if options.json {
        ui.line(&result.to_string());
    } else {
        ui.line(&render_search_results(&result));
    }
    Ok(0)
}

fn render_search_results(result: &Value) -> String {
    let matches = result["matches"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if matches.is_empty() {
        return "no matching messages".to_owned();
    }
    let mut lines = vec![format!("{} matching message(s)", matches.len())];
    for hit in matches {
        let role = hit["role"].as_str().unwrap_or("?");
        let session_id = hit["session_id"].as_str().unwrap_or("?");
        let workspace = hit["workspace"].as_str().unwrap_or("");
        let snippet = hit["snippet"].as_str().unwrap_or("");
        let heading = hit["title"]
            .as_str()
            .filter(|title| !title.trim().is_empty())
            .map_or_else(
                || format!("[{role}] ({session_id})"),
                |title| format!("{title} [{role}] ({session_id})"),
            );
        lines.push(format!("{heading}\n  {snippet}\n  workspace: {workspace}"));
    }
    if let Some(cursor) = result["next_cursor"].as_u64() {
        lines.push(format!(
            "more matches available (narrow the query, or use --json with cursor {cursor})"
        ));
    }
    lines.join("\n")
}

fn required_session(options: &Options, command: &str) -> Result<String, CliError> {
    options
        .session
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            options
                .positionals
                .first()
                .map(String::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .map(str::to_owned)
        .ok_or_else(|| CliError::Usage(format!("{command} requires a session id")))
}

fn render_context_result(result: &SessionContextResult) -> String {
    let mut lines = vec![
        format!("session: {}", result.session_id),
        format!("model: {}/{}", result.provider, result.model),
        format!(
            "budget: {} used / {} tokens ({} remaining)",
            result.context_used_tokens,
            result.effective_context_budget_tokens,
            result.context_remaining_tokens
        ),
        format!(
            "window: {} active message(s) · {} history message(s) · context start {}",
            result.window_messages, result.history_messages, result.context_start
        ),
        format!(
            "limits: context window {} · compact {:.0}% · output reserve {}",
            result.context_window,
            result.compact_threshold * 100.0,
            result.max_output_tokens
        ),
        format!("sources ({}):", result.sources.len()),
    ];
    if result.sources.is_empty() {
        lines.push("  none".to_owned());
    }
    for source in &result.sources {
        let path = source
            .path
            .as_deref()
            .map(|path| format!(" · {path}"))
            .unwrap_or_default();
        lines.push(format!(
            "  {} · {} · {} bytes{}{}",
            source.kind.as_str(),
            source.label,
            source.bytes,
            path,
            if source.truncated {
                " · truncated"
            } else {
                ""
            }
        ));
    }
    lines.join("\n")
}

fn context_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let session = required_session(options, "context")?;
    let client = CoreClient::connect(options)?;
    let result = client.request(
        methods::SESSION_CONTEXT,
        Some(json!({"session_id": session})),
    )?;
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    let parsed: SessionContextResult = serde_json::from_value(result)
        .map_err(|error| CliError::Config(format!("invalid context response: {error}")))?;
    ui.line(&render_context_result(&parsed));
    Ok(0)
}

fn new_context_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let session = required_session(options, "new-context")?;
    let client = CoreClient::connect(options)?;
    let result = client.request(
        methods::SESSION_NEW_CONTEXT,
        Some(json!({"session_id": session})),
    )?;
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    let parsed: SessionNewContextResult = serde_json::from_value(result)
        .map_err(|error| CliError::Config(format!("invalid new-context response: {error}")))?;
    ui.line(&format!(
        "new context window for {}: {} active message(s) cleared, {} history message(s) preserved (start {})",
        parsed.session_id,
        parsed.window_messages_before,
        parsed.preserved_messages,
        parsed.context_start
    ));
    Ok(0)
}

fn agents_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    if options.positionals.is_empty() && !options.json && runtime::can_use_tui() {
        let result = runtime::run_interactive(RuntimeOptions {
            client: options.to_client_options(),
            session: options.session_options(),
            auto_approve: options.auto_approve,
            verbose: options.verbose,
            start_in_agent_center: true,
            no_alt_screen: options.no_alt_screen,
        });
        return result.map_err(|error| match error {
            RuntimeError::Client(error) => CliError::Client(error),
            RuntimeError::Config(message) => CliError::Config(message),
            RuntimeError::Io(error) => CliError::Io(error),
        });
    }
    let client = CoreClient::connect(options)?;
    if subcommand == "list" {
        return agents_list_command(options, ui, &client);
    }
    let result = match subcommand.as_str() {
        "presets" => client.request(methods::AGENT_LIST, None)?,
        "pin" => {
            let session_id = agent_positional(options, 1, "agents pin requires a session id")?;
            let pinned = agent_bool_positional(options, 2, "pinned", true)?;
            client.request(
                methods::SESSION_PIN,
                Some(json!({"session_id": session_id, "pinned": pinned})),
            )?
        }
        "hide" => {
            let session_id = agent_positional(options, 1, "agents hide requires a session id")?;
            let hidden = agent_bool_positional(options, 2, "hidden", true)?;
            client.request(
                methods::SESSION_HIDE,
                Some(json!({"session_id": session_id, "hidden": hidden})),
            )?
        }
        "stop" => {
            let session_id = agent_positional(options, 1, "agents stop requires a session id")?;
            client.request(
                methods::SESSION_STOP,
                Some(json!({"session_id": session_id})),
            )?
        }
        "rename" => {
            let session_id = agent_positional(options, 1, "agents rename requires a session id")?;
            let name = options.positionals.get(2..).unwrap_or_default().join(" ");
            if name.trim().is_empty() {
                return Err(CliError::Usage("agents rename requires a name".to_owned()));
            }
            client.request(
                methods::SESSION_RENAME,
                Some(json!({"session_id": session_id, "name": name})),
            )?
        }
        "fork" => {
            let session_id = agent_positional(options, 1, "agents fork requires a session id")?;
            client.request(
                methods::SESSION_FORK,
                Some(json!({"session_id": session_id})),
            )?
        }
        "archive" | "unarchive" => {
            let session_id = agent_positional(
                options,
                1,
                &format!("agents {subcommand} requires a session id"),
            )?;
            let archived = subcommand == "archive";
            client.request(
                methods::SESSION_ARCHIVE,
                Some(json!({"session_id": session_id, "archived": archived})),
            )?
        }
        "delete" => {
            let session_id = agent_positional(options, 1, "agents delete requires a session id")?;
            if !options.auto_approve {
                if !io::stdin().is_terminal() {
                    return Err(CliError::Usage(
                        "delete requires --yes when stdin is not interactive".to_owned(),
                    ));
                }
                if !ask_yes_no(
                    &format!("Permanently delete session {session_id}? [y/N] "),
                    false,
                )? {
                    return Err(CliError::Cancelled);
                }
            }
            client.request(
                methods::SESSION_DELETE,
                Some(json!({"session_id": session_id})),
            )?
        }
        other => {
            return Err(CliError::Usage(format!(
                "unknown agents command: {other} (use list|presets|pin|hide|stop|rename|fork|archive|unarchive|delete)"
            )));
        }
    };
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    if subcommand == "presets" {
        render_agent_presets(ui, &result);
        return Ok(0);
    }
    if let Some(session_id) = options.positionals.get(1) {
        let detail = match subcommand.as_str() {
            "pin" => format!(
                "{}={}",
                "pinned",
                result["pinned"].as_bool().unwrap_or(false)
            ),
            "hide" => format!(
                "{}={}",
                "hidden",
                result["hidden"].as_bool().unwrap_or(false)
            ),
            "stop" => format!("stopped={}", result["stopped"].as_bool().unwrap_or(false)),
            "rename" => format!("name={}", result["name"].as_str().unwrap_or("")),
            "fork" => format!("forked={}", result["session_id"].as_str().unwrap_or("")),
            "archive" | "unarchive" => format!(
                "archived={}",
                result["archived"]
                    .as_bool()
                    .unwrap_or(subcommand == "archive")
            ),
            "delete" => format!("deleted={}", result["deleted"].as_bool().unwrap_or(false)),
            _ => result.to_string(),
        };
        ui.line(&format!("session {session_id} {detail}"));
        return Ok(0);
    }
    render_agent_presets(ui, &result);
    Ok(0)
}

fn agents_list_command(options: &Options, ui: &Ui, client: &CoreClient) -> Result<i32, CliError> {
    let mut params = json!({
        "include_hidden": options.include_hidden,
        "sort": "updated"
    });
    if options.archived {
        params["archived"] = json!(true);
    }
    let result = client.request(methods::SESSION_LIST, Some(params))?;
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    ui.header("Agent command center");
    let sessions = result["sessions"].as_array().cloned().unwrap_or_default();
    if sessions.is_empty() {
        ui.line("no sessions");
        return Ok(0);
    }
    let mut groups: [Vec<Value>; 6] = std::array::from_fn(|_| Vec::new());
    for session in sessions {
        groups[agent_session_group_index(&session)].push(session);
    }
    let labels = [
        "Pinned",
        "Needs you",
        "Working",
        "Ready",
        "Inactive",
        "Archived",
    ];
    for (index, sessions) in groups.into_iter().enumerate() {
        if sessions.is_empty() {
            continue;
        }
        ui.line(&format!("\n{}", labels[index]));
        for session in sessions {
            ui.line(&format!("  {}", render_agent_session(&session)));
        }
    }
    Ok(0)
}

fn render_agent_presets(ui: &Ui, result: &Value) {
    let agents = result["agents"].as_array().cloned().unwrap_or_default();
    ui.header("Agents");
    if agents.is_empty() {
        ui.line("no agent presets available");
        return;
    }
    for agent in agents {
        ui.line(&format!(
            "{:<12} {:<10} {}  [{}]",
            agent["id"].as_str().unwrap_or(""),
            agent["policy"].as_str().unwrap_or(""),
            agent["name"].as_str().unwrap_or(""),
            agent["source"].as_str().unwrap_or("")
        ));
        let description = agent["description"].as_str().unwrap_or("");
        if !description.is_empty() {
            ui.line(&format!("    {description}"));
        }
    }
}

fn agent_positional(options: &Options, index: usize, message: &str) -> Result<String, CliError> {
    options
        .positionals
        .get(index)
        .cloned()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| CliError::Usage(message.to_owned()))
}

fn agent_bool_positional(
    options: &Options,
    index: usize,
    name: &str,
    default: bool,
) -> Result<bool, CliError> {
    let Some(value) = options.positionals.get(index) else {
        return Ok(default);
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => Err(CliError::Usage(format!(
            "invalid {name} value: {value} (use on or off)"
        ))),
    }
}

fn agent_session_group_index(session: &Value) -> usize {
    if session["pinned"].as_bool() == Some(true) {
        return 0;
    }
    if session["archived"].as_bool() == Some(true) {
        return 5;
    }
    let status = session["status"].as_str().unwrap_or_default();
    let turn_state = session["turn_state"].as_str().unwrap_or("idle");
    if matches!(status, "waiting_approval" | "waiting_input")
        || matches!(turn_state, "waiting_approval" | "waiting_input")
    {
        return 1;
    }
    if status == "working" || turn_state != "idle" {
        return 2;
    }
    if matches!(status, "completed" | "cancelled" | "failed" | "closed") {
        return 4;
    }
    3
}

fn render_agent_session(session: &Value) -> String {
    let id = session["session_id"].as_str().unwrap_or("?");
    let title = session["name"]
        .as_str()
        .or_else(|| session["task"].as_str())
        .or_else(|| session["prompt"].as_str())
        .unwrap_or(id);
    let kind = session["kind"].as_str().unwrap_or("main");
    let parent = session["parent_session_id"]
        .as_str()
        .map(|parent| format!(" parent={}", parent.get(..8).unwrap_or(parent)))
        .unwrap_or_default();
    let hidden = if session["hidden"].as_bool() == Some(true) {
        " hidden"
    } else {
        ""
    };
    format!(
        "{title}  ·  [{kind}{parent}{hidden}]  ·  {}/{}  ·  {} msgs  ·  {id}  ·  {}",
        session["provider"].as_str().unwrap_or("?"),
        session["model"].as_str().unwrap_or("?"),
        session["message_count"].as_u64().unwrap_or(0),
        session["workspace"].as_str().unwrap_or("")
    )
}

fn subagent_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    let client = CoreClient::connect(options)?;
    let mut result = match subcommand.as_str() {
        "list" => {
            let mut params = json!({});
            if let Some(parent) = options.session.as_deref() {
                params["parent_session_id"] = json!(parent);
            }
            client.request(methods::SUBAGENT_LIST, Some(params))?
        }
        "spawn" => {
            let prompt = options.positionals.get(1..).unwrap_or_default().join(" ");
            if prompt.trim().is_empty() {
                return Err(CliError::Usage(
                    "subagent spawn requires a prompt".to_owned(),
                ));
            }
            let mut params = json!({"prompt": prompt});
            if let Some(parent) = options.session.as_deref() {
                params["parent_session_id"] = json!(parent);
            }
            client.request(methods::SUBAGENT_SPAWN, Some(params))?
        }
        "show" | "get" => {
            let id = subagent_positional(options, 1, "subagent show requires a session id")?;
            client.request(methods::SUBAGENT_GET, Some(json!({"session_id": id})))?
        }
        "message" => {
            let id = subagent_positional(options, 1, "subagent message requires a session id")?;
            let prompt = options.positionals.get(2..).unwrap_or_default().join(" ");
            if prompt.trim().is_empty() {
                return Err(CliError::Usage(
                    "subagent message requires a prompt".to_owned(),
                ));
            }
            client.request(
                methods::SUBAGENT_MESSAGE,
                Some(json!({"session_id": id, "prompt": prompt})),
            )?
        }
        "wait" => {
            let id = subagent_positional(options, 1, "subagent wait requires a session id")?;
            let timeout_ms = options
                .positionals
                .get(2)
                .map(|value| {
                    value
                        .parse::<u64>()
                        .map_err(|_| CliError::Usage(format!("invalid subagent timeout: {value}")))
                })
                .transpose()?
                .unwrap_or(30_000)
                .min(86_400_000);
            wait_for_subagent(&client, &id, timeout_ms)?
        }
        "interrupt" => {
            let id = subagent_positional(options, 1, "subagent interrupt requires a session id")?;
            client.request(methods::SUBAGENT_INTERRUPT, Some(json!({"session_id": id})))?
        }
        "close" => {
            let id = subagent_positional(options, 1, "subagent close requires a session id")?;
            client.request(methods::SUBAGENT_CLOSE, Some(json!({"session_id": id})))?
        }
        "resume" => {
            let id = subagent_positional(options, 1, "subagent resume requires a session id")?;
            client.request(methods::SUBAGENT_RESUME, Some(json!({"session_id": id})))?
        }
        other => {
            return Err(CliError::Usage(format!(
                "unknown subagent command: {other} (use list|spawn|show|message|wait|interrupt|close|resume)"
            )));
        }
    };
    if !client.server_mode && matches!(subcommand.as_str(), "spawn" | "message") {
        if let Some(session_id) = result["subagent"]["session_id"].as_str().map(str::to_owned) {
            let waited = wait_for_subagent(&client, &session_id, 86_400_000)?;
            result["subagent"] = waited["subagent"].clone();
        }
    }
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    if let Some(subagents) = result["subagents"].as_array() {
        if subagents.is_empty() {
            ui.line("no subagents");
        } else {
            for subagent in subagents {
                ui.line(&render_subagent(subagent));
            }
        }
    } else if let Some(subagent) = result.get("subagent") {
        ui.line(&render_subagent(subagent));
    } else {
        ui.line(&result.to_string());
    }
    Ok(0)
}

fn subagent_positional(options: &Options, index: usize, message: &str) -> Result<String, CliError> {
    options
        .positionals
        .get(index)
        .cloned()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| CliError::Usage(message.to_owned()))
}

fn wait_for_subagent(
    client: &CoreClient,
    session_id: &str,
    timeout_ms: u64,
) -> Result<Value, CliError> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if timeout_ms > 0 && remaining.is_zero() {
            // One final snapshot after the deadline reports the terminal state if it raced us.
            let mut value = client.request(
                methods::SUBAGENT_WAIT,
                Some(json!({"session_id": session_id, "timeout_ms": 0})),
            )?;
            if value["done"].as_bool() != Some(true) {
                value["timed_out"] = json!(true);
            }
            return Ok(value);
        }
        let slice = remaining.as_millis().min(250) as u64;
        let value = client.request(
            methods::SUBAGENT_WAIT,
            Some(json!({"session_id": session_id, "timeout_ms": slice})),
        )?;
        if value["done"].as_bool() == Some(true) || timeout_ms == 0 {
            return Ok(value);
        }
    }
}

fn render_subagent(info: &Value) -> String {
    let id = info["session_id"].as_str().unwrap_or("?");
    let title = info["name"]
        .as_str()
        .or_else(|| info["task"].as_str())
        .unwrap_or(id);
    let status = info["status"].as_str().unwrap_or("?");
    let messages = info["message_count"].as_u64().unwrap_or(0);
    let last = info["last_message"].as_str().unwrap_or("");
    if last.is_empty() {
        format!("{title}  [{status}]  {messages} msgs  {id}")
    } else {
        format!("{title}  [{status}]  {messages} msgs  {last}  {id}")
    }
}

fn side_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    let client = CoreClient::connect(options)?;
    let result = match subcommand.as_str() {
        "list" => {
            let mut params = json!({});
            if let Some(parent) = options.session.as_deref().or_else(|| {
                options
                    .positionals
                    .get(1)
                    .map(String::as_str)
                    .filter(|value| !value.is_empty())
            }) {
                params["parent_session_id"] = json!(parent);
            }
            client.request(methods::SESSION_SIDE_LIST, Some(params))?
        }
        "start" => {
            let positional = options
                .positionals
                .get(1)
                .map(String::as_str)
                .filter(|value| !value.is_empty());
            let reuse = options
                .positionals
                .iter()
                .skip(1)
                .any(|value| value == "reuse");
            let parent = options
                .session
                .as_deref()
                .or(positional.filter(|value| *value != "reuse"));
            let parent = parent.ok_or_else(|| {
                CliError::Usage("side start requires a parent session id".to_owned())
            })?;
            client.request(
                methods::SESSION_SIDE_START,
                Some(json!({"parent_session_id": parent, "reuse": reuse})),
            )?
        }
        "close" => {
            let id = options
                .positionals
                .get(1)
                .or(options.session.as_ref())
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| CliError::Usage("side close requires a session id".to_owned()))?;
            client.request(methods::SESSION_SIDE_CLOSE, Some(json!({"session_id": id})))?
        }
        other => {
            return Err(CliError::Usage(format!(
                "unknown side command: {other} (use list|start|close)"
            )));
        }
    };
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    if let Some(sides) = result["sides"].as_array() {
        if sides.is_empty() {
            ui.line("no side conversations");
        } else {
            for side in sides {
                ui.line(&render_side(side));
            }
        }
    } else if let Some(side) = result.get("side") {
        ui.line(&render_side(side));
    } else {
        ui.line(&format!(
            "closed side conversation; parent {}",
            result["parent_session_id"].as_str().unwrap_or("?")
        ));
    }
    Ok(0)
}

fn render_side(info: &Value) -> String {
    let id = info["session_id"].as_str().unwrap_or("?");
    let parent = info["parent_session_id"].as_str().unwrap_or("?");
    let messages = info["message_count"].as_u64().unwrap_or(0);
    format!("side {id}  parent {parent}  {messages} msgs")
}

fn hooks_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let event = options
        .positionals
        .first()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty());
    let params = event.map(|event| json!({"event": event}));
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::HOOK_LIST, params)?;
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    let parsed: HookListResult = serde_json::from_value(result)
        .map_err(|error| CliError::Config(format!("invalid hook list response: {error}")))?;
    ui.line(&render_hooks(&parsed));
    Ok(0)
}

fn render_hooks(result: &HookListResult) -> String {
    if result.hooks.is_empty() {
        return "no hooks configured".to_owned();
    }
    result
        .hooks
        .iter()
        .map(|hook| format!("{:<20} #{}  {}", hook.event, hook.index, hook.command))
        .collect::<Vec<_>>()
        .join("\n")
}

fn mcp_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    let client = CoreClient::connect(options)?;
    if subcommand == "list" {
        let result = client.request(methods::MCP_LIST, None)?;
        if options.json {
            ui.line(&result.to_string());
            return Ok(0);
        }
        let tools = result["tools"].as_array().cloned().unwrap_or_default();
        ui.header("MCP tools");
        if tools.is_empty() {
            ui.line("no MCP tools configured");
            return Ok(0);
        }
        for tool in tools {
            ui.line(&format!(
                "{}  {}",
                tool["name"].as_str().unwrap_or(""),
                tool["description"].as_str().unwrap_or("")
            ));
        }
        return Ok(0);
    }
    if subcommand == "watch" {
        return mcp_watch(&client, options, ui);
    }
    let result = match subcommand.as_str() {
        "inspect" => client.request(methods::MCP_INSPECT, None)?,
        "reload" => client.request(methods::MCP_RELOAD, None)?,
        "subscribe" | "unsubscribe" => {
            let (server, uri) = mcp_subscription_target(options, &subcommand)?;
            client.request(
                if subcommand == "subscribe" {
                    methods::MCP_RESOURCE_SUBSCRIBE
                } else {
                    methods::MCP_RESOURCE_UNSUBSCRIBE
                },
                Some(json!({"server": server, "uri": uri})),
            )?
        }
        "read" => {
            let server = options
                .positionals
                .get(1)
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    CliError::Usage("mcp read requires a server and resource uri".to_owned())
                })?;
            let uri = options
                .positionals
                .iter()
                .skip(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            if uri.trim().is_empty() {
                return Err(CliError::Usage(
                    "mcp read requires a server and resource uri".to_owned(),
                ));
            }
            client.request(
                methods::MCP_RESOURCE_READ,
                Some(json!({"server": server, "uri": uri})),
            )?
        }
        "prompt" => {
            let server = options
                .positionals
                .get(1)
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    CliError::Usage("mcp prompt requires a server and prompt name".to_owned())
                })?;
            let name = options
                .positionals
                .get(2)
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    CliError::Usage("mcp prompt requires a server and prompt name".to_owned())
                })?;
            let mut arguments = BTreeMap::new();
            for pair in options.positionals.iter().skip(3) {
                let Some((key, value)) = pair.split_once('=') else {
                    return Err(CliError::Usage(format!(
                        "MCP prompt arguments must use key=value: {pair}"
                    )));
                };
                let key = key.trim();
                if key.is_empty() {
                    return Err(CliError::Usage(
                        "MCP prompt argument key must not be empty".to_owned(),
                    ));
                }
                arguments.insert(key.to_owned(), value.to_owned());
            }
            client.request(
                methods::MCP_PROMPT_GET,
                Some(json!({"server": server, "name": name, "arguments": arguments})),
            )?
        }
        _ => {
            return Err(CliError::Usage(format!(
                "unknown mcp command: {subcommand}"
            )));
        }
    };
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    match subcommand.as_str() {
        "inspect" | "reload" => {
            let parsed: McpInspectResult = serde_json::from_value(result).map_err(|error| {
                CliError::Config(format!("invalid MCP inspect response: {error}"))
            })?;
            ui.line(&render_mcp_inspect(&parsed));
        }
        "read" => {
            let parsed: McpResourceReadResult =
                serde_json::from_value(result).map_err(|error| {
                    CliError::Config(format!("invalid MCP resource response: {error}"))
                })?;
            ui.line(&render_mcp_resource(&parsed));
        }
        "prompt" => {
            let parsed: McpPromptGetResult = serde_json::from_value(result).map_err(|error| {
                CliError::Config(format!("invalid MCP prompt response: {error}"))
            })?;
            ui.line(&render_mcp_prompt(&parsed));
        }
        "subscribe" => {
            let parsed: McpResourceSubscribeResult =
                serde_json::from_value(result).map_err(|error| {
                    CliError::Config(format!("invalid MCP subscribe response: {error}"))
                })?;
            ui.line(&format!(
                "subscribed to {} on {}",
                parsed.uri, parsed.server
            ));
        }
        "unsubscribe" => {
            let parsed: McpResourceUnsubscribeResult =
                serde_json::from_value(result).map_err(|error| {
                    CliError::Config(format!("invalid MCP unsubscribe response: {error}"))
                })?;
            ui.line(&format!(
                "unsubscribed from {} on {}",
                parsed.uri, parsed.server
            ));
        }
        _ => {}
    }
    Ok(0)
}

fn mcp_subscription_target(
    options: &Options,
    subcommand: &str,
) -> Result<(String, String), CliError> {
    let server = options
        .positionals
        .get(1)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            CliError::Usage(format!(
                "mcp {subcommand} requires a server and resource uri"
            ))
        })?;
    let uri = options
        .positionals
        .iter()
        .skip(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    if uri.trim().is_empty() {
        return Err(CliError::Usage(format!(
            "mcp {subcommand} requires a server and resource uri"
        )));
    }
    Ok((server.to_owned(), uri.trim().to_owned()))
}

fn mcp_watch(client: &CoreClient, options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let timeout_ms = options
        .positionals
        .get(1)
        .map(|value| {
            value.parse::<u64>().map_err(|_| {
                CliError::Usage(
                    "mcp watch timeout must be a positive millisecond integer".to_owned(),
                )
            })
        })
        .transpose()?;
    let deadline = timeout_ms.map(|ms| {
        if ms == 0 {
            return Err(CliError::Usage(
                "mcp watch timeout must be a positive millisecond integer".to_owned(),
            ));
        }
        Ok(Instant::now() + Duration::from_millis(ms))
    });
    let deadline = deadline.transpose()?;
    loop {
        let wait = match deadline {
            Some(deadline) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                remaining
            }
            None => Duration::from_millis(250),
        };
        match client.recv_event(wait) {
            Ok(value) => {
                if value.get("method").and_then(Value::as_str) == Some(MCP_EVENT_METHOD) {
                    if options.json {
                        ui.line(&value.to_string());
                    } else {
                        let event = serde_json::from_value::<McpEventParams>(
                            value.get("params").cloned().unwrap_or(Value::Null),
                        )
                        .map_err(|error| {
                            CliError::Config(format!("invalid MCP event notification: {error}"))
                        })?;
                        ui.line(&render_mcp_event(&event));
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(0)
}

fn render_mcp_inspect(result: &McpInspectResult) -> String {
    let mut lines = vec![format!("MCP servers ({})", result.servers.len())];
    if result.servers.is_empty() {
        lines.push("  none configured".to_owned());
    }
    for server in &result.servers {
        let state = if !server.enabled {
            "disabled"
        } else if server.connected {
            "connected"
        } else {
            "unavailable"
        };
        lines.push(format!(
            "  {} · {} · {} tools · {} resources · {} templates · {} prompts",
            server.name,
            state,
            server.tool_count,
            server.resource_count,
            server.template_count,
            server.prompt_count
        ));
        if !server.capabilities.is_empty() {
            lines.push(format!(
                "    capabilities: {}",
                server.capabilities.join(", ")
            ));
        }
        if let Some(error) = &server.error {
            lines.push(format!("    error: {error}"));
        }
    }
    if !result.tools.is_empty() {
        lines.push(format!("\nTools ({})", result.tools.len()));
        for tool in &result.tools {
            lines.push(format!("  {}  {}", tool.name, tool.description));
        }
    }
    if !result.resources.is_empty() {
        lines.push(format!("\nResources ({})", result.resources.len()));
        for resource in &result.resources {
            let mime = resource
                .mime_type
                .as_deref()
                .map(|mime| format!(" · {mime}"))
                .unwrap_or_default();
            lines.push(format!(
                "  {} · {} · {}{}  {}",
                resource.server, resource.uri, resource.name, mime, resource.description
            ));
        }
    }
    if !result.templates.is_empty() {
        lines.push(format!("\nResource templates ({})", result.templates.len()));
        for template in &result.templates {
            let mime = template
                .mime_type
                .as_deref()
                .map(|mime| format!(" · {mime}"))
                .unwrap_or_default();
            lines.push(format!(
                "  {} · {} · {}{}  {}",
                template.server, template.uri_template, template.name, mime, template.description
            ));
        }
    }
    if !result.subscriptions.is_empty() {
        lines.push(format!(
            "\nResource subscriptions ({})",
            result.subscriptions.len()
        ));
        for subscription in &result.subscriptions {
            lines.push(format!("  {} · {}", subscription.server, subscription.uri));
        }
    }
    if !result.prompts.is_empty() {
        lines.push(format!("\nPrompts ({})", result.prompts.len()));
        for prompt in &result.prompts {
            let arguments = prompt
                .arguments
                .iter()
                .map(|argument| {
                    format!(
                        "{}{}",
                        argument.name,
                        if argument.required { "*" } else { "" }
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let suffix = if arguments.is_empty() {
                String::new()
            } else {
                format!(" [{arguments}]")
            };
            lines.push(format!(
                "  {} · {}{}  {}",
                prompt.server, prompt.name, suffix, prompt.description
            ));
        }
    }
    lines.join("\n")
}

fn render_mcp_resource(result: &McpResourceReadResult) -> String {
    let mut lines = vec![format!(
        "MCP resource {} from {}",
        result.uri, result.server
    )];
    if result.contents.is_empty() {
        lines.push("  no contents".to_owned());
        return lines.join("\n");
    }
    for content in &result.contents {
        let mut meta = vec![content.uri.clone()];
        if let Some(mime) = &content.mime_type {
            meta.push(mime.clone());
        }
        lines.push(format!("  {}", meta.join(" · ")));
        if let Some(text) = &content.text {
            lines.push(text.clone());
        }
        if let Some(blob) = &content.blob {
            lines.push(format!("blob: {blob}"));
        }
        if content.truncated {
            lines.push("[truncated]".to_owned());
        }
    }
    lines.join("\n")
}

fn render_mcp_prompt(result: &McpPromptGetResult) -> String {
    let mut lines = vec![format!("MCP prompt {} from {}", result.name, result.server)];
    if let Some(description) = &result.description {
        lines.push(description.clone());
    }
    if result.messages.is_empty() {
        lines.push("  no messages".to_owned());
    }
    for message in &result.messages {
        lines.push(format!("[{}]\n{}", message.role, message.text));
    }
    lines.join("\n")
}

fn render_mcp_event(event: &McpEventParams) -> String {
    match event.kind {
        McpEventKind::ResourceUpdated => format!(
            "MCP resource updated: {} · {}",
            event.server,
            event.uri.as_deref().unwrap_or("(unknown uri)")
        ),
        McpEventKind::ResourcesListChanged => format!("MCP resources changed: {}", event.server),
        McpEventKind::ToolsListChanged => format!("MCP tools changed: {}", event.server),
        McpEventKind::PromptsListChanged => format!("MCP prompts changed: {}", event.server),
    }
}

fn sandbox_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::PERMISSIONS_GET, None)?;
    let sandbox = &result["sandbox"];
    let capabilities = &sandbox["capabilities"];
    ui.header("Sandbox");
    ui.line(&format!(
        "approval_mode: {}",
        result["approval_mode"].as_str().unwrap_or("?")
    ));
    ui.line(&format!(
        "policy: {}",
        result["policy_summary"].as_str().unwrap_or("")
    ));
    ui.line(&format!(
        "backend: {} strict={}",
        sandbox["backend"].as_str().unwrap_or("?"),
        sandbox["strict"].as_bool().unwrap_or(false)
    ));
    for key in [
        "os_isolation",
        "filesystem_read_restriction",
        "filesystem_write_restriction",
        "child_process_containment",
        "network_isolation",
    ] {
        ui.line(&format!(
            "{key}: {}",
            capabilities[key].as_bool().unwrap_or(false)
        ));
    }
    if let Some(notes) = capabilities["notes"].as_array() {
        for note in notes.iter().filter_map(|note| note.as_str()) {
            ui.line(&format!("notes: {note}"));
        }
    }
    Ok(0)
}

fn completion_command(options: &Options) -> Result<i32, CliError> {
    let shell = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "bash".to_owned());
    print!("{}", completion_script(&shell)?);
    Ok(0)
}

fn completion_script(shell: &str) -> Result<String, CliError> {
    let commands = COMMANDS.join(" ");
    let script = match shell {
        "bash" => format!(
            "_kl() {{\n    COMPREPLY=( $(compgen -W \"{commands}\" -- \"${{COMP_WORDS[COMP_CWORD]}}\") )\n}}\ncomplete -F _kl kl\n"
        ),
        "zsh" => format!("#compdef kl\n_arguments '1:command:({commands})'\n"),
        "fish" => {
            commands
                .split_whitespace()
                .map(|command| format!("complete -c kl -f -a {command}"))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        }
        "powershell" | "pwsh" => format!(
            "Register-ArgumentCompleter -Native -CommandName kl -ScriptBlock {{\n    param($wordToComplete, $commandAst, $cursorPosition)\n    @('{}') | Where-Object {{ $_ -like \"$wordToComplete*\" }} | ForEach-Object {{\n        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)\n    }}\n}}\n",
            commands.replace(' ', "', '")
        ),
        _ => {
            return Err(CliError::Usage(format!(
                "unsupported shell: {shell} (use bash, zsh, fish or powershell)"
            )));
        }
    };
    Ok(script)
}

struct PlainOutcome {
    status: String,
    text: String,
}

struct PlainPrinter<'a> {
    ui: &'a Ui,
    line_open: bool,
}

impl<'a> PlainPrinter<'a> {
    fn new(ui: &'a Ui) -> Self {
        Self {
            ui,
            line_open: false,
        }
    }

    fn line(&mut self, text: &str) {
        if self.line_open {
            self.ui.line("");
            self.line_open = false;
        }
        self.ui.line(text);
    }

    fn delta(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.ui.delta(text);
        self.line_open = !text.ends_with('\n');
    }

    fn ensure_line_start(&mut self) {
        if self.line_open {
            self.ui.line("");
            self.line_open = false;
        }
    }
}

fn open_session(options: &Options) -> Result<SessionClient, CliError> {
    SessionClient::open(options.to_client_options(), options.session_options())
        .map_err(CliError::Client)
}

fn write_exec_event(event: &ExecEvent) -> Result<(), CliError> {
    let line = serde_json::to_string(event)
        .map_err(|error| CliError::Config(format!("serialize exec event: {error}")))?;
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    writeln!(stdout, "{line}")?;
    stdout.flush()?;
    Ok(())
}

fn project_exec_envelope(
    projector: &mut TurnItemProjector,
    value: &Value,
) -> Result<(CoreEvent, Vec<ExecEvent>), CliError> {
    let event = value
        .get("params")
        .and_then(|params| params.get("event"))
        .cloned()
        .ok_or_else(|| {
            CliError::Client(ClientError::Config(
                "core event notification missing params.event".to_owned(),
            ))
        })?;
    let event = serde_json::from_value::<CoreEvent>(event).map_err(|error| {
        CliError::Client(ClientError::Config(format!(
            "invalid core event notification: {error}"
        )))
    })?;
    let projected = projector.project(&event);
    Ok((event, projected))
}

fn run_turn_json(
    session: &SessionClient,
    session_id: &str,
    prompt: &str,
    attachment_ids: Vec<String>,
    output_schema: Option<Value>,
    auto_approve: bool,
) -> Result<PlainOutcome, CliError> {
    let mut projector = TurnItemProjector::new();
    write_exec_event(&projector.thread_started(session_id))?;
    let started = match session.start_turn_with_output_schema(prompt, attachment_ids, output_schema)
    {
        Ok(started) => started,
        Err(error) => {
            let message = error.to_string();
            let _ = write_exec_event(&ExecEvent::Error { message });
            return Err(CliError::Client(error));
        }
    };
    report_structured_output_mode(started.structured_output_mode, true, None);
    loop {
        match session.poll_event(Duration::from_millis(100)) {
            EventPoll::Event(value) => {
                if value.get("method").and_then(Value::as_str) == Some("connection.closed") {
                    let reason = value["params"]["reason"]
                        .as_str()
                        .unwrap_or("connection closed");
                    let message = format!("connection closed: {reason}");
                    write_exec_event(&ExecEvent::Error {
                        message: message.clone(),
                    })?;
                    return Err(CliError::Client(ClientError::Io(message)));
                }
                let (event, projected) = project_exec_envelope(&mut projector, &value)?;
                for item in &projected {
                    write_exec_event(item)?;
                }
                match event {
                    CoreEvent::ToolApprovalRequested { approval_id, .. } => {
                        let decision = if auto_approve {
                            ApprovalDecision::Allow
                        } else {
                            ApprovalDecision::Deny
                        };
                        if let Err(error) = session.respond_approval(&approval_id, decision) {
                            let message = format!("approval response failed: {error}");
                            write_exec_event(&ExecEvent::Error { message })?;
                            return Err(CliError::Client(error));
                        }
                    }
                    CoreEvent::UserInputRequested { request_id, .. } => {
                        if let Err(error) = session.respond_user_input(
                            &request_id,
                            UserInputAction::Cancel,
                            BTreeMap::new(),
                        ) {
                            let message = format!("input response failed: {error}");
                            write_exec_event(&ExecEvent::Error { message })?;
                            return Err(CliError::Client(error));
                        }
                    }
                    CoreEvent::PermissionsRequested {
                        request_id,
                        permissions,
                        ..
                    } => {
                        let granted = if auto_approve {
                            permissions
                        } else {
                            RequestPermissionProfile::default()
                        };
                        if let Err(error) = session.respond_permissions(
                            &request_id,
                            granted,
                            PermissionGrantScope::Turn,
                            false,
                        ) {
                            let message = format!("permission response failed: {error}");
                            write_exec_event(&ExecEvent::Error { message })?;
                            return Err(CliError::Client(error));
                        }
                    }
                    CoreEvent::TurnCompleted { status, text, .. } => {
                        return Ok(PlainOutcome { status, text });
                    }
                    CoreEvent::TurnFailed { message, .. } => {
                        return Ok(PlainOutcome {
                            status: "failed".to_owned(),
                            text: message,
                        });
                    }
                    _ => {}
                }
            }
            EventPoll::Timeout => continue,
            EventPoll::Closed => {
                let message = "core connection closed".to_owned();
                write_exec_event(&ExecEvent::Error {
                    message: message.clone(),
                })?;
                return Err(CliError::Client(ClientError::Io(message)));
            }
        }
    }
}

fn run_turn_plain(
    session: &SessionClient,
    prompt: &str,
    attachment_ids: Vec<String>,
    output_schema: Option<&Value>,
    ui: &Ui,
    auto_approve: bool,
    verbose: bool,
) -> Result<PlainOutcome, CliError> {
    let started = session
        .start_turn_with_output_schema(prompt, attachment_ids, output_schema.cloned())
        .map_err(CliError::Client)?;
    report_structured_output_mode(started.structured_output_mode, false, Some(ui));
    let mut printer = PlainPrinter::new(ui);
    loop {
        match session.poll_event(Duration::from_millis(100)) {
            EventPoll::Event(value) => {
                if let Some(outcome) =
                    handle_plain_event(&value, session, ui, &mut printer, auto_approve, verbose)?
                {
                    return Ok(outcome);
                }
            }
            EventPoll::Timeout => continue,
            EventPoll::Closed => {
                return Err(CliError::Client(ClientError::Io(
                    "core connection closed".to_owned(),
                )));
            }
        }
    }
}

fn report_structured_output_mode(mode: Option<StructuredOutputMode>, json: bool, ui: Option<&Ui>) {
    if mode != Some(StructuredOutputMode::Prompt) {
        return;
    }
    let message =
        "warning: model does not support native structured output; using prompt-guided fallback";
    if json {
        eprintln!("{message}");
    } else if let Some(ui) = ui {
        ui.warning(message);
    }
}

fn handle_plain_event(
    value: &Value,
    session: &SessionClient,
    ui: &Ui,
    printer: &mut PlainPrinter<'_>,
    auto_approve: bool,
    verbose: bool,
) -> Result<Option<PlainOutcome>, CliError> {
    if value.get("method").and_then(Value::as_str) == Some("connection.closed") {
        let reason = value["params"]["reason"]
            .as_str()
            .unwrap_or("connection closed");
        return Err(CliError::Client(ClientError::Io(format!(
            "connection closed: {reason}"
        ))));
    }
    let event = &value["params"]["event"];
    let kind = event["type"].as_str().unwrap_or_default();
    let data = &event["data"];
    match kind {
        "turn.started" => printer.line(&format!(
            "\n[turn] {}",
            data["turn_id"].as_str().unwrap_or("")
        )),
        "user.message" => {}
        "turn.delta" => printer.delta(data["text"].as_str().unwrap_or("")),
        "turn.reasoning" if verbose => printer.line(&format!(
            "[reasoning] {}",
            data["text"].as_str().unwrap_or("")
        )),
        "plan.delta" => printer.delta(data["delta"].as_str().unwrap_or("")),
        "tool.started" => {
            let args = data["args"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| serde_json::to_string(&data["args"]).unwrap_or_default());
            printer.line(&format!(
                "[tool] {} {}",
                data["name"].as_str().unwrap_or(""),
                truncate(&args, 240)
            ));
        }
        "tool.output" => printer.delta(data["chunk"].as_str().unwrap_or("")),
        "tool.completed" => {
            let ok = data["ok"].as_bool().unwrap_or(false);
            printer.line(&format!(
                "[{}] {}: {}",
                if ok { "ok" } else { "fail" },
                data["name"].as_str().unwrap_or(""),
                data["summary"].as_str().unwrap_or("")
            ));
            if let Some(diff) = data.get("diff").and_then(Value::as_str) {
                if !diff.trim().is_empty() {
                    printer.ensure_line_start();
                    ui.diff(diff);
                }
            }
        }
        "tool.approval.requested" => {
            handle_plain_approval(data, session, ui, printer, auto_approve);
        }
        "tool.approval.resolved" => printer.line(&format!(
            "[approval] {}",
            data["decision"].as_str().unwrap_or("")
        )),
        "user.input.requested" => {
            handle_plain_user_input(data, session, ui, printer);
        }
        "user.input.resolved" => printer.line(&format!(
            "[input] {}",
            data["action"].as_str().unwrap_or("")
        )),
        "permissions.requested" => {
            handle_plain_permissions(data, session, ui, printer, auto_approve);
        }
        "permissions.resolved" => printer.line(&format!(
            "[permissions] {} ({})",
            data["scope"].as_str().unwrap_or("turn"),
            if serde_json::from_value::<RequestPermissionProfile>(
                data.get("permissions")
                    .cloned()
                    .unwrap_or_else(|| json!({}))
            )
            .is_ok_and(|permissions| permissions.is_empty())
            {
                "denied"
            } else {
                "granted"
            }
        )),
        "sandbox.violation" => {
            let message = format!(
                "[sandbox] {}: {}",
                data["kind"].as_str().unwrap_or("?"),
                data["message"].as_str().unwrap_or("")
            );
            printer.line(&message);
            ui.error(&message);
        }
        "audit.recorded" if verbose => printer.line(&format!(
            "[audit] {}",
            data["record_id"].as_str().unwrap_or("")
        )),
        "context.compacted" => printer.line(&format!(
            "[context] compacted: {} messages omitted (~{} tokens)",
            data["omitted_messages"].as_u64().unwrap_or(0),
            data["estimated_tokens"].as_u64().unwrap_or(0)
        )),
        "context.sources" if verbose => printer.line(&format!(
            "[context] {} source(s), {} used / {} remaining",
            data["sources"].as_array().map_or(0, Vec::len),
            data["used_tokens"].as_u64().unwrap_or(0),
            data["remaining_tokens"].as_u64().unwrap_or(0)
        )),
        "context.window_reset" => printer.line(&format!(
            "[context] new window: {} active message(s) cleared, {} history message(s) preserved",
            data["window_messages_before"].as_u64().unwrap_or(0),
            data["preserved_messages"].as_u64().unwrap_or(0)
        )),
        "subagent.activity" => printer.line(&format!(
            "[subagent] {} {} ({})",
            data["kind"].as_str().unwrap_or("activity"),
            data["agent_session_id"].as_str().unwrap_or("?"),
            data["event_id"].as_str().unwrap_or("")
        )),
        "turn.completed" => {
            printer.line("");
            return Ok(Some(PlainOutcome {
                status: data["status"].as_str().unwrap_or("completed").to_owned(),
                text: data["text"].as_str().unwrap_or("").to_owned(),
            }));
        }
        "turn.failed" => {
            printer.line("");
            return Ok(Some(PlainOutcome {
                status: "failed".to_owned(),
                text: data["message"].as_str().unwrap_or("turn failed").to_owned(),
            }));
        }
        _ => {}
    }
    Ok(None)
}

fn handle_plain_approval(
    data: &Value,
    session: &SessionClient,
    ui: &Ui,
    printer: &mut PlainPrinter<'_>,
    auto_approve: bool,
) {
    let approval_id = data["approval_id"].as_str().unwrap_or_default();
    let name = data["name"].as_str().unwrap_or_default();
    let action = data["action"].as_str().unwrap_or_default();
    let resource = data["resource"].as_str().unwrap_or_default();
    let reason = data["reason"].as_str().unwrap_or_default();
    let args = data["args"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| serde_json::to_string(&data["args"]).unwrap_or_default());
    printer.line("");
    printer.line(&format!("[approval] {name} ({action}) {resource}"));
    if !reason.is_empty() {
        printer.line(&format!("  reason: {reason}"));
    }
    if !args.is_empty() && args != "null" {
        printer.line(&format!("  args: {}", truncate(&args, 800)));
    }
    let proposed_prefix = data
        .get("proposed_execpolicy_amendment")
        .and_then(Value::as_array)
        .map(|tokens| {
            tokens
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|prefix| !prefix.is_empty());
    if let Some(prefix) = &proposed_prefix {
        printer.line(&format!("  allow prefix: {prefix}"));
    }
    let decision = if auto_approve {
        ApprovalDecision::Allow
    } else if ui.silent || !io::stdin().is_terminal() {
        ui.error("stdin is not interactive; denying approval (use --yes to allow)");
        ApprovalDecision::Deny
    } else {
        if proposed_prefix.is_some() {
            print!("Approve? [y/s/p/N] ");
        } else {
            print!("Approve? [y/N] ");
        }
        let _ = io::stdout().flush();
        let mut answer = String::new();
        let read = io::stdin().read_line(&mut answer).unwrap_or(0);
        let answer = answer.trim().to_ascii_lowercase();
        if read == 0 {
            ApprovalDecision::Deny
        } else {
            match answer.as_str() {
                "y" | "yes" => ApprovalDecision::Allow,
                "s" | "session" => ApprovalDecision::AllowSession,
                "p" | "prefix" if proposed_prefix.is_some() => ApprovalDecision::AllowPrefix,
                _ => ApprovalDecision::Deny,
            }
        }
    };
    if let Err(error) = session.respond_approval(approval_id, decision) {
        ui.error(&format!("approval response failed: {error}"));
    }
}

fn handle_plain_user_input(
    data: &Value,
    session: &SessionClient,
    ui: &Ui,
    printer: &mut PlainPrinter<'_>,
) {
    let request_id = data["request_id"].as_str().unwrap_or_default().to_owned();
    let questions = serde_json::from_value::<Vec<UserQuestion>>(
        data.get("questions").cloned().unwrap_or_else(|| json!([])),
    )
    .unwrap_or_default();
    if questions.is_empty() || ui.silent {
        if let Err(error) =
            session.respond_user_input(&request_id, UserInputAction::Cancel, BTreeMap::new())
        {
            ui.error(&format!("input response failed: {error}"));
        }
        return;
    }
    printer.line("");
    printer.line(data["title"].as_str().unwrap_or("KL needs your input"));
    let mut answers = BTreeMap::new();
    for question in questions {
        if !question.header.is_empty() {
            printer.line(&format!("\n{}", question.header));
        }
        printer.line(&question.question);
        for (index, option) in question.options.iter().enumerate() {
            if option.description.is_empty() {
                printer.line(&format!("  {}. {}", index + 1, option.label));
            } else {
                printer.line(&format!(
                    "  {}. {} — {}",
                    index + 1,
                    option.label,
                    option.description
                ));
            }
        }
        let prompt = if question.options.is_empty() {
            "Answer: "
        } else if question.multiple {
            "Select one or more (comma separated) or type answer: "
        } else {
            "Select a number or type answer: "
        };
        let answer = loop {
            let raw = match prompt_line(prompt) {
                Ok(Some(raw)) => raw,
                Ok(None) => {
                    cancel_plain_input(session, ui, &request_id);
                    return;
                }
                Err(error) => {
                    ui.error(&format!("input error: {error}"));
                    cancel_plain_input(session, ui, &request_id);
                    return;
                }
            };
            let raw = raw.trim();
            if raw.is_empty() {
                ui.error("answer is required");
                continue;
            }
            if question.options.is_empty() {
                break UserInputAnswer::Text(raw.to_owned());
            }
            let indices = parse_selection_indices(raw, question.options.len());
            if let Some(indices) = indices {
                let labels = indices
                    .into_iter()
                    .map(|index| question.options[index].label.clone())
                    .collect::<Vec<_>>();
                break UserInputAnswer::Selected(labels);
            }
            if question.allow_other {
                break UserInputAnswer::Text(raw.to_owned());
            }
            ui.error("enter a number from the list");
        };
        answers.insert(question.id, answer);
    }
    if let Err(error) = session.respond_user_input(&request_id, UserInputAction::Submit, answers) {
        ui.error(&format!("input response failed: {error}"));
    }
}

fn handle_plain_permissions(
    data: &Value,
    session: &SessionClient,
    ui: &Ui,
    printer: &mut PlainPrinter<'_>,
    auto_approve: bool,
) {
    let request_id = data["request_id"].as_str().unwrap_or_default().to_owned();
    let permissions = serde_json::from_value::<RequestPermissionProfile>(
        data.get("permissions")
            .cloned()
            .unwrap_or_else(|| json!({})),
    )
    .unwrap_or_default();
    let modal = kl_tui::app::PermissionModal {
        request_id: request_id.clone(),
        turn_id: data["turn_id"].as_str().unwrap_or_default().to_owned(),
        call_id: data["call_id"].as_str().unwrap_or_default().to_owned(),
        reason: data["reason"].as_str().map(str::to_owned),
        permissions: permissions.clone(),
        selected: 0,
        fullscreen: false,
        detail_scroll: 0,
    };
    printer.line("");
    printer.line("[permissions] additional access requested");
    if let Some(reason) = modal
        .reason
        .as_deref()
        .filter(|reason| !reason.trim().is_empty())
    {
        printer.line(&format!("  reason: {reason}"));
    }
    for line in modal.summary_lines() {
        printer.line(&format!("  {line}"));
    }
    let scope = if auto_approve {
        Some(GrantScope::Turn)
    } else if ui.silent || !io::stdin().is_terminal() {
        ui.error("stdin is not interactive; denying permissions (use --yes to allow)");
        None
    } else {
        print!("Grant permissions? [y/s/N] ");
        let _ = io::stdout().flush();
        let mut answer = String::new();
        let read = io::stdin().read_line(&mut answer).unwrap_or(0);
        if read == 0 {
            None
        } else {
            match answer.trim().to_ascii_lowercase().as_str() {
                "y" | "yes" => Some(GrantScope::Turn),
                "s" | "session" => Some(GrantScope::Session),
                _ => None,
            }
        }
    };
    let granted = scope.map(|_| permissions).unwrap_or_default();
    if let Err(error) = session.respond_permissions(
        &request_id,
        granted,
        scope.unwrap_or(GrantScope::Turn),
        false,
    ) {
        ui.error(&format!("permission response failed: {error}"));
    }
}

fn cancel_plain_input(session: &SessionClient, ui: &Ui, request_id: &str) {
    if let Err(error) =
        session.respond_user_input(request_id, UserInputAction::Cancel, BTreeMap::new())
    {
        ui.error(&format!("input response failed: {error}"));
    }
}

fn parse_selection_indices(text: &str, option_count: usize) -> Option<Vec<usize>> {
    let mut indices = Vec::new();
    for token in text
        .split([',', ' ', '\t'])
        .filter(|token| !token.is_empty())
    {
        let value = token.parse::<usize>().ok()?;
        if value == 0 || value > option_count {
            return None;
        }
        indices.push(value - 1);
    }
    (!indices.is_empty()).then_some(indices)
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_owned()
    } else {
        let mut out = text.chars().take(limit).collect::<String>();
        out.push_str("...");
        out
    }
}
fn model_capabilities(model: &Value) -> String {
    let capabilities = model["capabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if capabilities.is_empty() {
        "none".to_owned()
    } else {
        capabilities
    }
}

fn list_providers(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::PROVIDER_LIST, None)?;
    let active_provider = result["active_provider"].as_str().unwrap_or_default();
    let active_model = result["active_model"].as_str().unwrap_or_default();
    let models = result["models"].as_array().cloned().unwrap_or_default();
    if models.is_empty() {
        ui.header("Providers");
        ui.line("no enabled providers/models configured");
        return Ok(0);
    }
    ui.header("Providers");
    for model in models {
        let provider = model["provider"].as_str().unwrap_or_default();
        let model_id = model["model"].as_str().unwrap_or_default();
        let active = provider == active_provider && model_id == active_model;
        ui.line(&format!(
            "{} {provider}/{model_id} [{}] enabled={} key_configured={} available={}",
            if active { "*" } else { " " },
            model["protocol"].as_str().unwrap_or("?"),
            model["enabled"].as_bool().unwrap_or(false),
            model["key_configured"].as_bool().unwrap_or(false),
            model["available"].as_bool().unwrap_or(false)
        ));
        ui.line(&format!(
            "    url: {}",
            model["url"].as_str().unwrap_or_default()
        ));
        ui.line(&format!(
            "    context_window: {}  compact_threshold: {:.3}  max_output_tokens: {}",
            model["context_window"].as_u64().unwrap_or(0),
            model["compact_threshold"].as_f64().unwrap_or(0.0),
            model["max_output_tokens"].as_u64().unwrap_or(0)
        ));
        ui.line(&format!("    capabilities: {}", model_capabilities(&model)));
        let detail = model["detail"].as_str().unwrap_or_default();
        if !detail.is_empty() {
            ui.line(&format!("    {detail}"));
        }
    }
    Ok(0)
}

fn provider_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    match subcommand.as_str() {
        "list" => list_providers(options, ui),
        "models" => provider_models(options, ui),
        "add" => provider_add(options, ui),
        "enable" => set_provider_enabled(options, ui, true),
        "disable" => set_provider_enabled(options, ui, false),
        _ => Err(CliError::Usage(format!(
            "unknown provider command: {subcommand}"
        ))),
    }
}

fn provider_models(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let Some(provider) = options.positionals.get(1) else {
        return Err(CliError::Usage(
            "provider models requires a provider id".to_owned(),
        ));
    };
    let provider = provider.trim();
    if provider.is_empty() {
        return Err(CliError::Usage(
            "provider models requires a provider id".to_owned(),
        ));
    }
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::PROVIDER_MODELS, Some(json!({"id": provider})))?;
    if options.json {
        ui.line(&result.to_string());
        return Ok(0);
    }
    ui.header(&format!(
        "Models for {}",
        result["provider"].as_str().unwrap_or(provider)
    ));
    for line in provider_model_lines(&result) {
        ui.line(&line);
    }
    Ok(0)
}

fn provider_model_lines(result: &Value) -> Vec<String> {
    let mut lines = vec![
        format!("protocol: {}", result["protocol"].as_str().unwrap_or("?")),
        format!("endpoint: {}", result["url"].as_str().unwrap_or("?")),
    ];
    let models = result["models"].as_array().cloned().unwrap_or_default();
    if models.is_empty() {
        lines.push("provider returned no models".to_owned());
        return lines;
    }
    lines.extend(
        models
            .into_iter()
            .filter_map(|model| model.as_str().map(str::to_owned))
            .map(|model| format!("  {model}")),
    );
    lines
}

fn auth_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "set".to_owned());
    if subcommand != "set" {
        return Err(CliError::Usage(format!(
            "unknown auth command: {subcommand}"
        )));
    }
    let Some(provider) = options.positionals.get(1) else {
        return Err(CliError::Usage(
            "auth set requires a provider id".to_owned(),
        ));
    };
    let provider = provider.trim().to_owned();
    let key = read_secret("API key: ")?;
    if key.trim().is_empty() {
        return Err(CliError::Usage("API key must not be empty".to_owned()));
    }
    let client = CoreClient::connect(options)?;
    let result = client.request(
        methods::PROVIDER_SET_API_KEY,
        Some(json!({"id": provider, "key": key})),
    )?;
    ui.line(&format!(
        "key saved for {} (key_configured={})",
        result["provider"].as_str().unwrap_or(&provider),
        result["key_configured"].as_bool().unwrap_or(false)
    ));
    Ok(0)
}

fn model_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    match subcommand.as_str() {
        "list" => list_providers(options, ui),
        "select" => model_select(options, ui),
        _ => Err(CliError::Usage(format!(
            "unknown model command: {subcommand}"
        ))),
    }
}

fn model_select(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let mut provider = options
        .provider
        .clone()
        .filter(|value| !value.trim().is_empty());
    let mut model = options
        .model
        .clone()
        .filter(|value| !value.trim().is_empty());
    if provider.is_none() || model.is_none() {
        if options.positionals.len() >= 3 {
            provider = Some(options.positionals[1].clone());
            model = Some(options.positionals[2].clone());
        } else {
            let result = client.request(methods::PROVIDER_LIST, None)?;
            let models = result["models"].as_array().cloned().unwrap_or_default();
            if models.is_empty() {
                return Err(CliError::Usage(
                    "no models configured; run `kl provider add` first".to_owned(),
                ));
            }
            if !io::stdin().is_terminal() {
                return Err(CliError::Usage(
                    "model select requires --provider/--model or an interactive terminal"
                        .to_owned(),
                ));
            }
            ui.header("Models");
            let mut rows = Vec::new();
            for (index, item) in models.iter().enumerate() {
                let item_provider = item["provider"].as_str().unwrap_or_default();
                let item_model = item["model"].as_str().unwrap_or_default();
                let protocol = item["protocol"].as_str().unwrap_or_default();
                let available = item["available"].as_bool().unwrap_or(false);
                ui.line(&format!(
                    "{}. {item_provider}/{item_model} [{protocol}] {}",
                    index + 1,
                    if available {
                        "available"
                    } else {
                        "unavailable"
                    }
                ));
                rows.push((item_provider.to_owned(), item_model.to_owned()));
            }
            let raw = prompt_line("Select model: ")?.ok_or(CliError::Cancelled)?;
            let selected = raw
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|value| *value >= 1 && *value <= rows.len())
                .ok_or_else(|| CliError::Usage("invalid model selection".to_owned()))?;
            provider = Some(rows[selected - 1].0.clone());
            model = Some(rows[selected - 1].1.clone());
        }
    }
    let provider = provider.unwrap();
    let model = model.unwrap();
    let result = client.request(
        methods::CONFIG_SET_DEFAULT_MODEL,
        Some(json!({"provider": provider, "model": model})),
    )?;
    ui.line(&format!(
        "default model: {}/{}",
        result["provider"].as_str().unwrap_or(&provider),
        result["model"].as_str().unwrap_or(&model)
    ));
    Ok(0)
}

fn provider_add(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    ui.header("Add provider");
    let id = prompt_line("Provider id: ")?
        .unwrap_or_default()
        .trim()
        .to_owned();
    if id.is_empty() {
        return Err(CliError::Usage("provider id is required".to_owned()));
    }
    let openai_chat = prompt_line("openai-chat URL (optional): ")?.unwrap_or_default();
    let anthropic = prompt_line("anthropic URL (optional): ")?.unwrap_or_default();
    let openai_responses = prompt_line("openai-responses URL (optional): ")?.unwrap_or_default();
    let key = read_secret("API key: ")?;
    if key.trim().is_empty() {
        return Err(CliError::Usage("API key is required".to_owned()));
    }
    let mut models = Vec::new();
    loop {
        let model_id = prompt_line("Model id (empty to finish): ")?
            .unwrap_or_default()
            .trim()
            .to_owned();
        if model_id.is_empty() {
            break;
        }
        let protocol = prompt_line("Protocol (openai-chat|anthropic|openai-responses): ")?
            .unwrap_or_default()
            .trim()
            .to_owned();
        let context_window = prompt_positive_int("context_window: ")?;
        let threshold = prompt_threshold("compact_threshold (0-1): ")?;
        let max_output = prompt_positive_int("max_output_tokens: ")?;
        let model_url = prompt_line("Model URL override (optional): ")?
            .unwrap_or_default()
            .trim()
            .to_owned();
        let mut model = json!({
            "id": model_id,
            "protocol": protocol,
            "context_window": context_window,
            "compact_threshold": threshold,
            "max_output_tokens": max_output
        });
        if !model_url.is_empty() {
            model["url"] = json!(model_url);
        }
        models.push(model);
    }
    if models.is_empty() {
        return Err(CliError::Usage("at least one model is required".to_owned()));
    }
    let enabled = ask_yes_no("Enable provider now? [Y/n] ", true)?;
    let set_default = ask_yes_no("Set first model as default? [y/N] ", false)?;
    if !enabled && set_default {
        return Err(CliError::Usage(
            "a disabled provider cannot be the default".to_owned(),
        ));
    }
    let mut protocols = serde_json::Map::new();
    if !openai_chat.trim().is_empty() {
        protocols.insert("openai-chat".to_owned(), json!(openai_chat.trim()));
    }
    if !anthropic.trim().is_empty() {
        protocols.insert("anthropic".to_owned(), json!(anthropic.trim()));
    }
    if !openai_responses.trim().is_empty() {
        protocols.insert(
            "openai-responses".to_owned(),
            json!(openai_responses.trim()),
        );
    }
    let provider = id.trim().to_owned();
    let first_model = models
        .first()
        .and_then(|model| model["id"].as_str())
        .unwrap_or_default()
        .to_owned();
    let client = CoreClient::connect(options)?;
    let upsert = client.request(
        methods::PROVIDER_UPSERT,
        Some(json!({
            "id": provider,
            "protocols": protocols,
            "models": models,
            "enabled": enabled
        })),
    )?;
    client.request(
        methods::PROVIDER_SET_API_KEY,
        Some(json!({"id": provider, "key": key})),
    )?;
    if set_default {
        client.request(
            methods::CONFIG_SET_DEFAULT_MODEL,
            Some(json!({"provider": provider, "model": first_model})),
        )?;
    }
    ui.line(&format!(
        "provider saved: {}",
        upsert["provider"].as_str().unwrap_or(&provider)
    ));
    ui.line(&format!(
        "path: {}",
        upsert["path"].as_str().unwrap_or_default()
    ));
    ui.line(&format!(
        "models: {}",
        upsert["models"].as_u64().unwrap_or(0)
    ));
    ui.line("key: configured");
    if set_default {
        ui.line(&format!("default: {provider}/{first_model}"));
    }
    Ok(0)
}

fn set_provider_enabled(options: &Options, ui: &Ui, enabled: bool) -> Result<i32, CliError> {
    let Some(provider) = options.positionals.get(1) else {
        return Err(CliError::Usage(format!(
            "provider {} requires a provider id",
            if enabled { "enable" } else { "disable" }
        )));
    };
    let provider = provider.trim().to_owned();
    let client = CoreClient::connect(options)?;
    let result = client.request(
        methods::PROVIDER_SET_ENABLED,
        Some(json!({"id": provider, "enabled": enabled})),
    )?;
    ui.line(&format!(
        "provider {}: enabled={}",
        result["provider"].as_str().unwrap_or(&provider),
        result["enabled"].as_bool().unwrap_or(enabled)
    ));
    Ok(0)
}

fn prompt_line(prompt: &str) -> Result<Option<String>, CliError> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(
        line.trim_end_matches('\n')
            .trim_end_matches('\r')
            .to_owned(),
    ))
}

struct RawModeGuard;

impl RawModeGuard {
    fn enter() -> io::Result<Self> {
        crossterm::terminal::enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

fn read_secret(prompt: &str) -> Result<String, CliError> {
    print!("{prompt}");
    io::stdout().flush()?;
    if !io::stdin().is_terminal() {
        let mut line = String::new();
        if io::stdin().read_line(&mut line)? == 0 {
            return Err(CliError::Cancelled);
        }
        return Ok(line.trim().to_owned());
    }
    let _guard = RawModeGuard::enter()?;
    let mut value = String::new();
    loop {
        match crossterm::event::read()? {
            crossterm::event::Event::Key(key)
                if key.kind != crossterm::event::KeyEventKind::Release =>
            {
                match key.code {
                    crossterm::event::KeyCode::Enter => {
                        println!();
                        return Ok(value);
                    }
                    crossterm::event::KeyCode::Backspace => {
                        if value.pop().is_some() {
                            print!("\x08 \x08");
                            let _ = io::stdout().flush();
                        }
                    }
                    crossterm::event::KeyCode::Char('c')
                        if key
                            .modifiers
                            .contains(crossterm::event::KeyModifiers::CONTROL) =>
                    {
                        println!();
                        return Err(CliError::Cancelled);
                    }
                    crossterm::event::KeyCode::Char(ch) if !ch.is_control() => {
                        value.push(ch);
                        print!("*");
                        let _ = io::stdout().flush();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn prompt_positive_int(prompt: &str) -> Result<u32, CliError> {
    let raw = prompt_line(prompt)?.ok_or(CliError::Cancelled)?;
    raw.trim()
        .parse::<u32>()
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| CliError::Usage("expected a positive integer".to_owned()))
}

fn prompt_threshold(prompt: &str) -> Result<f64, CliError> {
    let raw = prompt_line(prompt)?.ok_or(CliError::Cancelled)?;
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| (0.0..=1.0).contains(value))
        .ok_or_else(|| CliError::Usage("expected a number between 0 and 1".to_owned()))
}

fn ask_yes_no(prompt: &str, default_yes: bool) -> Result<bool, CliError> {
    let Some(raw) = prompt_line(prompt)? else {
        return Ok(default_yes);
    };
    let raw = raw.trim().to_ascii_lowercase();
    if raw.is_empty() {
        Ok(default_yes)
    } else {
        Ok(matches!(raw.as_str(), "y" | "yes"))
    }
}
fn plugin_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let subcommand = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    let client = CoreClient::connect(options)?;
    if subcommand == "list" {
        let result = client.request(methods::PLUGIN_LIST, None)?;
        let plugins = result["plugins"].as_array().cloned().unwrap_or_default();
        ui.header("Plugins");
        if plugins.is_empty() {
            ui.line("no plugins installed");
            return Ok(0);
        }
        for plugin in plugins {
            let enabled = plugin["enabled"].as_bool().unwrap_or(false);
            let healthy = plugin["healthy"].as_bool().unwrap_or(false);
            ui.line(&format!(
                "{}  v{}  {}  {}  {}  {}",
                plugin["id"].as_str().unwrap_or("?"),
                plugin["version"].as_str().unwrap_or("?"),
                plugin["kind"].as_str().unwrap_or("?"),
                if enabled { "enabled" } else { "disabled" },
                if healthy { "healthy" } else { "unhealthy" },
                plugin["detail"].as_str().unwrap_or("")
            ));
        }
        return Ok(0);
    }
    let response = match subcommand.as_str() {
        "install" => {
            let Some(path) = options.positionals.get(1) else {
                return Err(CliError::Usage("plugin install requires a path".to_owned()));
            };
            client.request(methods::PLUGIN_INSTALL, Some(json!({"path": path})))?
        }
        "reload" | "enable" | "disable" => {
            let Some(id) = options.positionals.get(1) else {
                return Err(CliError::Usage(format!(
                    "plugin {subcommand} requires a plugin id"
                )));
            };
            let method = match subcommand.as_str() {
                "reload" => methods::PLUGIN_RELOAD,
                "enable" => methods::PLUGIN_ENABLE,
                _ => methods::PLUGIN_DISABLE,
            };
            client.request(method, Some(json!({"id": id})))?
        }
        _ => {
            return Err(CliError::Usage(format!(
                "unknown plugin command: {subcommand}"
            )));
        }
    };
    ui.line(&pretty_json(&response));
    Ok(0)
}

fn review_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    if options.output_schema.is_some() {
        return Err(CliError::Usage(
            "--output-schema is only supported with `run`/`exec`".to_owned(),
        ));
    }
    let workspace = options
        .workspace
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let workspace = std::path::absolute(&workspace).unwrap_or(workspace);
    let mode = if options.strict {
        "strict"
    } else {
        options.review_mode.as_deref().unwrap_or("standard")
    };
    let client = CoreClient::connect(options)?;
    let mut params = json!({
        "workspace": workspace.to_string_lossy(),
        "mode": mode,
        "strict": options.strict
    });
    let base = if let Some(commit) = options
        .commit
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(format!("{commit}^!"))
    } else {
        options
            .base_ref
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    if let Some(base) = base {
        params["base"] = json!(base);
    }
    if let Some(instructions) = resolve_review_instructions(&options.positionals)? {
        params["instructions"] = json!(instructions);
    }
    let result = client.request(methods::REVIEW_RUN, Some(params))?;
    if options.json {
        ui.line(&result.to_string());
        return Ok(review_exit_code(&result));
    }
    if let Some(title) = options
        .review_title
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        ui.line(&format!("Commit: {}", title.trim()));
    }
    ui.line(&render_review(&result));
    Ok(review_exit_code(&result))
}

fn resolve_review_instructions(positionals: &[String]) -> Result<Option<String>, CliError> {
    if positionals.is_empty() {
        return Ok(None);
    }
    let supplied = positionals.join(" ");
    let supplied = supplied.trim();
    if io::stdin().is_terminal() {
        if supplied == "-" {
            return Err(CliError::Usage(
                "review prompt '-' requires piped stdin".to_owned(),
            ));
        }
        return Ok((!supplied.is_empty()).then(|| supplied.to_owned()));
    }
    let mut stdin = String::new();
    io::stdin().read_to_string(&mut stdin)?;
    let text = compose_task_text(supplied, Some(&stdin))?;
    Ok((!text.trim().is_empty()).then_some(text))
}

fn render_review(result: &Value) -> String {
    let mode = result["mode"].as_str().unwrap_or("standard");
    let summary = result["summary"].as_str().unwrap_or("");
    let findings = result["findings"].as_array().cloned().unwrap_or_default();
    let mut lines = vec![format!("Review ({mode}): {summary}")];
    if findings.is_empty() {
        lines.push("no findings".to_owned());
        return lines.join("\n");
    }
    for finding in findings {
        let severity = finding["severity"].as_str().unwrap_or("info");
        let file = finding["file"].as_str().unwrap_or("");
        let line = finding["line"].as_u64().unwrap_or(0);
        let confidence = finding["confidence"].as_f64().unwrap_or(0.0);
        let rule = finding["rule"].as_str().unwrap_or("unknown");
        let source = finding["source"].as_str().unwrap_or("unknown");
        let introduced = finding["introduced"].as_bool().unwrap_or(false);
        let low = finding["low_confidence"].as_bool().unwrap_or(false);
        let location = if file.trim().is_empty() {
            "(workspace)".to_owned()
        } else if line > 0 {
            format!("{file}:{line}")
        } else {
            file.to_owned()
        };
        let marker = if low { " LOW-CONFIDENCE" } else { "" };
        lines.push(format!(
            "[{severity}] {location} confidence={confidence:.2} {rule} ({source}) {}{marker}",
            if introduced { "introduced" } else { "existing" }
        ));
        if let Some(evidence) = finding["evidence"]
            .as_str()
            .filter(|value| !value.trim().is_empty())
        {
            lines.push(format!("  evidence: {evidence}"));
        }
        if let Some(recommendation) = finding["recommendation"]
            .as_str()
            .filter(|value| !value.trim().is_empty())
        {
            lines.push(format!("  fix: {recommendation}"));
        }
    }
    lines.join("\n")
}

fn review_exit_code(result: &Value) -> i32 {
    let high = result["findings"]
        .as_array()
        .map(|findings| {
            findings
                .iter()
                .any(|finding| matches!(finding["severity"].as_str(), Some("critical" | "high")))
        })
        .unwrap_or(false);
    if high { 1 } else { 0 }
}

fn audit_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let limit = options
        .positionals
        .first()
        .and_then(|value| value.parse::<i64>().ok())
        .map(|value| value.clamp(1, 1000))
        .unwrap_or(20);
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::AUDIT_TAIL, Some(json!({"limit": limit})))?;
    let records = result["records"].as_array().cloned().unwrap_or_default();
    ui.header(&format!("Audit (last {limit})"));
    for record in records {
        let ok = record["ok"].as_bool().unwrap_or(false);
        ui.line(&format!(
            "{}  {}  {:<5}  {:<10}  {}",
            record["timestamp"].as_str().unwrap_or(""),
            if ok { "ok  " } else { "fail" },
            record["decision"].as_str().unwrap_or(""),
            record["tool"].as_str().unwrap_or(""),
            record["resource"].as_str().unwrap_or("")
        ));
    }
    Ok(0)
}

fn config_command(options: &Options, _ui: &Ui) -> Result<i32, CliError> {
    let client = CoreClient::connect(options)?;
    let result = client.request(methods::CONFIG_GET, Some(json!({})))?;
    println!("{}", pretty_json(&result));
    Ok(0)
}

fn worktree_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let action = options
        .positionals
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    let name = options
        .positionals
        .get(1)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let session = options
        .session
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| CliError::Usage("worktree requires --session <id>".to_owned()))?;
    if !matches!(action.as_str(), "list" | "create" | "remove") {
        return Err(CliError::Usage(format!(
            "unknown worktree action: {action} (expected list|create|remove)"
        )));
    }
    if action == "list" && name.is_some() {
        return Err(CliError::Usage(
            "worktree list does not accept a name".to_owned(),
        ));
    }
    if matches!(action.as_str(), "create" | "remove") && name.is_none() {
        return Err(CliError::Usage(format!(
            "worktree {action} requires a name"
        )));
    }
    if action == "remove" && !options.auto_approve {
        if !io::stdin().is_terminal() {
            return Err(CliError::Usage(
                "worktree remove requires --yes when stdin is not interactive".to_owned(),
            ));
        }
        let name = name.as_deref().unwrap_or_default();
        if !ask_yes_no(&format!("Remove worktree {name}? [y/N] "), false)? {
            return Err(CliError::Cancelled);
        }
    }
    let client = CoreClient::connect(options)?;
    let mut params = json!({"session_id": session, "action": action});
    if let Some(name) = name.as_deref() {
        params["name"] = json!(name);
    }
    let result = client.request(methods::WORKSPACE_WORKTREE, Some(params))?;
    if options.json {
        println!("{}", result.to_string());
        return Ok(0);
    }
    ui.header("KL worktrees");
    if action == "list" {
        let entries = result["worktrees"].as_array().cloned().unwrap_or_default();
        if entries.is_empty() {
            ui.line("  no managed worktrees");
        }
        for entry in entries {
            let branch = entry
                .get("branch")
                .and_then(Value::as_str)
                .unwrap_or("detached");
            ui.line(&format!(
                "  {}  {}  head={}  {}",
                entry["name"].as_str().unwrap_or("?"),
                entry["path"].as_str().unwrap_or("?"),
                entry["head"].as_str().unwrap_or("?"),
                branch
            ));
        }
    } else {
        ui.line(&format!(
            "  {}",
            result["summary"].as_str().unwrap_or("worktree updated")
        ));
        let output = result["output"].as_str().unwrap_or_default();
        for line in output.lines().filter(|line| !line.trim().is_empty()) {
            ui.line(&format!("  {line}"));
        }
    }
    Ok(0)
}

fn goal_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let (session, action_index) = match options
        .session
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(session) => (session.to_owned(), 0usize),
        None => {
            let Some(session) = options
                .positionals
                .first()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
            else {
                return Err(CliError::Usage("goal requires a session id".to_owned()));
            };
            (session.to_owned(), 1usize)
        }
    };
    let action = options
        .positionals
        .get(action_index)
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "get".to_owned());
    let objective = options
        .positionals
        .iter()
        .skip(action_index + 1)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    if action == "set" && objective.trim().is_empty() {
        return Err(CliError::Usage("goal set requires an objective".to_owned()));
    }
    if action != "set" && !objective.trim().is_empty() {
        return Err(CliError::Usage(format!(
            "goal {action} does not accept an objective"
        )));
    }
    let client = CoreClient::connect(options)?;
    let result = match action.as_str() {
        "get" => client.request(
            methods::SESSION_GOAL_GET,
            Some(json!({"session_id": session})),
        )?,
        "set" => client.request(
            methods::SESSION_GOAL_SET,
            Some(json!({
                "session_id": session,
                "objective": objective.trim(),
                "status": "active"
            })),
        )?,
        "pause" | "resume" | "complete" => {
            let status = match action.as_str() {
                "pause" => "paused",
                "resume" => "active",
                _ => "complete",
            };
            client.request(
                methods::SESSION_GOAL_SET,
                Some(json!({"session_id": session, "status": status})),
            )?
        }
        "clear" => client.request(
            methods::SESSION_GOAL_CLEAR,
            Some(json!({"session_id": session})),
        )?,
        other => {
            return Err(CliError::Usage(format!(
                "unknown goal action: {other} (expected get|set|pause|resume|complete|clear)"
            )));
        }
    };
    if options.json {
        println!("{result}");
        return Ok(0);
    }
    if action == "clear" {
        ui.line(if result["cleared"].as_bool().unwrap_or(false) {
            "goal cleared"
        } else {
            "no goal to clear"
        });
        return Ok(0);
    }
    let Some(goal) = result.get("goal").filter(|goal| !goal.is_null()) else {
        ui.line("no goal is set");
        return Ok(0);
    };
    ui.header("KL goal");
    ui.line(&format!(
        "  status: {}",
        goal["status"].as_str().unwrap_or("?")
    ));
    ui.line(&format!(
        "  objective: {}",
        goal["objective"].as_str().unwrap_or("")
    ));
    let used = goal["tokens_used"].as_u64().unwrap_or(0);
    match goal["token_budget"].as_u64() {
        Some(budget) => ui.line(&format!("  tokens: {used}/{budget}")),
        None => ui.line(&format!("  tokens: {used}")),
    }
    ui.line(&format!(
        "  time: {}s",
        goal["time_used_seconds"].as_u64().unwrap_or(0)
    ));
    Ok(0)
}

fn execpolicy_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let Some(action) = options.positionals.first().map(String::as_str) else {
        return Err(CliError::Usage(
            "execpolicy requires the `check` subcommand".to_owned(),
        ));
    };
    if action != "check" {
        return Err(CliError::Usage(format!(
            "unknown execpolicy action: {action} (expected check)"
        )));
    }
    if options.rules.is_empty() {
        return Err(CliError::Usage(
            "execpolicy check requires at least one --rules <path>".to_owned(),
        ));
    }
    let command = &options.positionals[1..];
    if command.is_empty() {
        return Err(CliError::Usage(
            "execpolicy check requires a command".to_owned(),
        ));
    }
    let paths = options.rules.iter().map(PathBuf::from).collect::<Vec<_>>();
    let policy =
        ExecPolicy::load_files(&paths).map_err(|error| CliError::Validation(error.to_string()))?;
    let result = policy.check(command, options.resolve_host_executables);
    let output = if options.pretty {
        serde_json::to_string_pretty(&result)
    } else {
        serde_json::to_string(&result)
    }
    .map_err(|error| CliError::Validation(error.to_string()))?;
    ui.line(&output);
    Ok(0)
}

fn queue_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let session = options
        .positionals
        .first()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            options
                .session
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        })
        .ok_or_else(|| CliError::Usage("queue requires a session id".to_owned()))?;
    let action = options
        .positionals
        .get(1)
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_owned());
    let client = CoreClient::connect(options)?;
    let result = match action.as_str() {
        "list" => client.request(methods::QUEUE_LIST, Some(json!({"session_id": session})))?,
        "add" => {
            let prompt = options
                .positionals
                .iter()
                .skip(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            if prompt.trim().is_empty() {
                return Err(CliError::Usage("queue add requires a prompt".to_owned()));
            }
            client.request(
                methods::QUEUE_ENQUEUE,
                Some(json!({"session_id": session, "prompt": prompt})),
            )?
        }
        "remove" => {
            let queue_id = options
                .positionals
                .get(2)
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| CliError::Usage("queue remove requires a queue id".to_owned()))?;
            client.request(
                methods::QUEUE_REMOVE,
                Some(json!({"session_id": session, "queue_id": queue_id})),
            )?
        }
        "run" => client.request(
            methods::QUEUE_RUN_NEXT,
            Some(json!({"session_id": session})),
        )?,
        "steer" => {
            let prompt = options
                .positionals
                .iter()
                .skip(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            if prompt.trim().is_empty() {
                return Err(CliError::Usage("queue steer requires a prompt".to_owned()));
            }
            client.request(
                methods::TURN_STEER,
                Some(json!({"session_id": session, "prompt": prompt})),
            )?
        }
        other => {
            return Err(CliError::Usage(format!(
                "unknown queue action: {other} (expected list|add|remove|run|steer)"
            )));
        }
    };
    if options.json {
        println!("{result}");
        return Ok(0);
    }
    match action.as_str() {
        "list" => {
            ui.header("KL queue");
            let entries = result["queue"].as_array().cloned().unwrap_or_default();
            if entries.is_empty() {
                ui.line("  no queued prompts");
            }
            for entry in entries {
                ui.line(&format!(
                    "  {:<36} {}",
                    entry["id"].as_str().unwrap_or("?"),
                    entry["prompt"].as_str().unwrap_or("")
                ));
            }
        }
        "add" => ui.line(&format!(
            "queued {}",
            result["queued"]["id"].as_str().unwrap_or("?")
        )),
        "remove" => ui.line(&format!(
            "removed={}",
            result["removed"].as_bool().unwrap_or(false)
        )),
        "run" => {
            ui.line(&format!(
                "started={}",
                result["started"].as_bool().unwrap_or(false)
            ));
            if let Some(turn) = result.get("turn").filter(|turn| !turn.is_null()) {
                ui.line(&format!(
                    "  turn {} ({}/{})",
                    turn["turn_id"].as_str().unwrap_or("?"),
                    turn["provider"].as_str().unwrap_or("?"),
                    turn["model"].as_str().unwrap_or("?")
                ));
            }
        }
        "steer" => {
            if result["steered"].as_bool().unwrap_or(false) {
                ui.line(&format!(
                    "steered turn {}",
                    result["turn_id"].as_str().unwrap_or("?")
                ));
            } else if let Some(queued) = result.get("queued").filter(|queued| !queued.is_null()) {
                ui.line(&format!("queued {}", queued["id"].as_str().unwrap_or("?")));
            } else {
                ui.line("steer was not delivered");
            }
        }
        _ => {}
    }
    Ok(0)
}

fn daemon_command(options: &Options, ui: &Ui) -> Result<i32, CliError> {
    let action = options
        .positionals
        .first()
        .map(String::as_str)
        .unwrap_or("status");
    let client = options.to_client_options();
    let socket = options.socket_name.as_deref();
    match action {
        "status" => match kl_tui::daemon::status(&client, socket).map_err(CliError::Config)? {
            Some(info) => {
                if options.json {
                    println!("{}", json!({"running": true, "daemon": info}).to_string());
                } else {
                    ui.header("KL daemon");
                    ui.line(&format!(
                        "  running: {} {} (pid {})",
                        info.server_name, info.server_version, info.pid
                    ));
                    ui.line(&format!(
                        "  transport: {}  endpoint: {}",
                        info.transport, info.endpoint
                    ));
                }
                Ok(0)
            }
            None => {
                if options.json {
                    println!("{}", json!({"running": false}).to_string());
                } else {
                    ui.line("KL daemon is not running");
                }
                Ok(1)
            }
        },
        "start" => match kl_tui::daemon::start(&client, socket).map_err(CliError::Config)? {
            (info, started) => {
                if options.json {
                    println!(
                        "{}",
                        json!({"started": started, "daemon": info}).to_string()
                    );
                } else {
                    ui.header("KL daemon");
                    ui.line(&format!(
                        "  {}: {} {} (pid {}) on {}",
                        if started {
                            "started"
                        } else {
                            "already running"
                        },
                        info.server_name,
                        info.server_version,
                        info.pid,
                        info.endpoint
                    ));
                }
                Ok(0)
            }
        },
        "stop" => match kl_tui::daemon::stop(&client, socket).map_err(CliError::Config)? {
            stopped => {
                if options.json {
                    println!("{}", json!({"stopped": stopped}).to_string());
                } else {
                    ui.line(if stopped {
                        "KL daemon stopped"
                    } else {
                        "KL daemon is not running"
                    });
                }
                Ok(0)
            }
        },
        "restart" => match kl_tui::daemon::restart(&client, socket).map_err(CliError::Config)? {
            info => {
                if options.json {
                    println!("{}", json!({"restarted": true, "daemon": info}).to_string());
                } else {
                    ui.header("KL daemon");
                    ui.line(&format!(
                        "  restarted: {} {} (pid {}) on {}",
                        info.server_name, info.server_version, info.pid, info.endpoint
                    ));
                }
                Ok(0)
            }
        },
        other => Err(CliError::Usage(format!(
            "unknown daemon action: {other} (expected status|start|stop|restart)"
        ))),
    }
}

fn serve_command(options: &Options) -> Result<i32, CliError> {
    let core_path = locate_core(options.core_path.as_deref().map(Path::new))?;
    let mut command = Command::new(core_path);
    command.arg("--serve");
    if let Some(socket) = options
        .socket_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        command.arg("--socket").arg(socket);
    }
    if let Some(config) = options.config_path.as_deref() {
        let path = std::path::absolute(Path::new(config)).unwrap_or_else(|_| PathBuf::from(config));
        command.arg("--config").arg(&path);
        command.env("KL_CONFIG", path);
    }
    if let Some(home) = options.home_path.as_deref() {
        let path = std::path::absolute(Path::new(home)).unwrap_or_else(|_| PathBuf::from(home));
        command.arg("--home").arg(&path);
        command.env("KL_HOME", path);
    }
    let status = command.status()?;
    Ok(status.code().unwrap_or(1))
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn exec_review_rejects_output_schema_before_connecting() {
        let options = parse_args(args(&[
            "exec",
            "review",
            "--uncommitted",
            "--output-schema",
            "schema.json",
        ]))
        .unwrap();
        let error = exec_review(&options, &Ui::new()).unwrap_err();
        assert!(matches!(
            error,
            CliError::Usage(message) if message.contains("--output-schema")
        ));
    }

    #[test]
    fn provider_rows_format_capabilities_and_empty_fallback() {
        assert_eq!(
            model_capabilities(&json!({"capabilities": ["tools", "vision", "prompt_cache"]})),
            "tools, vision, prompt_cache"
        );
        assert_eq!(model_capabilities(&json!({})), "none");
    }

    #[test]
    fn provider_models_render_discovery_endpoint_and_ids() {
        let lines = provider_model_lines(&json!({
            "provider": "local",
            "protocol": "openai-chat",
            "url": "http://localhost:11434/v1/chat/completions",
            "models": ["qwen3", "llama3"]
        }));
        assert_eq!(
            lines,
            vec![
                "protocol: openai-chat",
                "endpoint: http://localhost:11434/v1/chat/completions",
                "  qwen3",
                "  llama3",
            ]
        );
        assert!(
            provider_model_lines(&json!({"models": []}))
                .last()
                .is_some_and(|line| line.contains("no models"))
        );
    }

    #[test]
    fn parses_defaults_and_task_options() {
        let defaults = parse_args(Vec::new()).unwrap();
        assert_eq!(defaults.command, "chat");
        assert_eq!(
            defaults.to_client_options().client_name.as_deref(),
            Some("kl-tui")
        );

        let options = parse_args(args(&[
            "run",
            "--provider",
            "local",
            "fix",
            "the",
            "build",
            "-y",
            "-v",
        ]))
        .unwrap();
        assert_eq!(options.command, "run");
        assert_eq!(options.provider.as_deref(), Some("local"));
        assert_eq!(options.task_text(), "fix the build");
        assert!(options.auto_approve);
        assert!(options.verbose);
    }

    #[test]
    fn projects_core_envelopes_into_jsonl_events() {
        let mut projector = TurnItemProjector::new();
        let value = json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {
                "session_id": "session-1",
                "seq": 1,
                "event": {
                    "type": "turn.delta",
                    "data": {"turn_id": "turn-1", "text": "hello"}
                }
            }
        });
        let (event, events) = project_exec_envelope(&mut projector, &value).unwrap();
        assert!(matches!(event, CoreEvent::TurnDelta { .. }));
        assert_eq!(events.len(), 2);
        assert_eq!(
            serde_json::to_value(&events[0]).unwrap(),
            json!({
                "type": "item.started",
                "item": {"id": "item_agent_message_7475726e2d31", "type": "agent_message", "text": ""}
            })
        );
        assert!(
            matches!(&events[1], ExecEvent::ItemUpdated { item } if item.id == "item_agent_message_7475726e2d31")
        );
    }

    #[test]
    fn exec_jsonl_projects_hosted_web_search_lifecycle() {
        let mut projector = TurnItemProjector::new();
        let envelope = |event: Value| {
            json!({
                "jsonrpc": "2.0",
                "method": "event",
                "params": {"event": event}
            })
        };
        let (_, started) = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "web_search",
                "data": {
                    "turn_id": "turn-1",
                    "call_id": "ws-1",
                    "status": "in_progress",
                    "query": "rust news"
                }
            })),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&started[0]).unwrap(),
            json!({
                "type": "item.started",
                "item": {
                    "id": "item_web_search_77732d31",
                    "type": "web_search",
                    "query": "rust news",
                    "status": "in_progress"
                }
            })
        );

        let (_, completed) = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "web_search",
                "data": {
                    "turn_id": "turn-1",
                    "call_id": "ws-1",
                    "status": "completed"
                }
            })),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&completed[0]).unwrap(),
            json!({
                "type": "item.completed",
                "item": {
                    "id": "item_web_search_77732d31",
                    "type": "web_search",
                    "query": "rust news",
                    "status": "completed"
                }
            })
        );
    }

    #[test]
    fn exec_jsonl_projects_plan_updates_as_checklist_items() {
        let mut projector = TurnItemProjector::new();
        let value = json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {
                "event": {
                    "type": "plan.updated",
                    "data": {
                        "turn_id": "turn-1",
                        "explanation": "Track migration",
                        "plan": [
                            {"step": "protocol", "status": "completed"},
                            {"step": "tui", "status": "in_progress"}
                        ]
                    }
                }
            }
        });
        let (_, events) = project_exec_envelope(&mut projector, &value).unwrap();
        assert_eq!(
            serde_json::to_value(&events[0]).unwrap(),
            json!({
                "type": "item.completed",
                "item": {
                    "id": "item_0",
                    "type": "plan_update",
                    "explanation": "Track migration",
                    "plan": [
                        {"step": "protocol", "status": "completed"},
                        {"step": "tui", "status": "in_progress"}
                    ]
                }
            })
        );
    }

    #[test]
    fn exec_jsonl_projects_mcp_tool_calls() {
        let mut projector = TurnItemProjector::new();
        let envelope = |event: Value| {
            json!({
                "jsonrpc": "2.0",
                "method": "event",
                "params": {"event": event}
            })
        };
        let started = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "tool.started",
                "data": {
                    "turn_id": "turn-1",
                    "call_id": "call-mcp",
                    "name": "mcp__github__create_issue",
                    "args": {"title": "bug"}
                }
            })),
        )
        .unwrap()
        .1;
        assert_eq!(
            serde_json::to_value(&started).unwrap(),
            json!([{
                "type": "item.started",
                "item": {
                    "id": "item_tool_63616c6c2d6d6370",
                    "type": "mcp_tool_call",
                    "server": "github",
                    "tool": "create_issue",
                    "arguments": {"title": "bug"},
                    "status": "in_progress"
                }
            }])
        );

        let completed = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "tool.completed",
                "data": {
                    "turn_id": "turn-1",
                    "call_id": "call-mcp",
                    "name": "mcp__github__create_issue",
                    "ok": true,
                    "summary": "called mcp tool create_issue",
                    "output": r##"{"content":[{"type":"text","text":"#1"}]}"##
                }
            })),
        )
        .unwrap()
        .1;
        assert_eq!(
            serde_json::to_value(&completed).unwrap(),
            json!([{
                "type": "item.completed",
                "item": {
                    "id": "item_tool_63616c6c2d6d6370",
                    "type": "mcp_tool_call",
                    "server": "github",
                    "tool": "create_issue",
                    "arguments": {"title": "bug"},
                    "status": "completed",
                    "result": {"content": [{"type": "text", "text": "#1"}]}
                }
            }])
        );
    }

    #[test]
    fn exec_jsonl_projects_hook_prompts() {
        let mut projector = TurnItemProjector::new();
        let value = json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {
                "event": {
                    "type": "hook.prompt",
                    "data": {
                        "turn_id": "turn-1",
                        "fragments": [{
                            "text": "check generated files",
                            "hook_run_id": "post_tool-7"
                        }]
                    }
                }
            }
        });
        let (_, events) = project_exec_envelope(&mut projector, &value).unwrap();
        assert_eq!(
            serde_json::to_value(&events).unwrap(),
            json!([
                {
                    "type": "item.started",
                    "item": {
                        "id": "item_0",
                        "type": "hook_prompt",
                        "fragments": [{
                            "text": "check generated files",
                            "hook_run_id": "post_tool-7"
                        }]
                    }
                },
                {
                    "type": "item.completed",
                    "item": {
                        "id": "item_0",
                        "type": "hook_prompt",
                        "fragments": [{
                            "text": "check generated files",
                            "hook_run_id": "post_tool-7"
                        }]
                    }
                }
            ])
        );
    }

    #[test]
    fn exec_jsonl_projects_view_image_as_image_view() {
        let mut projector = TurnItemProjector::new();
        let envelope = |event: Value| {
            json!({
                "jsonrpc": "2.0",
                "method": "event",
                "params": {"event": event}
            })
        };
        let started = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "tool.started",
                "data": {
                    "turn_id": "turn-1",
                    "call_id": "call-image",
                    "name": "view_image",
                    "args": {"path": "diagram.png"}
                }
            })),
        )
        .unwrap()
        .1;
        assert_eq!(
            serde_json::to_value(&started).unwrap(),
            json!([{
                "type": "item.started",
                "item": {
                    "id": "item_tool_63616c6c2d696d616765",
                    "type": "image_view",
                    "path": "diagram.png"
                }
            }])
        );

        let output = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "tool.output",
                "data": {
                    "turn_id": "turn-1",
                    "call_id": "call-image",
                    "stream": "stdout",
                    "chunk": "{}"
                }
            })),
        )
        .unwrap()
        .1;
        assert!(output.is_empty());

        let completed = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "tool.completed",
                "data": {
                    "turn_id": "turn-1",
                    "call_id": "call-image",
                    "name": "view_image",
                    "ok": true,
                    "summary": "viewed image",
                    "output": "{}"
                }
            })),
        )
        .unwrap()
        .1;
        assert_eq!(
            serde_json::to_value(&completed).unwrap(),
            json!([{
                "type": "item.completed",
                "item": {
                    "id": "item_tool_63616c6c2d696d616765",
                    "type": "image_view",
                    "path": "diagram.png"
                }
            }])
        );
    }

    #[test]
    fn exec_jsonl_projects_proposed_plan_deltas() {
        let mut projector = TurnItemProjector::new();
        let envelope = |event: Value| {
            json!({
                "jsonrpc": "2.0",
                "method": "event",
                "params": {"event": event}
            })
        };
        let first = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "plan.delta",
                "data": {"turn_id": "turn-1", "delta": "# Final plan\n"}
            })),
        )
        .unwrap()
        .1;
        assert_eq!(
            serde_json::to_value(&first).unwrap(),
            json!([
                {
                    "type": "item.started",
                    "item": {
                        "id": "item_plan_7475726e2d31",
                        "type": "plan",
                        "text": ""
                    }
                },
                {
                    "type": "item.updated",
                    "item": {
                        "id": "item_plan_7475726e2d31",
                        "type": "plan",
                        "text": "# Final plan\n"
                    }
                }
            ])
        );

        let second = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "plan.delta",
                "data": {"turn_id": "turn-1", "delta": "- verify\n"}
            })),
        )
        .unwrap()
        .1;
        assert_eq!(
            serde_json::to_value(&second).unwrap(),
            json!([{
                "type": "item.updated",
                "item": {
                    "id": "item_plan_7475726e2d31",
                    "type": "plan",
                    "text": "# Final plan\n- verify\n"
                }
            }])
        );

        let completed = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "turn.completed",
                "data": {
                    "turn_id": "turn-1",
                    "status": "completed",
                    "text": "",
                    "input_tokens": 1,
                    "output_tokens": 1
                }
            })),
        )
        .unwrap()
        .1;
        assert_eq!(
            serde_json::to_value(&completed[0]).unwrap(),
            json!({
                "type": "item.completed",
                "item": {
                    "id": "item_plan_7475726e2d31",
                    "type": "plan",
                    "text": "# Final plan\n- verify\n"
                }
            })
        );
    }

    #[test]
    fn exec_jsonl_exposes_all_approval_resources() {
        let mut projector = TurnItemProjector::new();
        let value = json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {
                "session_id": "session-1",
                "seq": 4,
                "event": {
                    "type": "tool.approval.requested",
                    "data": {
                        "turn_id": "turn-1",
                        "call_id": "call-1",
                        "approval_id": "approval-1",
                        "name": "apply_patch",
                        "action": "edit",
                        "resource": "src/lib.rs",
                        "resources": ["src/lib.rs", "docs/plan.md"],
                        "args": {"patch": "..."},
                        "reason": "edits require approval"
                    }
                }
            }
        });
        let (_, events) = project_exec_envelope(&mut projector, &value).unwrap();
        assert_eq!(
            serde_json::to_value(&events[0]).unwrap()["resources"],
            json!(["src/lib.rs", "docs/plan.md"])
        );
    }

    #[test]
    fn exec_jsonl_exposes_proposed_execpolicy_prefix() {
        let mut projector = TurnItemProjector::new();
        let value = json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {
                "session_id": "session-1",
                "seq": 4,
                "event": {
                    "type": "tool.approval.requested",
                    "data": {
                        "turn_id": "turn-1",
                        "call_id": "call-1",
                        "approval_id": "approval-1",
                        "name": "shell",
                        "action": "shell",
                        "resource": "cargo test --all",
                        "args": {"command": "cargo test --all"},
                        "reason": "shell commands require approval",
                        "proposed_execpolicy_amendment": ["cargo", "test"]
                    }
                }
            }
        });
        let (_, events) = project_exec_envelope(&mut projector, &value).unwrap();
        assert_eq!(
            serde_json::to_value(&events[0]).unwrap()["proposed_execpolicy_amendment"],
            json!(["cargo", "test"])
        );
    }

    #[test]
    fn exec_jsonl_projects_permission_requests_and_resolutions() {
        let mut projector = TurnItemProjector::new();
        let envelope = |event: Value| {
            json!({
                "jsonrpc": "2.0",
                "method": "event",
                "params": {"session_id": "session-1", "seq": 5, "event": event}
            })
        };
        let (event, events) = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "permissions.requested",
                "data": {
                    "request_id": "permission-1",
                    "turn_id": "turn-1",
                    "call_id": "call-1",
                    "started_at_ms": 42,
                    "reason": "write output",
                    "permissions": {"file_system": {"write": ["out"]}},
                    "cwd": "D:/workspace"
                }
            })),
        )
        .unwrap();
        assert!(matches!(event, CoreEvent::PermissionsRequested { .. }));
        assert_eq!(
            serde_json::to_value(&events[0]).unwrap(),
            json!({
                "type": "permissions.required",
                "request_id": "permission-1",
                "turn_id": "turn-1",
                "call_id": "call-1",
                "reason": "write output",
                "permissions": {"file_system": {"write": ["out"]}, "network": null},
                "cwd": "D:/workspace"
            })
        );

        let (event, events) = project_exec_envelope(
            &mut projector,
            &envelope(json!({
                "type": "permissions.resolved",
                "data": {
                    "request_id": "permission-1",
                    "turn_id": "turn-1",
                    "call_id": "call-1",
                    "permissions": {"file_system": {"write": ["out"]}},
                    "scope": "session"
                }
            })),
        )
        .unwrap();
        assert!(matches!(event, CoreEvent::PermissionsResolved { .. }));
        assert_eq!(
            serde_json::to_value(&events[0]).unwrap()["type"],
            "permissions.resolved"
        );
    }

    #[test]
    fn rejects_malformed_exec_envelopes() {
        let mut projector = TurnItemProjector::new();
        assert!(project_exec_envelope(&mut projector, &json!({"params": {}})).is_err());
        assert!(
            project_exec_envelope(
                &mut projector,
                &json!({"params": {"event": {"type": "unknown.event"}}})
            )
            .is_err()
        );
    }

    #[test]
    fn composes_stdin_and_explicit_prompts() {
        assert_eq!(compose_task_text("", Some("fix it\n")).unwrap(), "fix it");
        assert_eq!(
            compose_task_text("-", Some("from stdin\n")).unwrap(),
            "from stdin"
        );
        assert_eq!(
            compose_task_text("explain", Some("context\n")).unwrap(),
            "explain\n\n<stdin>\ncontext\n</stdin>"
        );
        assert_eq!(compose_task_text("explain", Some("\n")).unwrap(), "explain");
        assert!(compose_task_text("", Some("\n")).is_err());
        let options = parse_args(args(&["exec", "-", "--json"])).unwrap();
        assert_eq!(options.positionals, vec!["-"]);
        assert!(options.json);

        let options = parse_args(args(&[
            "exec",
            "--output-schema",
            "schema.json",
            "--skip-git-repo-check",
            "task",
        ]))
        .unwrap();
        assert_eq!(options.output_schema.as_deref(), Some("schema.json"));
        assert!(options.skip_git_repo_check);
    }

    #[test]
    fn parses_exec_resume_fork_review_and_session_flags() {
        let options = parse_args(args(&["exec", "resume", "--last", "continue"])).unwrap();
        assert_eq!(options.command, "exec");
        assert_eq!(options.positionals, vec!["resume", "continue"]);
        assert!(options.last);

        let options = parse_args(args(&[
            "exec",
            "--ephemeral",
            "fork",
            "--all",
            "session-7",
            "continue",
        ]))
        .unwrap();
        assert_eq!(options.positionals, vec!["fork", "session-7", "continue"]);
        assert!(options.ephemeral);
        assert!(options.all_sessions);

        let options = parse_args(args(&[
            "exec", "review", "--commit", "abc123", "--title", "Ship it",
        ]))
        .unwrap();
        assert!(options.uncommitted == false);
        assert_eq!(options.commit.as_deref(), Some("abc123"));
        assert_eq!(options.review_title.as_deref(), Some("Ship it"));
    }

    #[test]
    fn selects_sessions_by_uuid_name_or_latest() {
        let uuid = "12345678-1234-1234-1234-123456789abc";
        let sessions = vec![
            json!({"session_id": "session-b", "name": "Beta"}),
            json!({"session_id": "session-a", "name": "Alpha"}),
        ];
        assert_eq!(
            select_session_id(&sessions, Some(uuid), false).unwrap(),
            uuid
        );
        assert_eq!(
            select_session_id(&sessions, Some("alpha"), false).unwrap(),
            "session-a"
        );
        assert_eq!(
            select_session_id(&sessions, Some("session-b"), false).unwrap(),
            "session-b"
        );
        assert_eq!(
            select_session_id(&sessions, None, true).unwrap(),
            "session-b"
        );
        assert!(select_session_id(&sessions, Some("missing"), false).is_err());
        assert!(select_session_id(&sessions, None, false).is_err());
    }

    #[test]
    fn exec_review_validates_explicit_targets_before_running() {
        let ui = Ui::new();
        let options = parse_args(args(&["exec", "review"])).unwrap();
        assert!(matches!(
            exec_review(&options, &ui),
            Err(CliError::Usage(_))
        ));

        let options =
            parse_args(args(&["exec", "review", "--uncommitted", "--base", "main"])).unwrap();
        assert!(matches!(
            exec_review(&options, &ui),
            Err(CliError::Usage(_))
        ));

        let options = parse_args(args(&["exec", "review", "--title", "x"])).unwrap();
        assert!(matches!(
            exec_review(&options, &ui),
            Err(CliError::Usage(_))
        ));
    }

    #[test]
    fn validates_output_schema_subsets() {
        let schema = json!({
            "type": "object",
            "required": ["ok", "items"],
            "additionalProperties": false,
            "properties": {
                "ok": {"type": "boolean"},
                "items": {"type": "array", "items": {"type": "integer"}}
            }
        });
        assert!(validate_output_schema(r#"{"ok":true,"items":[1,2]}"#, &schema).is_ok());
        assert!(validate_output_schema(r#"{"ok":true,"items":[1,"x"]}"#, &schema).is_err());
        assert!(validate_output_schema(r#"{"ok":true}"#, &schema).is_err());
        assert!(validate_output_schema(r#"{"ok":true,"items":[],"extra":1}"#, &schema).is_err());
        assert!(validate_output_schema("not json", &schema).is_err());
    }

    #[test]
    fn parses_commands_subcommands_and_overrides() {
        let options = parse_args(args(&["resume", "session-7"])).unwrap();
        assert_eq!(options.command, "resume");
        assert_eq!(options.positionals, vec!["session-7"]);

        let options = parse_args(args(&["goal", "session-7", "pause"])).unwrap();
        assert_eq!(options.command, "goal");
        assert_eq!(options.positionals, vec!["session-7", "pause"]);

        let options = parse_args(args(&["provider", "enable", "local"])).unwrap();
        assert_eq!(options.command, "provider");
        assert_eq!(options.positionals, vec!["enable", "local"]);

        let options = parse_args(args(&[
            "exec",
            "--cd",
            "workspace",
            "-i",
            "one.png",
            "--image",
            "two.png",
            "-o",
            "last.txt",
            "--json",
            "fix",
            "it",
        ]))
        .unwrap();
        assert_eq!(options.command, "exec");
        assert_eq!(options.workspace.as_deref(), Some("workspace"));
        assert_eq!(options.images, vec!["one.png", "two.png"]);
        assert_eq!(options.output_last_message.as_deref(), Some("last.txt"));
        assert!(options.json);
        assert_eq!(options.task_text(), "fix it");

        for command in [
            "fork",
            "daemon",
            "agents",
            "subagent",
            "side",
            "hooks",
            "mcp",
            "sandbox",
            "completion",
            "archive",
            "unarchive",
            "delete",
            "search",
            "context",
            "new-context",
            "worktree",
            "queue",
            "goal",
        ] {
            let options = parse_args(args(&[command])).unwrap();
            assert_eq!(options.command, command);
        }

        assert_eq!(parse_args(args(&["--version"])).unwrap().command, "version");
        assert_eq!(parse_args(args(&["--help"])).unwrap().command, "help");

        let options = parse_args(args(&[
            "search",
            "needle",
            "--session",
            "session-7",
            "--workspace",
            "D:/work",
            "--archived",
            "--json",
        ]))
        .unwrap();
        assert_eq!(options.command, "search");
        assert_eq!(options.positionals, vec!["needle"]);
        assert_eq!(options.session.as_deref(), Some("session-7"));
        assert_eq!(options.workspace.as_deref(), Some("D:/work"));
        assert!(options.archived);
        assert!(options.json);

        let options = parse_args(args(&["agents", "pin", "session-7", "off", "--hidden"])).unwrap();
        assert_eq!(options.command, "agents");
        assert_eq!(options.positionals, vec!["pin", "session-7", "off"]);
        assert!(options.include_hidden);

        let options = parse_args(args(&["chat", "--no-alt-screen"])).unwrap();
        assert_eq!(options.command, "chat");
        assert!(options.no_alt_screen);

        let options = parse_args(args(&["exec", "--trust", "check"])).unwrap();
        assert_eq!(options.command, "exec");
        assert!(options.trust);
        assert_eq!(options.task_text(), "check");
    }

    #[test]
    fn renders_completion_scripts_for_supported_shells() {
        for shell in ["bash", "zsh", "fish", "powershell"] {
            let script = completion_script(shell).unwrap();
            assert!(script.contains("exec"), "{shell} script misses exec");
            assert!(
                script.contains("completion"),
                "{shell} script misses completion"
            );
        }
        assert!(
            completion_script("bash")
                .unwrap()
                .contains("complete -F _kl kl")
        );
        assert!(
            completion_script("powershell")
                .unwrap()
                .contains("Register-ArgumentCompleter")
        );
        assert!(completion_script("nope").is_err());
    }

    #[test]
    fn rejects_invalid_options() {
        assert!(parse_args(args(&["--mode", "nope"])).is_err());
        assert!(parse_args(args(&["--quality", "nope"])).is_err());
        assert!(parse_args(args(&["--agent", " "])).is_err());
        assert!(parse_args(args(&["--core"])).is_err());
        assert!(HELP_TEXT.contains("kl context <session>"));
        assert!(HELP_TEXT.contains("kl new-context <session>"));
        assert!(HELP_TEXT.contains("kl hooks [event]"));
        assert!(HELP_TEXT.contains("--no-alt-screen"));
        assert!(HELP_TEXT.contains("--trust"));
    }

    #[test]
    fn parses_selection_indices_and_review_results() {
        assert_eq!(parse_selection_indices("1, 3", 3), Some(vec![0, 2]));
        assert_eq!(parse_selection_indices("0", 3), None);
        assert_eq!(parse_selection_indices("4", 3), None);
        assert_eq!(parse_selection_indices("yes", 3), None);

        let clean = json!({"mode": "standard", "summary": "ok", "findings": []});
        assert!(render_review(&clean).contains("no findings"));
        assert_eq!(review_exit_code(&clean), 0);
        let high = json!({
            "mode": "strict",
            "summary": "bad",
            "findings": [{"severity": "high"}]
        });
        assert_eq!(review_exit_code(&high), 1);
    }

    #[test]
    fn renders_search_results_with_context_and_empty_state() {
        assert_eq!(
            render_search_results(&json!({"matches": []})),
            "no matching messages"
        );
        let rendered = render_search_results(&json!({
            "matches": [{
                "session_id": "session-2",
                "title": "Fix parser",
                "workspace": "D:\\project",
                "role": "assistant",
                "message_index": 3,
                "snippet": "... fix needle ...",
                "match_start": 8,
                "match_end": 14
            }],
            "next_cursor": 50
        }));
        assert!(rendered.contains("1 matching message(s)"), "{rendered}");
        assert!(
            rendered.contains("Fix parser [assistant] (session-2)"),
            "{rendered}"
        );
        assert!(rendered.contains("... fix needle ..."), "{rendered}");
        assert!(rendered.contains("D:\\project"), "{rendered}");
        assert!(rendered.contains("more matches available"), "{rendered}");
    }

    #[test]
    fn renders_context_budget_and_sources() {
        let rendered = render_context_result(&SessionContextResult {
            session_id: "session-1".to_owned(),
            workspace: "D:/work".to_owned(),
            provider: "scripted".to_owned(),
            model: "scripted".to_owned(),
            context_window: 8192,
            compact_threshold: 0.8,
            max_output_tokens: 1024,
            effective_context_budget_tokens: 6553,
            context_used_tokens: 120,
            context_remaining_tokens: 6433,
            window_messages: 2,
            history_messages: 6,
            context_start: 4,
            sources: vec![kl_tui::protocol::ContextSource {
                kind: kl_tui::protocol::ContextSourceKind::Memory,
                label: "notes.md".to_owned(),
                path: None,
                bytes: 42,
                truncated: true,
            }],
        });
        assert!(rendered.contains("120 used / 6553 tokens (6433 remaining)"));
        assert!(rendered.contains("2 active message(s) · 6 history message(s)"));
        assert!(rendered.contains("memory · notes.md · 42 bytes · truncated"));
    }

    #[test]
    fn renders_hook_list_and_empty_state() {
        let result = HookListResult {
            hooks: vec![kl_tui::protocol::HookInfo {
                event: "pre_tool".to_owned(),
                index: 0,
                command: "echo check".to_owned(),
            }],
        };
        let rendered = render_hooks(&result);
        assert!(rendered.contains("pre_tool"));
        assert!(rendered.contains("#0"));
        assert!(rendered.contains("echo check"));
        assert_eq!(
            render_hooks(&HookListResult { hooks: Vec::new() }),
            "no hooks configured"
        );
    }

    #[test]
    fn parses_mcp_subcommands_and_prompt_arguments() {
        let options = parse_args(args(&[
            "mcp",
            "prompt",
            "alpha",
            "review",
            "target=main.rs",
            "depth=2",
        ]))
        .unwrap();
        assert_eq!(options.command, "mcp");
        assert_eq!(
            options.positionals,
            vec!["prompt", "alpha", "review", "target=main.rs", "depth=2"]
        );
        let subscribe = parse_args(args(&["mcp", "subscribe", "alpha", "kl://notes"])).unwrap();
        assert_eq!(
            mcp_subscription_target(&subscribe, "subscribe").unwrap(),
            ("alpha".to_owned(), "kl://notes".to_owned())
        );
    }

    #[test]
    fn renders_mcp_inspect_resources_and_prompts() {
        let inspect: McpInspectResult = serde_json::from_value(json!({
            "servers": [{
                "name": "alpha",
                "enabled": true,
                "connected": true,
                "capabilities": ["prompts", "resources", "tools"],
                "tool_count": 1,
                "resource_count": 1,
                "template_count": 1,
                "prompt_count": 1
            }],
            "tools": [{
                "name": "mcp__alpha__echo",
                "description": "Echo text",
                "source": "mcp"
            }],
            "resources": [{
                "server": "alpha",
                "uri": "kl://notes",
                "name": "Notes",
                "description": "Project notes",
                "mime_type": "text/plain"
            }],
            "templates": [{
                "server": "alpha",
                "uri_template": "kl://notes/{id}",
                "name": "Note",
                "description": "Open a note"
            }],
            "prompts": [{
                "server": "alpha",
                "name": "review",
                "description": "Review a target",
                "arguments": [{
                    "name": "target",
                    "description": "File to review",
                    "required": true
                }]
            }],
            "subscriptions": [{"server": "alpha", "uri": "kl://notes"}]
        }))
        .unwrap();
        let rendered = render_mcp_inspect(&inspect);
        assert!(rendered.contains("alpha · connected · 1 tools · 1 resources"));
        assert!(rendered.contains("mcp__alpha__echo"));
        assert!(rendered.contains("kl://notes · Notes · text/plain"));
        assert!(rendered.contains("kl://notes/{id}"));
        assert!(rendered.contains("review [target*]"));
        assert!(rendered.contains("Resource subscriptions (1)"));
        assert!(rendered.contains("alpha · kl://notes"));

        let resource: McpResourceReadResult = serde_json::from_value(json!({
            "server": "alpha",
            "uri": "kl://notes",
            "contents": [{
                "uri": "kl://notes",
                "mime_type": "text/plain",
                "text": "Project note body",
                "truncated": true
            }]
        }))
        .unwrap();
        let rendered = render_mcp_resource(&resource);
        assert!(rendered.contains("MCP resource kl://notes from alpha"));
        assert!(rendered.contains("text/plain"));
        assert!(rendered.contains("Project note body"));
        assert!(rendered.contains("[truncated]"));

        let prompt: McpPromptGetResult = serde_json::from_value(json!({
            "server": "alpha",
            "name": "review",
            "description": "Review prompt",
            "messages": [{
                "role": "user",
                "text": "Review main.rs"
            }]
        }))
        .unwrap();
        let rendered = render_mcp_prompt(&prompt);
        assert!(rendered.contains("MCP prompt review from alpha"));
        assert!(rendered.contains("[user]\nReview main.rs"));

        let event = McpEventParams {
            server: "alpha".to_owned(),
            kind: McpEventKind::ResourceUpdated,
            uri: Some("kl://notes".to_owned()),
        };
        assert_eq!(
            render_mcp_event(&event),
            "MCP resource updated: alpha · kl://notes"
        );
    }

    #[test]
    fn renders_persistent_subagent_rows() {
        let rendered = render_subagent(&json!({
            "session_id": "child-1",
            "parent_session_id": "parent-1",
            "name": "scout",
            "task": "inspect",
            "last_message": "found two call sites",
            "status": "completed",
            "message_count": 4,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:01Z"
        }));
        assert!(rendered.contains("scout  [completed]  4 msgs"));
        assert!(rendered.contains("found two call sites"));
        assert!(rendered.contains("child-1"));
    }

    #[test]
    fn renders_side_conversation_rows() {
        let rendered = render_side(&json!({
            "session_id": "side-1",
            "parent_session_id": "parent-1",
            "message_count": 3
        }));
        assert!(rendered.contains("side side-1"));
        assert!(rendered.contains("parent parent-1"));
        assert!(rendered.contains("3 msgs"));
    }

    #[test]
    fn renders_agent_center_rows_and_groups() {
        let pinned = json!({
            "session_id": "session-1",
            "workspace": "D:/work",
            "provider": "scripted",
            "model": "scripted",
            "name": "Pinned task",
            "message_count": 5,
            "pinned": true,
            "archived": false
        });
        let child = json!({
            "session_id": "session-2",
            "parent_session_id": "session-1",
            "workspace": "D:/work",
            "provider": "scripted",
            "model": "scripted",
            "name": "Child task",
            "kind": "subagent",
            "status": "waiting_input",
            "message_count": 2,
            "hidden": true,
            "archived": false
        });
        assert_eq!(agent_session_group_index(&pinned), 0);
        assert_eq!(agent_session_group_index(&child), 1);
        let pinned_row = render_agent_session(&pinned);
        assert!(pinned_row.contains("Pinned task"));
        assert!(pinned_row.contains("5 msgs"));
        let child_row = render_agent_session(&child);
        assert!(child_row.contains("[subagent parent=session- hidden]"));
        assert!(child_row.contains("Child task"));
    }

    #[test]
    fn parses_execpolicy_check_options_and_trailing_command_flags() {
        let options = parse_args(args(&[
            "execpolicy",
            "check",
            "--rules",
            "a.rules",
            "--rules",
            "b.rules",
            "--pretty",
            "--resolve-host-executables",
            "git",
            "status",
            "--short",
        ]))
        .unwrap();
        assert_eq!(options.command, "execpolicy");
        assert_eq!(options.rules, vec!["a.rules", "b.rules"]);
        assert!(options.pretty);
        assert!(options.resolve_host_executables);
        assert_eq!(
            options.positionals,
            vec!["check", "git", "status", "--short"]
        );

        let options = parse_args(args(&[
            "execpolicy",
            "check",
            "--rules",
            "a.rules",
            "--",
            "-x",
            "--pretty",
        ]))
        .unwrap();
        assert_eq!(options.positionals, vec!["check", "-x", "--pretty"]);
        assert!(!options.pretty);
    }

    #[test]
    fn execpolicy_check_validates_required_inputs_and_runs() {
        let ui = Ui::new();
        let missing_rules = parse_args(args(&["execpolicy", "check", "git", "status"])).unwrap();
        assert!(matches!(
            execpolicy_command(&missing_rules, &ui),
            Err(CliError::Usage(_))
        ));
        let missing_command =
            parse_args(args(&["execpolicy", "check", "--rules", "a.rules"])).unwrap();
        assert!(matches!(
            execpolicy_command(&missing_command, &ui),
            Err(CliError::Usage(_))
        ));

        let temp = tempfile::tempdir().unwrap();
        let rules = temp.path().join("default.rules");
        std::fs::write(
            &rules,
            r#"prefix_rule(pattern = ["git", "status"], decision = "prompt")"#,
        )
        .unwrap();
        let options = parse_args(args(&[
            "execpolicy",
            "check",
            "--rules",
            rules.to_str().unwrap(),
            "git",
            "status",
            "--short",
        ]))
        .unwrap();
        assert_eq!(execpolicy_command(&options, &ui).unwrap(), 0);
    }
}
