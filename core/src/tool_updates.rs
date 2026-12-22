//! The versions of the AI tools' command lines (Réglages › Outils d'IA): the one on this machine,
//! the last one published, and the update. Every tool Mirador knows how to update is here, those
//! whose sessions it does not follow yet included.
//!
//! Mirador starts the user's own `claude`: nobody opens it in a terminal any more, so it never
//! gets to update itself, and stays behind the one an editor's extension brings along. A model
//! of the day then answers under the name of the one before.
//!
//! - The version: `claude --version`.
//! - The last one: where the tool's own project publishes it (npm, PyPI, GitHub). The request
//!   says nothing about the user. A tool that publishes it nowhere else than in its own update
//!   command has « Mettre à jour » all the time.
//! - The update: the tool's own command (`claude update`, `opencode upgrade`), which knows how it
//!   was installed and goes the same way; else the package manager it came from. It runs on the
//!   user's click, or alone for the tools set to « Automatique ».
//!
//! What only an editor brings (Claude Code's extension) is the editor's to update.

use crate::ai_tools;
use crate::http::{HttpClient, HttpError, HttpRequest};
use crate::model::AgentKind;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const LATEST_TIMEOUT: Duration = Duration::from_secs(15);
const VERSION_TIMEOUT: Duration = Duration::from_secs(15);
/// A tool weighs hundreds of megabytes, on any connection.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// For the end of what a program wrote, once it is over.
const LAST_WORDS_TIMEOUT: Duration = Duration::from_secs(2);
/// How old the last version read may get before Mirador asks again (milliseconds), and how long
/// « tout seul » waits after a failure on the same version.
pub const LATEST_MAX_AGE_MS: i64 = 6 * 60 * 60 * 1000;
/// The same while the user looks at the versions.
pub const LATEST_SHOWN_MAX_AGE_MS: i64 = 5 * 60 * 1000;

/// Where the last version of a tool is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Published {
    /// The npm registry, by package.
    Npm(&'static str),
    /// The Python registry, by project.
    PyPi(&'static str),
    /// The latest release of a GitHub repository.
    GitHub(&'static str),
    /// Nowhere Mirador knows: only the tool's own update can tell.
    ByTheTool,
}

/// What updates a tool, without a question to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Updater {
    /// Its own command, with these arguments: the first one is a subcommand its help lists.
    Own(&'static [&'static str]),
    /// npm, when it was installed that way: this package.
    Npm(&'static str),
    /// uv, when it was installed that way: this tool.
    Uv(&'static str),
}

/// A tool whose version Mirador follows: one line in [`TOOLS`] for each new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    /// As in [`ai_tools`], the name too.
    pub id: &'static str,
    pub name: &'static str,
    /// Its command line.
    pub command: &'static str,
    published: Published,
    updater: Updater,
    /// Its sessions in Mirador; `None` when Mirador does not follow them.
    pub agent: Option<AgentKind>,
}

const fn to_come(
    id: &'static str,
    name: &'static str,
    command: &'static str,
    published: Published,
    updater: Updater,
) -> Tool {
    Tool {
        id,
        name,
        command,
        published,
        updater,
        agent: None,
    }
}

/// Each command and each address comes from the tool's own documentation or sources (December
/// 2026). Muse Code and fx are missing: no update command found there.
pub const TOOLS: [Tool; 12] = [
    Tool {
        id: ai_tools::CLAUDE_CODE,
        name: "Claude Code",
        command: "claude",
        published: Published::Npm("@anthropic-ai/claude-code"),
        updater: Updater::Own(&["update"]),
        agent: Some(AgentKind::ClaudeCode),
    },
    Tool {
        id: ai_tools::CODEX,
        name: "Codex",
        command: "codex",
        published: Published::Npm("@openai/codex"),
        updater: Updater::Own(&["update"]),
        agent: Some(AgentKind::Codex),
    },
    to_come(
        "opencode",
        "OpenCode",
        "opencode",
        Published::Npm("opencode-ai"),
        Updater::Own(&["upgrade"]),
    ),
    to_come(
        "gemini-cli",
        "Gemini CLI",
        "gemini",
        Published::Npm("@google/gemini-cli"),
        Updater::Npm("@google/gemini-cli"),
    ),
    to_come(
        "cursor-agent",
        "Cursor Agent",
        "cursor-agent",
        Published::ByTheTool,
        Updater::Own(&["update"]),
    ),
    to_come(
        "mistral-vibe",
        "Mistral Vibe",
        "vibe",
        Published::PyPi("mistral-vibe"),
        // `vibe update` asks before it installs.
        Updater::Uv("mistral-vibe"),
    ),
    to_come(
        "kimi-code",
        "Kimi Code",
        "kimi",
        Published::Npm("@moonshot-ai/kimi-code"),
        Updater::Own(&["upgrade", "--yes"]),
    ),
    to_come(
        "grok-cli",
        "Grok CLI",
        "grok",
        Published::ByTheTool,
        Updater::Own(&["update"]),
    ),
    to_come(
        "hermes",
        "Hermes",
        "hermes",
        Published::GitHub("NousResearch/hermes-agent"),
        Updater::Own(&["update", "--yes"]),
    ),
    to_come(
        "devin",
        "Devin",
        "devin",
        Published::ByTheTool,
        Updater::Own(&["update"]),
    ),
    to_come(
        "antigravity",
        "Antigravity",
        "agy",
        Published::ByTheTool,
        Updater::Own(&["update"]),
    ),
    to_come(
        "copilot-cli",
        "GitHub Copilot CLI",
        "copilot",
        Published::Npm("@github/copilot"),
        Updater::Own(&["update"]),
    ),
];

pub fn tool(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.id == id)
}

/// `2.1.355`: three numbers, in order, shown as the tool writes them (`2025.09.18`). What
/// follows them (`-alpha.3`) is left out.
#[derive(Debug, Clone)]
pub struct Version {
    numbers: [u64; 3],
    text: String,
}

impl Version {
    /// The first version in what a tool prints: « 2.1.355 (Claude Code) », « codex-cli 0.178.0 ».
    pub fn find(text: &str) -> Option<Self> {
        text.split_whitespace()
            .find_map(|word| Self::parse(word.trim_start_matches('v')))
    }

    fn parse(word: &str) -> Option<Self> {
        let text = word.split(['-', '+', ',']).next()?;
        let mut parts = text.split('.').map(|part| part.parse::<u64>().ok());
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then(|| Self {
            numbers,
            text: text.to_string(),
        })
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.numbers == other.numbers
    }
}

impl Eq for Version {}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.numbers.cmp(&other.numbers)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// A tool's command line on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub version: Version,
    /// Mirador knows how to update this copy (npm and uv only update what they installed).
    pub updatable: bool,
}

/// What Mirador asks of this machine and of the registry; the tests answer in its place.
pub trait Machine: Send + Sync {
    /// The tool's command line; `None` without one.
    fn installed(&self, tool: &Tool) -> Option<Installed>;
    /// The last version published for this installation, `None` when only the tool can tell, or
    /// a sentence saying why not.
    fn latest(&self, tool: &Tool) -> Result<Option<Version>, String>;
    /// Updates the tool: the last line it printed, or why it failed.
    fn update(&self, tool: &Tool) -> Result<Option<String>, String>;
    /// Whether its versions stand side by side: an update leaves the running sessions alone.
    fn keeps_versions(&self, tool: &Tool) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The last version is not known: not read yet, or only the tool can tell.
    Unknown,
    UpToDate,
    Available,
    Updating,
    Failed,
}

/// A tool's version, as the interface shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolVersion {
    pub id: String,
    pub state: State,
    /// « Version 2.1.355, à jour ».
    pub label: String,
    /// What the last update said, when the version stayed the same; or why Mirador cannot
    /// update this copy.
    pub note: Option<String>,
    /// Why the last update failed.
    pub error: Option<String>,
    /// « Mettre à jour » has something to do.
    pub can_update: bool,
    /// Mirador knows how to update this copy: « Automatique » means something.
    pub updatable: bool,
}

#[derive(Debug, Clone, Default)]
struct Known {
    installed: Option<Installed>,
    latest: Option<Version>,
    /// Only the tool's own update tells whether there is a newer version.
    told_by_the_tool: bool,
    /// When the last version was read, or the tool last asked to update (milliseconds).
    asked_at: Option<i64>,
    updating: bool,
    /// An update that left the version as it was.
    outcome: Option<Outcome>,
}

#[derive(Debug, Clone)]
struct Outcome {
    /// The version it was for, when known.
    version: Option<Version>,
    at: i64,
    /// The command failed, with these words; else it ended well, on these.
    failed: bool,
    words: Option<String>,
}

impl Outcome {
    fn sentence(&self, tool: &Tool) -> String {
        match (&self.words, self.failed) {
            (Some(words), true) => tr!("La mise à jour a échoué : {0}", words),
            (None, true) => tr!("La mise à jour a échoué.").to_string(),
            (Some(words), false) => {
                tr!(
                    "La version n’a pas changé. {0} répond : {1}",
                    tool.name,
                    words
                )
            }
            (None, false) => tr!("La version n’a pas changé.").to_string(),
        }
    }
}

impl Known {
    fn newer(&self) -> Option<&Version> {
        let installed = self.installed.as_ref()?;
        self.latest
            .as_ref()
            .filter(|latest| **latest > installed.version)
    }

    fn is_fresh(&self, now: i64, max_age: i64) -> bool {
        self.asked_at
            .is_some_and(|at| (0..max_age).contains(&(now - at)))
    }

    /// A newer version is out, or may be.
    fn can_update(&self) -> bool {
        let updatable = self.installed.as_ref().is_some_and(|copy| copy.updatable);
        updatable && !self.updating && (self.told_by_the_tool || self.newer().is_some())
    }

    fn view(&self, tool: &Tool) -> Option<ToolVersion> {
        let copy = self.installed.as_ref()?;
        let installed = &copy.version;
        let newer = self.newer();
        // An outcome about a version installed since says nothing any more.
        let outcome = self
            .outcome
            .as_ref()
            .filter(|_| newer.is_some() || self.told_by_the_tool);
        let error = outcome.filter(|outcome| outcome.failed);
        let state = if self.updating {
            State::Updating
        } else if error.is_some() {
            State::Failed
        } else if newer.is_some() {
            State::Available
        } else if self.latest.is_some() {
            State::UpToDate
        } else {
            State::Unknown
        };
        let label = match (state, newer) {
            (State::Updating, Some(newer)) => {
                tr!("Version {0}, mise à jour vers la {1}…", installed, newer)
            }
            (State::Updating, None) => tr!("Version {0}, mise à jour…", installed),
            (_, Some(newer)) => tr!("Version {0}, la {1} est disponible", installed, newer),
            (State::UpToDate, None) => tr!("Version {0}, à jour", installed),
            _ => tr!("Version {0}", installed),
        };
        let note = if newer.is_some() && !copy.updatable {
            Some(tr!(
                "Mirador ne sait pas mettre à jour cette copie de {0} : reprenez ce qui l’a installée.",
                tool.name
            ))
        } else {
            outcome
                .filter(|outcome| !outcome.failed)
                .map(|outcome| outcome.sentence(tool))
        };
        Some(ToolVersion {
            id: tool.id.to_string(),
            state,
            label,
            note,
            error: error.map(|outcome| outcome.sentence(tool)),
            can_update: self.can_update(),
            updatable: copy.updatable,
        })
    }
}

/// What is known of the tools' versions, and the updates that run.
#[derive(Default)]
pub struct ToolUpdates {
    known: Mutex<HashMap<&'static str, Known>>,
}

impl ToolUpdates {
    fn with<T>(&self, tool: &Tool, change: impl FnOnce(&mut Known) -> T) -> T {
        change(locked(&self.known).entry(tool.id).or_default())
    }

    /// The tools with a command line on this machine. Reads what is known: quick.
    pub fn versions(&self) -> Vec<ToolVersion> {
        TOOLS
            .iter()
            .filter_map(|tool| self.with(tool, |known| known.view(tool)))
            .collect()
    }

    /// Reads the versions on this machine, and the last ones published when those known are
    /// older than `max_age` (milliseconds). Between two readings, a tool up to date is left alone
    /// unless `read_again`. A registry out of reach keeps what was known, and is asked again the
    /// next time. Returns whether something changed.
    pub fn check(&self, machine: &dyn Machine, now: i64, max_age: i64, read_again: bool) -> bool {
        let before = self.versions();
        for tool in &TOOLS {
            let known = self.with(tool, |known| known.clone());
            let is_fresh = known.is_fresh(now, max_age);
            // While its version is being replaced, it is read once the update is over.
            if known.updating || (is_fresh && known.newer().is_none() && !read_again) {
                continue;
            }
            let installed = machine.installed(tool);
            let is_missing = installed.is_none();
            self.with(tool, |known| known.installed = installed);
            if is_missing || is_fresh {
                continue;
            }
            match machine.latest(tool) {
                Ok(Some(latest)) => self.with(tool, |known| {
                    known.latest = Some(latest);
                    known.asked_at = Some(now);
                }),
                Ok(None) => self.with(tool, |known| {
                    known.told_by_the_tool = true;
                    known.latest = None;
                }),
                Err(error) => eprintln!("mirador: last version of {}: {error}", tool.name),
            }
        }
        self.versions() != before
    }

    /// Those of the `chosen` tools (their ids) to update now: a newer version, or a tool that
    /// alone can tell and was not asked for a while; not one whose update just came to nothing.
    pub fn due(&self, chosen: &[String], now: i64) -> Vec<&'static Tool> {
        TOOLS
            .iter()
            .filter(|tool| chosen.iter().any(|id| id == tool.id))
            .filter(|tool| {
                self.with(tool, |known| {
                    let just_tried = known.outcome.as_ref().is_some_and(|outcome| {
                        outcome.version == known.latest
                            && (0..LATEST_MAX_AGE_MS).contains(&(now - outcome.at))
                    });
                    let asked = known.told_by_the_tool && known.is_fresh(now, LATEST_MAX_AGE_MS);
                    known.can_update() && !just_tried && !asked
                })
            })
            .collect()
    }

    /// Marks the update of `tool` as running; false when it already runs or has nothing to do.
    /// [`ToolUpdates::update`] must follow.
    pub fn begin(&self, tool: &Tool) -> bool {
        self.with(tool, |known| {
            if !known.can_update() {
                return false;
            }
            known.updating = true;
            known.outcome = None;
            true
        })
    }

    /// Updates `tool`, then reads its version again. Takes minutes: off the interface's thread.
    pub fn update(&self, machine: &dyn Machine, tool: &Tool, now: i64) {
        let result = machine.update(tool);
        let installed = machine.installed(tool);
        self.with(tool, |known| {
            known.updating = false;
            let version = |copy: &Option<Installed>| copy.as_ref().map(|copy| copy.version.clone());
            let before = version(&known.installed);
            known.installed = installed.or(known.installed.take());
            let after = version(&known.installed);
            if known.told_by_the_tool {
                known.asked_at = Some(now);
                if after != before {
                    // The tool went to its last version: the one it now has.
                    known.latest = after;
                    return;
                }
            } else if known.newer().is_none() {
                return;
            }
            // Still behind though it ended well: its installer is late on the registry, or it
            // only says which command to run.
            let (failed, words) = match result {
                Err(error) => (true, Some(error)),
                Ok(words) => (false, words),
            };
            known.outcome = Some(Outcome {
                version: known.latest.clone(),
                at: now,
                failed,
                words: words.filter(|words| !words.is_empty()),
            });
        });
    }
}

/// This machine, and where the tools publish their versions.
pub struct Here {
    http: Box<dyn HttpClient>,
}

impl Default for Here {
    fn default() -> Self {
        Self {
            http: Box::new(crate::http::UreqClient::default()),
        }
    }
}

impl Here {
    /// The command line `name` in `env`, as Mirador starts it: in the login shell's `PATH` first.
    fn find(name: &str, env: &[(String, String)]) -> Option<PathBuf> {
        let path_var = env
            .iter()
            .find(|(key, _)| key == "PATH")
            .map(|(_, value)| std::ffi::OsString::from(value));
        ai_tools::cli_candidates(name, &crate::paths::home(), path_var.as_deref())
            .into_iter()
            .find(|candidate| candidate.is_file())
    }

    /// Runs `name`; `None` when it is not on this machine. Reads the login environment the first
    /// time (up to a few seconds).
    fn run(name: &str, args: &[&str], timeout: Duration) -> Option<Result<String, String>> {
        let env = environment();
        let mut command = crate::util::command(Self::find(name, &env)?);
        command
            .args(args)
            .env_clear()
            .envs(env)
            .current_dir(std::env::temp_dir());
        Some(run(command, timeout))
    }

    /// The tool's program, its links followed.
    fn program(tool: &Tool) -> Option<PathBuf> {
        Self::find(tool.command, &environment())?
            .canonicalize()
            .ok()
    }
}

/// The environment of the sessions Mirador starts.
fn environment() -> Vec<(String, String)> {
    crate::hosted::command::session_env(crate::hosted::login_env::login_environment())
}

impl Machine for Here {
    fn installed(&self, tool: &Tool) -> Option<Installed> {
        let printed = Self::run(tool.command, &["--version"], VERSION_TIMEOUT)?.ok()?;
        Some(Installed {
            version: Version::find(&printed)?,
            updatable: Self::program(tool).is_some_and(|program| updates(tool.updater, &program)),
        })
    }

    fn latest(&self, tool: &Tool) -> Result<Option<Version>, String> {
        let tag = if tool.id == ai_tools::CLAUDE_CODE {
            let settings = std::fs::read_to_string(crate::paths::claude_user_settings());
            claude_channel(settings.ok().as_deref(), Self::program(tool).as_deref())
        } else {
            "latest"
        };
        read_latest(self.http.as_ref(), tool.published, tag)
    }

    fn update(&self, tool: &Tool) -> Result<Option<String>, String> {
        let package;
        let (name, args): (&str, Vec<&str>) = match tool.updater {
            Updater::Own(args) => {
                // Another program may bear the same name, and take the word for a request to its
                // model: only a subcommand its help lists is run.
                let help = Self::run(tool.command, &["--help"], VERSION_TIMEOUT);
                if !help.is_some_and(|help| help.is_ok_and(|help| lists(&help, tool, args[0]))) {
                    let command = format!("{} {}", tool.command, args[0]);
                    return Err(tr!("« {0} » n’existe pas dans cette copie.", command));
                }
                (tool.command, args.to_vec())
            }
            Updater::Npm(name) => {
                package = format!("{name}@latest");
                ("npm", vec!["install", "--global", &package])
            }
            Updater::Uv(name) => ("uv", vec!["tool", "upgrade", name]),
        };
        match Self::run(name, &args, UPDATE_TIMEOUT) {
            Some(result) => result.map(|printed| last_line(&printed)),
            None => Err(tr!("{0} est introuvable sur cette machine.", name)),
        }
    }

    fn keeps_versions(&self, tool: &Tool) -> bool {
        Self::program(tool)
            .is_some_and(|program| is_under(&program, &Path::new(tool.command).join("versions")))
    }
}

/// Whether `updater` is what installed `program`. A second copy beside the user's would change
/// nothing of what they start.
fn updates(updater: Updater, program: &Path) -> bool {
    match updater {
        Updater::Own(_) => true,
        // A Homebrew formula keeps a `node_modules` of its own.
        Updater::Npm(package) => {
            is_under(program, &Path::new("lib/node_modules").join(package))
                && !program
                    .components()
                    .any(|part| part.as_os_str() == "Cellar")
        }
        Updater::Uv(project) => is_under(program, &Path::new("uv/tools").join(project)),
    }
}

/// Whether the help of a tool lists the subcommand `word`: « update|upgrade   Update… »,
/// « opencode upgrade [target]   upgrade… ».
fn lists(help: &str, tool: &Tool, word: &str) -> bool {
    help.lines().any(|line| {
        let mut words = line
            .split(|c: char| c.is_whitespace() || matches!(c, '|' | ',' | '│' | '`'))
            .filter(|word| !word.is_empty());
        match words.next() {
            Some(first) if first == tool.command => words.next() == Some(word),
            first => first == Some(word),
        }
    })
}

/// Whether `program` is somewhere under a folder ending with `folder`:
/// `~/.local/share/claude/versions` keeps each version in files of its own.
fn is_under(program: &Path, folder: &Path) -> bool {
    program
        .ancestors()
        .skip(1)
        .any(|parent| parent.ends_with(folder))
}

/// The channel this Claude Code follows: « stable » when its settings ask for it, or when
/// Homebrew installed the cask that tracks it.
fn claude_channel(settings: Option<&str>, program: Option<&Path>) -> &'static str {
    let cask = |name: &str| {
        program.is_some_and(|path| {
            path.components()
                .any(|part| part.as_os_str() == std::ffi::OsStr::new(name))
        })
    };
    if cask("claude-code@latest") {
        return "latest";
    }
    if cask("Caskroom") {
        return "stable";
    }
    let asked = settings
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| {
            value
                .get("autoUpdatesChannel")?
                .as_str()
                .map(str::to_string)
        });
    match asked.as_deref() {
        Some("stable") => "stable",
        _ => "latest",
    }
}

fn read_latest(
    http: &dyn HttpClient,
    published: Published,
    npm_tag: &str,
) -> Result<Option<Version>, String> {
    let (url, pointer) = match published {
        Published::Npm(package) => (
            format!("https://registry.npmjs.org/{package}/{npm_tag}"),
            "/version",
        ),
        Published::PyPi(project) => (
            format!("https://pypi.org/pypi/{project}/json"),
            "/info/version",
        ),
        Published::GitHub(repository) => (
            format!("https://api.github.com/repos/{repository}/releases/latest"),
            "/tag_name",
        ),
        Published::ByTheTool => return Ok(None),
    };
    let reply =
        http.send(&HttpRequest::get(&url, LATEST_TIMEOUT))
            .map_err(|error| match error {
                HttpError::Timeout => "no answer".to_string(),
                HttpError::Network(error) => error,
            })?;
    if reply.status != 200 {
        return Err(format!("{url} answered {}", reply.status));
    }
    reply
        .body
        .pointer(pointer)
        .and_then(|version| version.as_str())
        .and_then(Version::find)
        .map(Some)
        .ok_or_else(|| format!("no version at {url}"))
}

/// What `command` prints when it succeeds within `timeout`; else the last line it wrote, which
/// is where these tools say what went wrong.
fn run(mut command: Command, timeout: Duration) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let stdout = Output::read(child.stdout.take());
    let stderr = Output::read(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(tr!("pas de réponse en {0} min.", timeout.as_secs() / 60));
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    let printed = stdout.text();
    if status.success() {
        return Ok(printed);
    }
    let errors = stderr.text();
    Err(last_line(&errors)
        .or_else(|| last_line(&printed))
        .unwrap_or_default())
}

/// What a program writes, read aside: a full pipe would hold it.
struct Output {
    bytes: Arc<Mutex<Vec<u8>>>,
    ended: Receiver<()>,
}

impl Output {
    fn read(pipe: Option<impl Read + Send + 'static>) -> Self {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let (tell, ended) = std::sync::mpsc::channel();
        if let Some(mut pipe) = pipe {
            let bytes = Arc::clone(&bytes);
            std::thread::spawn(move || {
                let mut chunk = [0; 8192];
                while let Ok(count @ 1..) = pipe.read(&mut chunk) {
                    locked(&bytes).extend_from_slice(&chunk[..count]);
                }
                let _ = tell.send(());
            });
        }
        Self { bytes, ended }
    }

    /// Everything written, the program over. What it left running (a service started again
    /// after its update) may hold the pipe for hours: not waited for.
    fn text(&self) -> String {
        let _ = self.ended.recv_timeout(LAST_WORDS_TIMEOUT);
        String::from_utf8_lossy(&locked(&self.bytes)).into_owned()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The last line with words in it, without the terminal's colors, cut to a sentence's length.
fn last_line(output: &str) -> Option<String> {
    const LONGEST: usize = 240;
    let mut plain = String::with_capacity(output.len());
    let mut characters = output.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            plain.push(character);
            continue;
        }
        // `ESC [ … letter`.
        if characters.next_if_eq(&'[').is_some() {
            for code in characters.by_ref() {
                if code.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    let line = plain
        .split(['\n', '\r'])
        .map(str::trim)
        .rfind(|line| line.chars().any(char::is_alphanumeric))?;
    if line.chars().count() <= LONGEST {
        return Some(line.to_string());
    }
    Some(line.chars().take(LONGEST).chain(['…']).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::HttpReply;
    use serde_json::json;

    const CLAUDE: &Tool = &TOOLS[0];
    const CURSOR: &Tool = &TOOLS[4];

    fn version(text: &str) -> Version {
        Version::find(text).unwrap()
    }

    /// A machine with one tool, whose update brings `after`.
    struct Fake {
        tool: &'static Tool,
        installed: Mutex<Installed>,
        latest: Result<Option<Version>, String>,
        after: Result<Version, String>,
    }

    impl Fake {
        fn new(installed: &str, latest: &str) -> Self {
            Self {
                tool: CLAUDE,
                installed: Mutex::new(Installed {
                    version: version(installed),
                    updatable: true,
                }),
                latest: Ok(Some(version(latest))),
                after: Ok(version(latest)),
            }
        }

        /// The user changes the version themselves, in a terminal.
        fn install(&self, text: &str) {
            self.installed.lock().unwrap().version = version(text);
        }
    }

    impl Machine for Fake {
        fn installed(&self, tool: &Tool) -> Option<Installed> {
            (tool == self.tool).then(|| self.installed.lock().unwrap().clone())
        }
        fn latest(&self, _: &Tool) -> Result<Option<Version>, String> {
            self.latest.clone()
        }
        fn update(&self, _: &Tool) -> Result<Option<String>, String> {
            let after = self.after.clone()?;
            self.installed.lock().unwrap().version = after.clone();
            Ok(Some(format!("It is at {after}")))
        }
        fn keeps_versions(&self, _: &Tool) -> bool {
            true
        }
    }

    fn only(updates: &ToolUpdates) -> ToolVersion {
        let mut versions = updates.versions();
        assert_eq!(versions.len(), 1, "one tool on this machine");
        versions.remove(0)
    }

    #[test]
    fn the_tools_are_those_of_the_settings() {
        let places = ai_tools::Places::here();
        let listed = ai_tools::all(&places);
        for tool in &TOOLS {
            let found = listed.iter().find(|listed| listed.id == tool.id);
            assert_eq!(found.map(|found| found.name.as_str()), Some(tool.name));
            assert_eq!(
                found.map(|found| found.upcoming),
                Some(tool.agent.is_none())
            );
        }
    }

    #[test]
    fn versions_are_read_in_what_the_tools_print() {
        let read = |text: &str| Version::find(text).map(|version| version.to_string());
        assert_eq!(read("2.1.355 (Claude Code)\n").as_deref(), Some("2.1.355"));
        assert_eq!(read("codex-cli 0.178.0").as_deref(), Some("0.178.0"));
        assert_eq!(read("Hermes Agent v1.0.8").as_deref(), Some("1.0.8"));
        assert_eq!(read("v1.2.3-alpha.4").as_deref(), Some("1.2.3"));
        assert_eq!(read("2025.09.18-7ae6800").as_deref(), Some("2025.09.18"));
        assert_eq!(read("no version, 1.2 nor 1.2.3.4"), None);
        assert!(version("2.1.355") > version("2.1.99"));
        assert_eq!(version("2025.09.18"), version("2025.9.18"));
    }

    const NOW: i64 = 1_800_000_000_000;
    const HOUR: i64 = 60 * 60 * 1000;

    /// The tools due with all of them set to « Automatique ».
    fn due(updates: &ToolUpdates, now: i64) -> Vec<&'static Tool> {
        let all: Vec<String> = TOOLS.iter().map(|tool| tool.id.to_string()).collect();
        updates.due(&all, now)
    }

    #[test]
    fn only_the_tools_the_user_chose_are_updated_alone() {
        let updates = ToolUpdates::default();
        let machine = Fake::new("2.1.336", "2.1.355");
        updates.check(&machine, NOW, LATEST_MAX_AGE_MS, false);
        assert!(updates.due(&[], NOW).is_empty());
        assert!(updates.due(&[CURSOR.id.into()], NOW).is_empty());
        assert_eq!(
            updates.due(&[CURSOR.id.into(), CLAUDE.id.into()], NOW),
            [CLAUDE]
        );
        assert!(only(&updates).can_update, "a click still does it");
    }

    #[test]
    fn a_newer_version_is_offered_then_installed() {
        let updates = ToolUpdates::default();
        assert!(updates.versions().is_empty(), "nothing looked at yet");
        assert!(!updates.begin(CLAUDE), "nothing newer known");
        let machine = Fake::new("2.1.336", "2.1.355");
        assert!(updates.check(&machine, NOW, LATEST_MAX_AGE_MS, false));
        assert_eq!(only(&updates).state, State::Available);
        assert_eq!(
            only(&updates).label,
            "Version 2.1.336, la 2.1.355 est disponible"
        );
        assert_eq!(due(&updates, NOW), [CLAUDE]);

        assert!(only(&updates).can_update);
        assert!(updates.begin(CLAUDE));
        assert!(!only(&updates).can_update);
        assert!(!updates.begin(CLAUDE), "one at a time");
        assert!(due(&updates, NOW).is_empty());
        assert_eq!(only(&updates).state, State::Updating);
        updates.update(&machine, CLAUDE, NOW);
        assert_eq!(only(&updates).state, State::UpToDate);
        assert_eq!(only(&updates).label, "Version 2.1.355, à jour");
        assert_eq!(only(&updates).note, None);
        assert!(!only(&updates).can_update);
        assert!(due(&updates, NOW).is_empty());
    }

    #[test]
    fn the_last_version_is_asked_for_when_what_is_known_gets_old() {
        let updates = ToolUpdates::default();
        let mut machine = Fake::new("2.1.355", "2.1.355");
        let state = |machine: &Fake, now, read_again| {
            updates.check(machine, now, LATEST_MAX_AGE_MS, read_again);
            only(&updates).state
        };
        assert_eq!(state(&machine, NOW, false), State::UpToDate);
        machine.latest = Ok(Some(version("2.1.356")));
        assert_eq!(state(&machine, NOW + HOUR, false), State::UpToDate);
        assert_eq!(state(&machine, NOW + 6 * HOUR, false), State::Available);
        // Updated by the user in a terminal: seen without waiting for the registry's turn.
        machine.install("2.1.356");
        assert_eq!(state(&machine, NOW + 6 * HOUR, false), State::UpToDate);
        // Up to date and fresh: left alone, unless the user looks.
        machine.install("2.1.350");
        assert_eq!(state(&machine, NOW + 7 * HOUR, false), State::UpToDate);
        assert_eq!(state(&machine, NOW + 7 * HOUR, true), State::Available);
    }

    #[test]
    fn a_registry_out_of_reach_keeps_what_was_known() {
        let updates = ToolUpdates::default();
        let mut machine = Fake::new("2.1.336", "2.1.355");
        let latest = std::mem::replace(&mut machine.latest, Err("offline".into()));
        updates.check(&machine, NOW, LATEST_MAX_AGE_MS, false);
        assert_eq!(only(&updates).state, State::Unknown);
        assert_eq!(only(&updates).label, "Version 2.1.336");
        assert!(!only(&updates).can_update);
        // Asked again at once: nothing was read.
        machine.latest = latest;
        assert!(updates.check(&machine, NOW, LATEST_MAX_AGE_MS, false));
        machine.latest = Err("offline".into());
        assert!(!updates.check(&machine, NOW + 9 * HOUR, LATEST_MAX_AGE_MS, false));
        assert_eq!(only(&updates).state, State::Available);
    }

    #[test]
    fn a_failed_update_says_why_and_waits_before_trying_again_alone() {
        let updates = ToolUpdates::default();
        let mut machine = Fake::new("2.1.336", "2.1.355");
        machine.after = Err("No write permission".into());
        updates.check(&machine, NOW, LATEST_MAX_AGE_MS, false);
        assert!(updates.begin(CLAUDE));
        updates.update(&machine, CLAUDE, NOW);
        assert_eq!(only(&updates).state, State::Failed);
        assert_eq!(
            only(&updates).error.as_deref(),
            Some("La mise à jour a échoué : No write permission")
        );
        assert!(due(&updates, NOW + HOUR).is_empty(), "the same version");
        assert_eq!(due(&updates, NOW + 6 * HOUR), [CLAUDE]);
        assert!(updates.begin(CLAUDE), "a click tries again at once");

        // Said to be done, still behind.
        machine.after = Ok(version("2.1.336"));
        updates.update(&machine, CLAUDE, NOW);
        assert_eq!(only(&updates).state, State::Available);
        assert_eq!(only(&updates).error, None);
        assert_eq!(
            only(&updates).note.as_deref(),
            Some("La version n’a pas changé. Claude Code répond : It is at 2.1.336")
        );
        assert!(due(&updates, NOW + HOUR).is_empty());
        // The next version gets its chance.
        machine.latest = Ok(Some(version("2.1.356")));
        updates.check(&machine, NOW + HOUR, HOUR, false);
        assert_eq!(due(&updates, NOW + HOUR), [CLAUDE]);
        // Updated by the user meanwhile: nothing to say any more.
        machine.install("2.1.356");
        updates.check(&machine, NOW + HOUR, HOUR, false);
        assert_eq!(only(&updates).state, State::UpToDate);
        assert_eq!(only(&updates).note, None);
    }

    #[test]
    fn a_tool_that_alone_knows_its_last_version_can_always_be_asked() {
        let updates = ToolUpdates::default();
        let mut machine = Fake::new("2025.09.18", "2026.12.15");
        machine.tool = CURSOR;
        machine.latest = Ok(None);
        updates.check(&machine, NOW, LATEST_MAX_AGE_MS, false);
        assert_eq!(only(&updates).state, State::Unknown);
        assert_eq!(only(&updates).label, "Version 2025.09.18");
        assert!(only(&updates).can_update);
        assert_eq!(due(&updates, NOW), [CURSOR]);
        assert!(updates.begin(CURSOR));
        updates.update(&machine, CURSOR, NOW);
        assert_eq!(only(&updates).label, "Version 2026.12.15, à jour");
        assert!(due(&updates, NOW + HOUR).is_empty(), "just asked");
        assert_eq!(due(&updates, NOW + 6 * HOUR), [CURSOR]);
        // Nothing newer: its own words, not an error.
        assert!(updates.begin(CURSOR));
        updates.update(&machine, CURSOR, NOW + 6 * HOUR);
        assert_eq!(only(&updates).error, None);
        assert_eq!(
            only(&updates).note.as_deref(),
            Some("La version n’a pas changé. Cursor Agent répond : It is at 2026.12.15")
        );
        assert!(due(&updates, NOW + 7 * HOUR).is_empty());
    }

    #[test]
    fn a_copy_mirador_cannot_update_is_only_told() {
        let updates = ToolUpdates::default();
        let machine = Fake::new("0.70.0", "0.74.1");
        machine.installed.lock().unwrap().updatable = false;
        updates.check(&machine, NOW, LATEST_MAX_AGE_MS, false);
        let shown = only(&updates);
        assert_eq!(shown.label, "Version 0.70.0, la 0.74.1 est disponible");
        assert!(shown.note.is_some());
        assert!(!shown.can_update);
        assert!(!updates.begin(CLAUDE));
        assert!(due(&updates, NOW).is_empty());
    }

    #[test]
    fn a_package_manager_only_updates_what_it_installed() {
        let from = |updater, path: &str| updates(updater, Path::new(path));
        let npm = Updater::Npm("@google/gemini-cli");
        let module = "lib/node_modules/@google/gemini-cli/bundle/gemini.js";
        assert!(from(npm, &format!("/opt/homebrew/{module}")));
        let formula = format!("/opt/homebrew/Cellar/gemini-cli/0.74.1/libexec/{module}");
        assert!(!from(npm, &formula));
        let bun = "/Users/a/.bun/install/global/node_modules/@google/gemini-cli/bundle/gemini.js";
        assert!(!from(npm, bun));
        let uv = Updater::Uv("mistral-vibe");
        assert!(from(
            uv,
            "/Users/a/.local/share/uv/tools/mistral-vibe/bin/vibe"
        ));
        assert!(!from(
            uv,
            "/opt/homebrew/Cellar/mistral-vibe/3.2.7/bin/vibe"
        ));
        assert!(from(Updater::Own(&["update"]), "/usr/local/bin/copilot"));
    }

    #[test]
    fn only_a_subcommand_of_the_help_is_run() {
        let claude = "Commands:\n  update|upgrade         Check for updates\n";
        assert!(lists(claude, CLAUDE, "update"));
        let opencode = &TOOLS[2];
        assert!(lists(
            "  opencode upgrade [target]   upgrade opencode",
            opencode,
            "upgrade"
        ));
        let grok = tool("grok-cli").unwrap();
        // Another `grok`: what follows it is a message to a model.
        let other = "Usage: grok [options] [message...]\n  -u, --base-url  update the address\n";
        assert!(!lists(other, grok, "update"));
    }

    #[test]
    fn the_versions_installed_side_by_side_are_told_from_the_others() {
        let folder = Path::new("claude/versions");
        let native = "/Users/a/.local/share/claude/versions/2.1.355";
        assert!(is_under(Path::new(native), folder));
        let bundle = "/Users/a/.local/share/claude/versions/bundles/2.1.355@ade3/claude.app/Contents/MacOS/claude";
        assert!(is_under(Path::new(bundle), folder));
        let npm = "/opt/homebrew/lib/node_modules/@anthropic-ai/claude-code/bin/claude";
        assert!(!is_under(Path::new(npm), folder));
        let cask = "/opt/homebrew/Caskroom/claude-code/2.1.352/claude";
        assert!(!is_under(Path::new(cask), folder));
    }

    #[test]
    fn claude_code_follows_its_own_channel() {
        let stable = Some(r#"{"autoUpdatesChannel":"stable"}"#);
        let native = Path::new("/Users/a/.local/share/claude/versions/2.1.355");
        assert_eq!(claude_channel(None, Some(native)), "latest");
        assert_eq!(claude_channel(stable, Some(native)), "stable");
        assert_eq!(claude_channel(Some("not json"), None), "latest");
        let cask = Path::new("/opt/homebrew/Caskroom/claude-code/2.1.352/claude");
        assert_eq!(claude_channel(None, Some(cask)), "stable");
        let latest = Path::new("/opt/homebrew/Caskroom/claude-code@latest/2.1.355/claude");
        assert_eq!(claude_channel(stable, Some(latest)), "latest");
    }

    #[test]
    fn the_last_version_comes_from_where_the_tool_is_published() {
        struct Web(&'static str, u16, serde_json::Value);
        impl HttpClient for Web {
            fn send(&self, request: &HttpRequest) -> Result<HttpReply, HttpError> {
                assert_eq!(request.url, self.0);
                assert!(request.headers.is_empty(), "nothing about the user");
                Ok(HttpReply {
                    status: self.1,
                    body: self.2.clone(),
                })
            }
        }
        let npm = Published::Npm("@openai/codex");
        let url = "https://registry.npmjs.org/@openai/codex/latest";
        let read = |status, body| read_latest(&Web(url, status, body), npm, "latest");
        assert_eq!(
            read(200, json!({"version": "0.178.0"})),
            Ok(Some(version("0.178.0")))
        );
        assert!(read(404, json!(null)).is_err());
        assert!(read(200, json!({"name": "@openai/codex"})).is_err());

        let pypi = Web(
            "https://pypi.org/pypi/mistral-vibe/json",
            200,
            json!({"info": {"version": "3.2.7"}}),
        );
        assert_eq!(
            read_latest(&pypi, Published::PyPi("mistral-vibe"), "latest"),
            Ok(Some(version("3.2.7")))
        );
        let github = Web(
            "https://api.github.com/repos/NousResearch/hermes-agent/releases/latest",
            200,
            json!({"tag_name": "v1.0.8"}),
        );
        let hermes = Published::GitHub("NousResearch/hermes-agent");
        assert_eq!(
            read_latest(&github, hermes, "latest"),
            Ok(Some(version("1.0.8")))
        );
        let nowhere = Web("", 500, json!(null));
        assert_eq!(
            read_latest(&nowhere, Published::ByTheTool, "latest"),
            Ok(None)
        );
    }

    #[test]
    fn the_last_line_says_what_went_wrong() {
        assert_eq!(
            last_line(
                "Checking for updates\n\u{1b}[31mError: No write permission\u{1b}[0m\n\n  ──\n"
            ),
            Some("Error: No write permission".to_string())
        );
        assert_eq!(last_line("\n \n"), None);
        assert_eq!(
            last_line(&"a".repeat(400)).map(|line| line.chars().count()),
            Some(241)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_command_gives_its_output_or_its_last_words() {
        let sh = |script: &str| {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", script]);
            command
        };
        let soon = Duration::from_secs(10);
        assert_eq!(run(sh("echo 1.2.3"), soon).as_deref(), Ok("1.2.3\n"));
        assert_eq!(
            run(sh("echo out; echo nope >&2; exit 3"), soon),
            Err("nope".to_string())
        );
        assert!(run(sh("exec sleep 30"), Duration::from_millis(100)).is_err());
        // What it leaves running holds its output: its words come all the same.
        let started = Instant::now();
        assert_eq!(
            run(sh("sleep 20 & echo done"), soon).as_deref(),
            Ok("done\n")
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// The versions of this machine's tools, for real (starts them with `--version`, asks the
    /// registry, updates nothing):
    /// `cargo test -p mirador-core -- --ignored --nocapture live_tool_versions`.
    #[test]
    #[ignore]
    fn live_tool_versions() {
        let updates = ToolUpdates::default();
        let here = Here::default();
        let started = Instant::now();
        updates.check(&here, crate::util::now_ms(), 0, true);
        println!("{:#?} in {:?}", updates.versions(), started.elapsed());
        println!("side by side: {}", here.keeps_versions(CLAUDE));
        for tool in &TOOLS {
            println!("{}: {:?}", tool.name, here.latest(tool));
            if let (Updater::Own(args), Some(Ok(help))) = (
                tool.updater,
                Here::run(tool.command, &["--help"], VERSION_TIMEOUT),
            ) {
                println!("  {} listed: {}", args[0], lists(&help, tool, args[0]));
            }
        }
    }
}
