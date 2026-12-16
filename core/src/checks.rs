//! The checks an agent ran (tests, builds, linters) and what came out of them, for « À relire ».
//!
//! A check is « passed » or « failed » only with a proof, otherwise its result is unknown:
//!
//! - the exit code, when the command line lets it through. `cargo test | tail -5` ends with the
//!   code of `tail`, `cargo test; echo done` with the one of `echo`: neither proves anything;
//! - the code printed on purpose (`; echo "exit=$?"`);
//! - the tool's own words (« test result: ok », « 3 failed »), unless the command line cut or
//!   filtered its output in a way that could hide a failure.
//!
//! Nothing here depends on the agent: it takes a command line, an exit code and an output.

use crate::util::truncate;

/// A command line longer than this is not read: a script pasted in full, not a check.
const MAX_COMMAND_BYTES: usize = 20_000;
/// Longest command and proof shown.
const COMMAND_CHARS: usize = 200;
const PROOF_CHARS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckKind {
    Tests,
    Build,
    /// Linters, type checkers, format checks.
    Lint,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CheckResult {
    Passed,
    Failed,
    /// Nothing proves it passed or failed.
    #[default]
    Unknown,
}

/// Why a result is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Doubt {
    /// Its end is not in the history: stopped, or still running.
    NotEnded,
    /// The tests' own count says none ran.
    NoTestRan,
    /// It shows no error, and its exit code is not known.
    NoErrorShown,
    /// The command line hid its output and its exit code.
    Hidden,
}

/// What came out of a check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub result: CheckResult,
    /// The line of its output that shows the result, as the tool printed it.
    pub proof: Option<String>,
    /// Set when the result is unknown.
    pub doubt: Option<Doubt>,
}

/// How a command ended, as far as the agent's history tells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The command line's exit code; `None` when it is not known.
    pub exit_code: Option<i32>,
    /// What it printed, without a terminal's styles.
    pub output: String,
    /// The agent's own tool saw a failure behind the exit code 0.
    pub hidden_failure: bool,
}

/// One check of a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckCommand {
    pub kind: CheckKind,
    /// The check alone, without its redirections (`cargo test --workspace`).
    pub text: String,
    /// What runs it (`cargo test`), and where the command line went first (`cd web`).
    pub tool: String,
    pub folder: Option<String>,
    /// It ran everything: no file, package or name picked.
    pub whole: bool,
    /// It comes before another command of its pipeline, or after one: the pipeline's code is
    /// another command's.
    piped: bool,
    /// The output it printed may have been cut or filtered.
    filter: Filter,
    /// The code the next command prints: what comes before it on its line.
    printed_code: Option<String>,
}

/// What the rest of the pipeline does to a check's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    None,
    /// Cut after this many lines (`head -20`).
    Head(usize),
    /// Only the good lines are kept (`grep "test result: ok"`), or the output went elsewhere.
    Hides,
}

/// A command line holding checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckLine {
    pub checks: Vec<CheckCommand>,
    /// The exit code 0 proves that every check passed.
    zero_proves: bool,
    /// Another exit code proves that one of them failed.
    failure_proves: bool,
    /// One check, and nothing else that prints: the output is its own.
    alone: bool,
}

// MARK: - Reading the command line

/// The checks of a command line; `None` when it holds none.
pub fn read(command: &str) -> Option<CheckLine> {
    if command.len() > MAX_COMMAND_BYTES {
        return None;
    }
    let mut statements = statements(command);
    let options = shell_options(&statements);
    if options.stops {
        for statement in &mut statements {
            if statement.next == Join::Then {
                statement.next = Join::And;
            }
        }
    }
    let mut folder = None;
    let mut found: Vec<(usize, CheckCommand)> = Vec::new();
    let mut nested = false;
    for (index, statement) in statements.iter().enumerate() {
        for (rank, stage) in statement.stages.iter().enumerate() {
            let (words, is_nested) = plain_words(stage);
            nested |= is_nested;
            if rank == 0 && words.first().is_some_and(|w| w == "cd") {
                folder = words.get(1).cloned();
                continue;
            }
            let Some(recognised) = recognise(&words) else {
                continue;
            };
            let last = rank + 1 == statement.stages.len();
            let next = (statement.next == Join::Then)
                .then(|| statements.get(index + 1))
                .flatten();
            found.push((
                index,
                CheckCommand {
                    kind: recognised.kind,
                    text: truncate(&without_redirections(stage), COMMAND_CHARS),
                    tool: recognised.tool,
                    folder: folder.clone(),
                    whole: recognised.whole,
                    piped: !last && !options.pipefail,
                    filter: filter_of(stage, &statement.stages[rank + 1..]),
                    printed_code: next
                        .and_then(|next| printed_code(next, rank == 0, last || options.pipefail)),
                },
            ));
        }
    }
    let (first, last) = (found.first()?.0, found.last()?.0);
    let piped = found.iter().any(|(_, check)| check.piped);
    let chained = statements[first..]
        .iter()
        .all(|s| matches!(s.next, Join::And | Join::End));
    // The commands the final code can come from: those of the last `&&` chain.
    let chain = statements
        .iter()
        .rposition(|s| !matches!(s.next, Join::And | Join::End))
        .map_or(0, |i| i + 1);
    let ends_in_checks = last >= chain
        && statements[chain..].iter().enumerate().all(|(i, s)| {
            found.iter().any(|(index, _)| *index == chain + i)
                || s.stages.len() == 1 && is_harmless(&s.stages[0])
        });
    Some(CheckLine {
        zero_proves: chained && !piped && !nested,
        failure_proves: ends_in_checks && !piped && !nested,
        alone: found.len() == 1
            && statements.iter().enumerate().all(|(index, s)| {
                index == first || s.stages.len() == 1 && is_harmless(&s.stages[0])
            }),
        checks: found.into_iter().map(|(_, check)| check).collect(),
    })
}

/// The words of every command of a command line, without what surrounds them.
pub(crate) fn commands(command: &str) -> Vec<Vec<String>> {
    if command.len() > MAX_COMMAND_BYTES {
        return Vec::new();
    }
    statements(command)
        .iter()
        .flat_map(|s| &s.stages)
        .map(|stage| plain_words(stage).0)
        .collect()
}

/// How a statement is joined to the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Join {
    And,
    Or,
    /// `;` or a new line.
    Then,
    /// `&`: left running.
    Background,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Statement {
    /// The commands of its pipeline.
    stages: Vec<String>,
    next: Join,
}

/// Cuts a command line into its statements: quotes, `$(…)`, comments and here-documents are
/// stepped over. Not a full shell: what it misreads gives an unknown result, not a wrong one.
fn statements(command: &str) -> Vec<Statement> {
    let chars: Vec<char> = command.chars().collect();
    let mut found: Vec<Statement> = Vec::new();
    let mut stages: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut heredocs: Vec<String> = Vec::new();
    let mut i = 0;
    let at = |i: usize| chars.get(i).copied();
    let mut end = |stages: &mut Vec<String>, current: &mut String, next: Join| {
        let stage = std::mem::take(current);
        if !stage.trim().is_empty() {
            stages.push(stage.trim().to_string());
        }
        if !stages.is_empty() {
            found.push(Statement {
                stages: std::mem::take(stages),
                next,
            });
        }
    };
    while let Some(c) = at(i) {
        match c {
            '\\' if at(i + 1) == Some('\n') => i += 2,
            '\\' => {
                current.push(c);
                current.extend(at(i + 1));
                i += 2;
            }
            '\'' | '"' | '`' => {
                let close = closing_quote(&chars, i);
                current.extend(&chars[i..close]);
                i = close;
            }
            '$' if at(i + 1) == Some('(') => {
                let close = closing_parenthesis(&chars, i + 1);
                current.extend(&chars[i..close]);
                i = close;
            }
            '#' if current.is_empty() || current.ends_with(char::is_whitespace) => {
                while at(i).is_some_and(|c| c != '\n') {
                    i += 1;
                }
            }
            '<' if at(i + 1) == Some('<') && at(i + 2) != Some('<') => {
                let mut j = i + 2;
                while at(j).is_some_and(|c| c == '-' || c == ' ') {
                    j += 1;
                }
                let start = j;
                while at(j).is_some_and(|c| !c.is_whitespace() && !";|&<>".contains(c)) {
                    j += 1;
                }
                let name: String = chars[start..j]
                    .iter()
                    .filter(|c| !"'\"\\".contains(**c))
                    .collect();
                if !name.is_empty() {
                    heredocs.push(name);
                }
                i = j.max(i + 2);
            }
            '\n' => {
                i += 1;
                for name in heredocs.drain(..) {
                    i = after_heredoc(&chars, i, &name);
                }
                end(&mut stages, &mut current, Join::Then);
            }
            ';' => {
                i += 1;
                end(&mut stages, &mut current, Join::Then);
            }
            '&' if at(i + 1) == Some('&') => {
                i += 2;
                end(&mut stages, &mut current, Join::And);
            }
            // `2>&1` and `&>log` are redirections.
            '&' if current.ends_with('>') || at(i + 1) == Some('>') => {
                current.push(c);
                i += 1;
            }
            '&' => {
                i += 1;
                end(&mut stages, &mut current, Join::Background);
            }
            '|' if at(i + 1) == Some('|') => {
                i += 2;
                end(&mut stages, &mut current, Join::Or);
            }
            '|' => {
                i += if at(i + 1) == Some('&') { 2 } else { 1 };
                stages.push(std::mem::take(&mut current).trim().to_string());
            }
            _ => {
                current.push(c);
                i += 1;
            }
        }
    }
    end(&mut stages, &mut current, Join::End);
    if let Some(last) = found.last_mut()
        && last.next == Join::Then
    {
        last.next = Join::End;
    }
    found
}

/// Just after the quote closing the one at `open`.
fn closing_quote(chars: &[char], open: usize) -> usize {
    let quote = chars[open];
    let mut i = open + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' if quote != '\'' => i += 2,
            c if c == quote => return i + 1,
            _ => i += 1,
        }
    }
    chars.len()
}

/// Just after the parenthesis closing the one at `open`.
fn closing_parenthesis(chars: &[char], open: usize) -> usize {
    let mut depth = 0;
    let mut i = open;
    while i < chars.len() {
        match chars[i] {
            '\'' | '"' => {
                i = closing_quote(chars, i);
                continue;
            }
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    chars.len()
}

/// The start of the line after a here-document's last one.
fn after_heredoc(chars: &[char], from: usize, name: &str) -> usize {
    let mut start = from;
    while start < chars.len() {
        let end = chars[start..]
            .iter()
            .position(|c| *c == '\n')
            .map_or(chars.len(), |n| start + n);
        let line: String = chars[start..end].iter().collect();
        start = (end + 1).min(chars.len());
        if line.trim() == name {
            return start;
        }
    }
    chars.len()
}

#[derive(Default)]
struct ShellOptions {
    /// `set -e`: a failure ends the script.
    stops: bool,
    /// `set -o pipefail`: a pipeline fails with any of its commands.
    pipefail: bool,
}

fn shell_options(statements: &[Statement]) -> ShellOptions {
    let mut options = ShellOptions::default();
    for statement in statements {
        let words = words(&statement.stages[0]);
        if words.first().is_none_or(|w| w != "set") {
            continue;
        }
        for word in &words[1..] {
            if word == "pipefail" {
                options.pipefail = true;
            } else if word.starts_with('-') && !word.starts_with("--") && word.contains('e') {
                options.stops = true;
            }
        }
    }
    options
}

/// The words of a command, without their quotes.
fn words(stage: &str) -> Vec<String> {
    let chars: Vec<char> = stage.chars().collect();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut open = false;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            quote @ ('\'' | '"') => {
                let close = closing_quote(&chars, i);
                let end = if close > i + 1 && chars[close - 1] == quote {
                    close - 1
                } else {
                    close
                };
                word.extend(&chars[i + 1..end]);
                open = true;
                i = close;
                continue;
            }
            '\\' => {
                i += 1;
                word.extend(chars.get(i));
                open = true;
            }
            c if c.is_whitespace() => {
                if open {
                    words.push(std::mem::take(&mut word));
                    open = false;
                }
            }
            c => {
                word.push(c);
                open = true;
            }
        }
        i += 1;
    }
    if open {
        words.push(word);
    }
    words
}

/// The words of the command itself: without what surrounds it (`do`, `(`, `CI=1`, `time`,
/// `timeout 60`, `npx`) nor its redirections. Also whether it sits in a loop, a condition or a
/// group: its code is then not the command line's.
fn plain_words(stage: &str) -> (Vec<String>, bool) {
    let mut nested = false;
    let stage = stage.trim_start();
    let inner = stage.trim_start_matches(['(', ' ']);
    nested |= inner.len() < stage.len();
    let mut all: Vec<String> = words(inner)
        .into_iter()
        .filter(|w| !is_redirection(w))
        .collect();
    if nested && let Some(last) = all.last_mut() {
        *last = last.trim_end_matches(')').to_string();
    }
    let mut rest = all.as_slice();
    while let Some(word) = rest.first() {
        let skipped = match word.as_str() {
            "do" | "then" | "else" | "elif" | "if" | "while" | "until" | "!" | "{" => {
                nested = true;
                1
            }
            "time" | "command" | "exec" | "nice" | "caffeinate" | "sudo" | "env" | "npx"
            | "bunx" | "pnpx" | "xvfb-run" | "nohup" => 1 + options_count(&rest[1..]),
            "timeout" | "gtimeout" => {
                let options = options_count(&rest[1..]);
                2 + options
            }
            "uv" | "poetry" | "pipenv" | "pdm" | "hatch" | "rye"
                if rest.get(1).is_some_and(|w| w == "run") =>
            {
                2 + options_count(&rest[2..])
            }
            "pnpm" | "yarn" | "npm" | "bundle" | "composer" | "deno" | "mise"
                if rest
                    .get(1)
                    .is_some_and(|w| ["exec", "dlx", "x"].contains(&w.as_str())) =>
            {
                2 + options_count(&rest[2..])
            }
            "python" | "python3" if rest.get(1).is_some_and(|w| w == "-m") => 2,
            word if is_assignment(word) => 1,
            _ => break,
        };
        rest = &rest[skipped.min(rest.len())..];
    }
    (rest.to_vec(), nested)
}

/// How many options come first (`-s`, `--yes`).
fn options_count(words: &[String]) -> usize {
    words.iter().take_while(|w| w.starts_with('-')).count()
}

/// `CI=1`.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// `2>&1`, `>log`, `&>/dev/null`, or `>` alone (its file then counts as a word: harmless).
fn is_redirection(word: &str) -> bool {
    word.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&')
        .starts_with(['>', '<'])
}

fn without_redirections(stage: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut skip = false;
    for word in stage.split_whitespace() {
        if std::mem::take(&mut skip) {
            continue;
        }
        if is_redirection(word) {
            // `> log`: the file is the next word.
            skip = word.ends_with('>') || word.ends_with('<');
            continue;
        }
        kept.push(word);
    }
    kept.join(" ")
}

/// Commands that fail only when nothing was checked: the code still comes from the checks.
fn is_harmless(stage: &str) -> bool {
    let (words, _) = plain_words(stage);
    words.first().is_none_or(|w| {
        [
            "cd", "echo", "export", "set", "source", ".", "true", "printf", "pwd", "date",
        ]
        .contains(&w.as_str())
    })
}

// MARK: - Recognising a check

struct Recognised {
    kind: CheckKind,
    tool: String,
    whole: bool,
}

/// Options that pick a part of what there is to check; their value is the next word.
const PICKING: &[&str] = &[
    "-p",
    "--package",
    "--test",
    "--bin",
    "--example",
    "--lib",
    "--bins",
    "--doc",
    "--filter",
    "-k",
    "-t",
    "-m",
    "--testNamePattern",
    "--testPathPattern",
    "-run",
    "--run",
    "-g",
    "--grep",
    "--only-testing",
    "--product",
    "--target",
    "--tests",
    "-w",
    "--workspace=",
    "--project",
    "--ignored",
    "--skip",
    "--exact",
    "--changed",
    "--lf",
];

/// Options whose value is the next word, and that pick nothing.
const VALUED: &[&str] = &[
    "--features",
    "-F",
    "-j",
    "--jobs",
    "--manifest-path",
    "--config",
    "-c",
    "--profile",
    "--target-dir",
    "--test-threads",
    "--reporter",
    "--color",
    "--maxfail",
    "--tb",
    "-n",
    "--workers",
    "--timeout",
    "--max-warnings",
    "--ext",
    "-D",
    "-W",
    "-A",
    "--cov",
    "-o",
    "--message-format",
    "--error-format",
];

/// Nothing in `args` picks a part of what there is to check. What follows `--` goes to the tests
/// themselves, and can pick some too.
fn runs_everything(args: &[&str]) -> bool {
    let mut args = args.iter();
    while let Some(word) = args.next() {
        let option = word.split('=').next().unwrap_or(word);
        if PICKING.contains(&option) {
            return false;
        }
        if VALUED.contains(word) {
            args.next();
        } else if !word.starts_with('-') && !["run", "./...", "."].contains(word) {
            return false;
        }
    }
    true
}

fn recognise(words: &[String]) -> Option<Recognised> {
    let program = words.first()?;
    let program = program.rsplit('/').next().unwrap_or(program);
    let rest: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    if rest
        .iter()
        .any(|w| ["--help", "--version", "-h", "-V", "--list"].contains(w))
    {
        return None;
    }
    let sub = rest
        .iter()
        .position(|w| !w.starts_with(['-', '+']))
        .map(|i| (rest[i], &rest[i + 1..]));
    let has = |options: &[&str]| rest.iter().any(|w| options.contains(w));
    let found = |kind: CheckKind, tool: String, args: &[&str]| {
        Some(Recognised {
            kind,
            tool,
            whole: runs_everything(args),
        })
    };
    let named = |kind: CheckKind| found(kind, program.to_string(), &rest);
    use CheckKind::{Build, Lint, Tests};
    match program {
        "cargo" | "cross" => {
            let (sub, args) = sub?;
            let kind = match sub {
                "test" | "nextest" | "t" if has(&["--no-run"]) => Build,
                "test" | "nextest" | "t" => Tests,
                "build" | "b" | "check" | "c" => Build,
                "clippy" => Lint,
                "fmt" if has(&["--check"]) => Lint,
                "deny" | "audit" => Lint,
                _ => return None,
            };
            found(kind, format!("{program} {sub}"), args)
        }
        "go" => {
            let (sub, args) = sub?;
            let kind = match sub {
                "test" => Tests,
                "build" => Build,
                "vet" => Lint,
                _ => return None,
            };
            found(kind, format!("go {sub}"), args)
        }
        "npm" | "pnpm" | "yarn" | "bun" => package_script(program, &rest),
        "deno" | "swift" | "dotnet" | "mix" | "zig" | "flutter" | "dart" => {
            let (sub, args) = sub?;
            let kind = match sub {
                "test" => Tests,
                "build" | "compile" => Build,
                "lint" | "check" | "analyze" | "credo" => Lint,
                _ => return None,
            };
            found(kind, format!("{program} {sub}"), args)
        }
        "xcodebuild" => {
            let action = rest
                .iter()
                .find(|w| ["test", "build", "test-without-building", "analyze"].contains(*w));
            let kind = match action.copied() {
                Some("test" | "test-without-building") => Tests,
                Some("analyze") => Lint,
                Some(_) => Build,
                // Without an action it builds, or it only answers (`-version`, `-list`).
                None if has(&["-list", "-showBuildSettings"])
                    || !has(&["-scheme", "-target", "-project", "-workspace"]) =>
                {
                    return None;
                }
                None => Build,
            };
            Some(Recognised {
                kind,
                tool: format!("xcodebuild {}", action.copied().unwrap_or("build")),
                whole: !rest.iter().any(|w| w.starts_with("-only-testing")),
            })
        }
        "make" | "just" | "task" | "rake" | "mage" | "gradle" | "gradlew" | "mvn" | "mvnw"
        | "ninja" => {
            let targets: Vec<&str> = rest
                .iter()
                .filter(|w| !w.starts_with('-') && !w.contains('='))
                .map(|w| w.rsplit(':').next().unwrap_or(w))
                .collect();
            let kind = targets.iter().find_map(|t| script_kind(t))?;
            Some(Recognised {
                kind,
                tool: format!("{program} {}", targets.join(" ")),
                whole: true,
            })
        }
        "rails" | "artisan" => {
            let (sub, args) = sub?;
            (sub == "test" || sub.starts_with("test:"))
                .then(|| found(Tests, format!("{program} test"), args))?
        }
        "php" => {
            let words: Vec<String> = words[1..].to_vec();
            recognise(&words)
        }
        "playwright" | "cypress" => {
            let (sub, args) = sub?;
            ["test", "run"]
                .contains(&sub)
                .then(|| found(Tests, program.to_string(), args))?
        }
        "vitest" | "jest" | "mocha" | "ava" | "tap" | "pytest" | "py.test" | "tox" | "nox"
        | "unittest" | "phpunit" | "pest" | "rspec" | "minitest" | "ctest" | "bats" | "nextest"
        | "karma" => named(Tests),
        "node" if has(&["--test"]) => named(Tests),
        "tsc" | "vue-tsc" | "svelte-check" | "mypy" | "pyright" | "basedpyright" | "eslint"
        | "flake8" | "pylint" | "stylelint" | "rubocop" | "shellcheck" | "phpstan" | "psalm"
        | "golangci-lint" | "hadolint" | "actionlint" | "oxlint" | "ktlint" | "detekt"
        | "standardrb" | "clang-tidy" | "swiftlint" => named(Lint),
        "biome" | "ruff" => match sub {
            Some(("check" | "lint" | "ci", args)) => found(Lint, program.to_string(), args),
            Some(("format", args)) if has(&["--check"]) => {
                found(Lint, format!("{program} format"), args)
            }
            _ => None,
        },
        "prettier" | "black" | "isort" | "rustfmt" | "dprint"
            if has(&["--check", "-c", "check", "--check-only"]) =>
        {
            named(Lint)
        }
        "swiftformat" if has(&["--lint"]) => named(Lint),
        "next" | "vite" | "webpack" | "rollup" | "tsup" | "turbo" | "nx" | "esbuild" | "astro"
        | "nuxt" | "tauri" => {
            let targets: Vec<&str> = rest
                .iter()
                .copied()
                .filter(|w| !w.starts_with('-') && *w != "run")
                .collect();
            let kind = targets.iter().find_map(|t| script_kind(t))?;
            Some(Recognised {
                kind,
                tool: format!("{program} {}", targets.join(" ")),
                whole: !has(PICKING),
            })
        }
        _ => None,
    }
}

/// `npm test`, `pnpm --filter web run lint`, `yarn build`, `bun test`.
fn package_script(program: &str, rest: &[&str]) -> Option<Recognised> {
    let mut folder = None;
    let mut words = rest.iter().copied().peekable();
    let mut name = None;
    while let Some(word) = words.next() {
        match word {
            "--filter" | "-F" | "-C" | "--dir" | "--prefix" | "--cwd" | "-w" | "--workspace" => {
                folder = words.next();
            }
            "run" | "run-script" | "workspace" if name.is_none() => {
                if word == "workspace" {
                    folder = words.next();
                }
            }
            word if word.starts_with('-') => {}
            word => {
                name = Some(word);
                break;
            }
        }
    }
    let name = name?;
    // `npm install test-utils` is no check.
    if [
        "install", "i", "add", "remove", "ci", "exec", "dlx", "x", "publish", "view", "why",
    ]
    .contains(&name)
    {
        return None;
    }
    // `yarn vitest`, `pnpm tsc`: the tool itself.
    let kind = match script_kind(name) {
        Some(kind) => kind,
        None => {
            let direct: Vec<String> = std::iter::once(name)
                .chain(words)
                .map(str::to_string)
                .collect();
            return recognise(&direct);
        }
    };
    let args: Vec<&str> = words.collect();
    Some(Recognised {
        kind,
        tool: match folder {
            Some(folder) => format!("{program} {name} ({folder})"),
            None => format!("{program} {name}"),
        },
        whole: runs_everything(&args),
    })
}

/// What a script or a target checks, from its name (`test:unit`, `lint`, `typecheck`).
fn script_kind(name: &str) -> Option<CheckKind> {
    let name = name.to_lowercase();
    let parts: Vec<&str> = name
        .split([':', '-', '_', '.'])
        .filter(|p| !p.is_empty())
        .collect();
    let has = |names: &[&str]| parts.iter().any(|p| names.contains(p));
    // `lint:fix`, `test:watch`: they change or never end.
    if has(&["fix", "watch", "dev", "ui", "update"]) {
        return None;
    }
    if has(&["test", "tests", "e2e", "spec", "vitest", "jest", "verify"]) {
        Some(CheckKind::Tests)
    } else if has(&[
        "lint",
        "typecheck",
        "types",
        "tsc",
        "check",
        "eslint",
        "clippy",
        "analyze",
        "vet",
        "format",
    ]) && !(parts == ["format"])
    {
        Some(CheckKind::Lint)
    } else if has(&["build", "compile", "package", "assemble", "assembledebug"]) {
        Some(CheckKind::Build)
    } else {
        None
    }
}

// MARK: - What the command line does to the output

fn filter_of(stage: &str, after: &[String]) -> Filter {
    // Sent to a file: what the command line printed is not the check's.
    let redirected = stage.split_whitespace().any(|w| {
        let target = w.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&');
        is_redirection(w)
            && target.starts_with('>')
            && !target.starts_with(">&")
            && !w.starts_with('2')
    });
    if redirected {
        return Filter::Hides;
    }
    let mut cut = Filter::None;
    for stage in after {
        let words = words(stage);
        let program = words.first().map(String::as_str).unwrap_or_default();
        match program {
            "head" => cut = Filter::Head(head_lines(&words[1..])),
            // The end of the output is where the tools say how it went.
            "tail" | "cat" | "tee" | "xcbeautify" | "xcpretty" | "less" => {}
            "grep" | "egrep" | "rg" | "ggrep" => {
                if hides_failures(&words[1..]) {
                    return Filter::Hides;
                }
            }
            _ => return Filter::Hides,
        }
    }
    cut
}

/// `head -20`, `head -n 20`, `head`.
fn head_lines(args: &[String]) -> usize {
    args.iter()
        .find_map(|a| a.trim_start_matches(['-', 'n']).parse().ok())
        .unwrap_or(10)
}

/// The lines a `grep` keeps could not tell a failure.
fn hides_failures(args: &[String]) -> bool {
    let tells = |text: &str| {
        let text = text.to_lowercase();
        ["fail", "error", "err", "panic", "✖", "✘", "problem"]
            .iter()
            .any(|w| text.contains(w))
    };
    let inverted = args.iter().any(|a| {
        a == "--invert-match" || a.starts_with('-') && !a.starts_with("--") && a.contains('v')
    });
    let pattern = args.iter().find(|a| !a.starts_with('-'));
    let Some(pattern) = pattern else {
        return true;
    };
    if inverted {
        return tells(pattern);
    }
    // « test result » keeps the failed ones, « test result: ok » does not.
    let summary = pattern.to_lowercase().split('|').any(|part| {
        let part = part.trim_matches(|c: char| !c.is_alphanumeric());
        [
            "test result",
            "tests",
            "test files",
            "result",
            "tests:",
            "executed",
        ]
        .contains(&part)
    });
    !tells(pattern) && !summary
}

/// `echo "exit=$?"` right after the check: what its line starts with (`exit=`). `first`,
/// `last`: the check's place in its pipeline.
fn printed_code(next: &Statement, first: bool, last: bool) -> Option<String> {
    let words = words(next.stages.first()?);
    if next.stages.len() != 1 || words.first()? != "echo" {
        return None;
    }
    let text = words[1..].join(" ");
    let marks: &[(&str, bool)] = &[
        ("${PIPESTATUS[0]}", first),
        ("${pipestatus[1]}", first),
        ("$pipestatus[1]", first),
        ("$?", last),
    ];
    let (mark, _) = marks
        .iter()
        .find(|(mark, reads_check)| *reads_check && text.contains(mark))?;
    Some(text.split(mark).next().unwrap_or_default().to_string())
}

// MARK: - The results

/// The tool a line of output comes from, when its words tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Rust,
    TypeScript,
    Eslint,
    Swift,
    /// A package manager's script: its own words, and those of the tool it runs.
    Script,
}

fn family_of_line(line: &str) -> Option<Family> {
    let low = line.to_lowercase();
    if low.contains("error ts") {
        Some(Family::TypeScript)
    } else if low.contains("✖") && low.contains("problem") {
        Some(Family::Eslint)
    } else if low.starts_with("error[e")
        || low.contains("could not compile")
        || low.starts_with("finished `")
    {
        Some(Family::Rust)
    } else if low.contains(".swift:") || low.starts_with("build complete") {
        Some(Family::Swift)
    } else if [
        "npm err",
        "elifecycle",
        "err_pnpm",
        "✓ built in",
        "compiled successfully",
    ]
    .iter()
    .any(|w| low.contains(w))
    {
        Some(Family::Script)
    } else {
        None
    }
}

fn family_of_tool(tool: &str) -> Option<Family> {
    match tool.split(' ').next()? {
        "cargo" | "cross" => Some(Family::Rust),
        "tsc" | "vue-tsc" => Some(Family::TypeScript),
        "eslint" => Some(Family::Eslint),
        "swift" | "xcodebuild" => Some(Family::Swift),
        "npm" | "pnpm" | "yarn" | "bun" => Some(Family::Script),
        _ => None,
    }
}

impl CheckLine {
    /// The result of each check, in the order of [`CheckLine::checks`].
    pub fn verdicts(&self, outcome: &Outcome) -> Vec<Verdict> {
        use CheckResult::{Failed, Passed, Unknown};
        let lines: Vec<&str> = outcome.output.lines().map(str::trim).collect();
        let printed = self.printed_codes(&lines);
        let mut verdicts: Vec<Verdict> = self
            .checks
            .iter()
            .zip(&printed)
            .map(|(check, printed)| {
                let heard = self.lines_of(check, &lines);
                let failure = failure_line(check.kind, &heard);
                let success = success_line(check.kind, &heard);
                // The exit code first: it does not lie, when it is the check's.
                let exact = match (outcome.exit_code, printed) {
                    (_, Some(code)) => Some(*code == 0),
                    (Some(0), None) if self.zero_proves => Some(true),
                    (Some(code), None)
                        if code != 0 && self.failure_proves && self.checks.len() == 1 =>
                    {
                        Some(false)
                    }
                    _ => None,
                };
                let known = |result: CheckResult, line: Option<&str>| Verdict {
                    result,
                    proof: line.map(|l| truncate(l, PROOF_CHARS)),
                    doubt: None,
                };
                let unknown = |doubt: Doubt| Verdict {
                    doubt: Some(doubt),
                    ..known(Unknown, success)
                };
                let none_ran = check.kind == CheckKind::Tests && ran_no_test(&lines);
                let shown = self.shows_everything(check, lines.len());
                match exact {
                    Some(true) if none_ran => unknown(Doubt::NoTestRan),
                    Some(true) => known(Passed, success),
                    Some(false) => known(Failed, failure),
                    None if failure.is_some() => known(Failed, failure),
                    None if outcome.hidden_failure && self.checks.len() == 1 => known(Failed, None),
                    None if outcome.exit_code.is_none() => unknown(Doubt::NotEnded),
                    None if outcome.hidden_failure || !shown => unknown(Doubt::Hidden),
                    None if none_ran => unknown(Doubt::NoTestRan),
                    None if success.is_some() => known(Passed, success),
                    None => unknown(Doubt::NoErrorShown),
                }
            })
            .collect();
        // `a && b && c`: what ran before the one that failed passed.
        if self.zero_proves
            && outcome.exit_code.is_some_and(|code| code != 0)
            && let Some(last) = verdicts.iter().rposition(|v| v.result == Failed)
        {
            for verdict in &mut verdicts[..last] {
                if verdict.result == Unknown && verdict.doubt != Some(Doubt::NoTestRan) {
                    verdict.result = Passed;
                    verdict.doubt = None;
                }
            }
        }
        // One of them failed and only one can have: it is that one.
        if outcome.exit_code.is_some_and(|code| code != 0)
            && self.failure_proves
            && !verdicts.iter().any(|v| v.result == Failed)
        {
            let mut open = verdicts.iter_mut().filter(|v| v.result == Unknown);
            if let (Some(only), None) = (open.next(), open.next()) {
                only.result = Failed;
                only.doubt = None;
            }
        }
        verdicts
    }

    /// The lines a check can have printed. Alone in its command line: all of them. Otherwise
    /// those that only its kind of tests prints, and those whose words name its tool: an error
    /// of the type checker is not the linter's.
    fn lines_of<'a>(&self, check: &CheckCommand, lines: &[&'a str]) -> Vec<&'a str> {
        if self.alone {
            return lines.to_vec();
        }
        let tool = family_of_tool(&check.tool);
        let same_kind = self.checks.iter().filter(|c| c.kind == check.kind).count();
        // `pnpm typecheck` speaks as `tsc`, when no `tsc` runs beside it.
        let speaks = |line: Family| {
            tool == Some(line)
                || tool == Some(Family::Script)
                    && same_kind == 1
                    && check.kind != CheckKind::Tests
                    && self
                        .checks
                        .iter()
                        .all(|c| family_of_tool(&c.tool) != Some(line))
        };
        // A formatter's lines look like no other: none is read as another check's.
        let silent = check.tool.ends_with("fmt");
        lines
            .iter()
            .copied()
            .filter(|line| match family_of_line(line) {
                Some(family) => speaks(family) && !silent,
                None => check.kind == CheckKind::Tests && same_kind == 1 && is_count_of_tests(line),
            })
            .collect()
    }

    /// The codes printed by `echo $?`, each looked for after the previous one.
    fn printed_codes(&self, lines: &[&str]) -> Vec<Option<i32>> {
        let mut from = 0;
        self.checks
            .iter()
            .map(|check| {
                let prefix = check.printed_code.as_deref()?.trim_start();
                let (index, code) = lines.iter().enumerate().skip(from).find_map(|(i, line)| {
                    let rest = line.strip_prefix(prefix.trim_end())?.trim_start();
                    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                    Some((i, digits.parse().ok()?))
                })?;
                from = index + 1;
                Some(code)
            })
            .collect()
    }

    /// The output holds all this check had to say: not cut, not filtered, and no other check of
    /// its kind wrote in it.
    fn shows_everything(&self, check: &CheckCommand, lines: usize) -> bool {
        let alone = self.checks.iter().filter(|c| c.kind == check.kind).count() == 1;
        alone
            && match check.filter {
                Filter::None => true,
                Filter::Head(kept) => lines < kept,
                Filter::Hides => false,
            }
    }
}

/// « 12 » in « 12 failed », « 3 » in « Failed: 3 », « passed 41 failed 0 »: the numbers of a line
/// all come before their word, or all after.
fn count(line: &str, names: &[&str]) -> Option<u64> {
    let words: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || ",;|()[]=".contains(c))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect();
    let number = |i: usize| words.get(i).and_then(|w| w.parse::<u64>().ok());
    let counted = |word: &&str| {
        FAILED_WORDS.contains(word) || PASSED_WORDS.contains(word) || ERROR_WORDS.contains(word)
    };
    let first = words.iter().position(counted)?;
    let before = first.checked_sub(1).and_then(number).is_some();
    words.iter().enumerate().find_map(|(i, word)| {
        if !names.contains(word) {
            return None;
        }
        if before {
            i.checked_sub(1).and_then(number)
        } else {
            number(i + 1)
        }
    })
}

/// « test result: ok. 12 passed », « Tests  1 failed ».
fn is_count_of_tests(line: &str) -> bool {
    let low = line.to_lowercase();
    low.contains("test result: ")
        || low.contains("error: test failed")
        || count(&low, PASSED_WORDS).is_some()
        || low.starts_with("tests ") && count(&low, FAILED_WORDS).is_some()
}

const FAILED_WORDS: &[&str] = &["failed", "failures", "failure", "failing", "fail"];
const PASSED_WORDS: &[&str] = &["passed", "passing", "pass"];
const ERROR_WORDS: &[&str] = &["errors", "error"];

/// The line that tells the check failed.
fn failure_line<'a>(kind: CheckKind, lines: &[&'a str]) -> Option<&'a str> {
    const STARTS: &[&str] = &[
        "could not compile",
        "build failed",
        "failed to compile",
        "npm err!",
        "npm error",
        "elifecycle",
    ];
    lines.iter().copied().find(|line| {
        let low = line.to_lowercase();
        let bare = low.trim_start_matches(|c: char| !c.is_alphanumeric());
        let bare = ["error: ", "failure: "]
            .iter()
            .find_map(|w| bare.strip_prefix(w))
            .unwrap_or(bare);
        if STARTS.iter().any(|w| bare.starts_with(w)) || low.starts_with("error[e") {
            return true;
        }
        match kind {
            CheckKind::Tests => {
                let summary = count(&low, PASSED_WORDS).is_some()
                    || low.starts_with("tests")
                    || low.starts_with("test files")
                    || low.starts_with("executed ")
                    || low.contains(" examples, ")
                    || low.contains(" tests, ")
                    || low.starts_with('=')
                    || low.starts_with("# fail")
                    || low.starts_with("ℹ fail")
                    || count(&low, &["failing"]).is_some();
                low.contains("test result: failed")
                    || low.contains("error: test failed")
                    || low.contains("** test failed **")
                    || summary && count(&low, FAILED_WORDS).is_some_and(|n| n > 0)
                    || low.starts_with("--- fail")
                    || low == "fail"
                    || line.starts_with("FAIL\t")
                    || low.contains("test run with") && low.contains(" failed ")
            }
            CheckKind::Build | CheckKind::Lint => {
                low.starts_with("error:")
                    || low.contains(": error:")
                    || low.contains("error ts")
                    || count(&low, ERROR_WORDS).is_some_and(|n| n > 0)
            }
        }
    })
}

/// The line that tells the check passed: the one with the most tests.
fn success_line<'a>(kind: CheckKind, lines: &[&'a str]) -> Option<&'a str> {
    let tells = |line: &&str| {
        let low = line.to_lowercase();
        match kind {
            CheckKind::Tests => {
                low.starts_with("test result: ok")
                    || low.contains("** test succeeded **")
                    || low.contains("build successful")
                    || low.starts_with("ok (")
                    || low.starts_with("passed!")
                    || line.starts_with("ok  \t")
                    || low.contains("test run with") && low.contains(" passed")
                    || count(&low, FAILED_WORDS) == Some(0)
                    || count(&low, PASSED_WORDS).is_some_and(|n| n > 0)
                        && count(&low, FAILED_WORDS).is_none_or(|n| n == 0)
            }
            CheckKind::Build => {
                low.starts_with("finished ")
                    || low.starts_with("build complete")
                    || low.contains("build succeeded")
                    || low.contains("build success")
                    || low.contains("compiled successfully")
                    || low.contains("✓ built in")
            }
            CheckKind::Lint => {
                low.starts_with("finished ")
                    || low.contains("all checks passed")
                    || low.contains("no issues found")
                    || low.contains("no fixes applied")
                    || low.contains("no errors")
                    || low.contains("all matched files use")
                    || low.contains("no offenses")
                    || count(&low, ERROR_WORDS) == Some(0)
            }
        }
    };
    lines
        .iter()
        .copied()
        .filter(tells)
        .max_by_key(|line| count(&line.to_lowercase(), PASSED_WORDS).unwrap_or(0))
}

/// The tests' own count says none ran (a name that matches nothing).
fn ran_no_test(lines: &[&str]) -> bool {
    let counts: Vec<u64> = lines
        .iter()
        .filter_map(|line| count(&line.to_lowercase(), &["passed", "passing"]))
        .collect();
    !counts.is_empty() && counts.iter().sum::<u64>() == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use CheckKind::{Build, Lint, Tests};
    use CheckResult::{Failed, Passed, Unknown};

    fn kinds(command: &str) -> Vec<CheckKind> {
        read(command).map_or(Vec::new(), |line| {
            line.checks.iter().map(|c| c.kind).collect()
        })
    }

    fn results(command: &str, exit_code: Option<i32>, output: &str) -> Vec<CheckResult> {
        let outcome = Outcome {
            exit_code,
            output: output.into(),
            hidden_failure: false,
        };
        read(command)
            .unwrap()
            .verdicts(&outcome)
            .into_iter()
            .map(|v| v.result)
            .collect()
    }

    #[test]
    fn recognises_the_checks() {
        assert_eq!(kinds("cargo test --workspace"), [Tests]);
        assert_eq!(
            kinds("cd core && cargo +nightly clippy -- -D warnings"),
            [Lint]
        );
        assert_eq!(
            kinds("cargo fmt --check && cargo build; cargo nextest run"),
            [Lint, Build, Tests]
        );
        assert_eq!(
            kinds("CI=1 timeout 60 npx vitest run src/a.test.ts"),
            [Tests]
        );
        assert_eq!(kinds("pnpm --filter web run lint"), [Lint]);
        assert_eq!(kinds("npm run test:unit"), [Tests]);
        assert_eq!(kinds("yarn tsc --noEmit"), [Lint]);
        assert_eq!(kinds("python3 -m pytest -q"), [Tests]);
        assert_eq!(kinds("uv run ruff check ."), [Lint]);
        assert_eq!(kinds("swift build 2>&1 | tail -3"), [Build]);
        assert_eq!(kinds("./gradlew :app:assembleDebug test"), [Build]);
        assert_eq!(kinds("xcodebuild -scheme App test"), [Tests]);
        assert_eq!(kinds("php artisan test"), [Tests]);
        assert_eq!(kinds("for p in a b; do cargo test -p $p; done"), [Tests]);
    }

    #[test]
    fn leaves_the_rest_alone() {
        for command in [
            "ls -la",
            "cargo fmt --all",
            "cargo run -- test",
            "npm install jest",
            "npm run dev",
            "npm run lint:fix",
            "xcodebuild -checkFirstLaunchStatus",
            "cargo test --help",
            "grep -rn \"cargo test\" docs",
            "git commit -m \"cargo test && npm test\"",
            "echo 'npm test' # npm test",
            "cat <<'EOF' > run.sh\ncargo test\nEOF",
            "",
        ] {
            assert_eq!(kinds(command), [], "{command}");
        }
    }

    #[test]
    fn trusts_the_exit_code_only_when_it_is_the_checks() {
        assert_eq!(results("cargo test", Some(0), ""), [Passed]);
        assert_eq!(
            results("cd a && cargo test && echo ok", Some(0), ""),
            [Passed]
        );
        assert_eq!(results("cargo test", Some(101), ""), [Failed]);
        assert_eq!(results("cargo test 2>&1", Some(0), ""), [Passed]);
        // The code is another command's.
        for command in [
            "cargo test | tail -5",
            "cargo test; echo done",
            "cargo test || true",
            "cargo test\nls",
            "cargo test &",
            "if cargo test; then echo ok; fi",
            "for p in a b; do cargo test -p $p; done",
        ] {
            assert_eq!(results(command, Some(0), ""), [Unknown], "{command}");
        }
        // What failed may be the deployment.
        assert_eq!(results("cargo test && ./deploy.sh", Some(1), ""), [Unknown]);
        assert_eq!(results("cargo test && ./deploy.sh", Some(0), ""), [Passed]);
        assert_eq!(results("ls; cargo test", Some(1), ""), [Failed]);
        // No code: left running, interrupted.
        assert_eq!(results("cargo test", None, ""), [Unknown]);
    }

    #[test]
    fn strict_scripts_let_the_code_through() {
        let script = "set -euo pipefail\ncargo clippy\ncargo test | tail -5";
        assert_eq!(results(script, Some(0), ""), [Passed, Passed]);
        assert_eq!(
            results("set -o pipefail; cargo test | tail -5", Some(0), ""),
            [Passed]
        );
    }

    #[test]
    fn reads_the_code_printed_on_purpose() {
        let command = "cargo test > log 2>&1; echo \"exit=$?\"; tail -3 log";
        assert_eq!(results(command, Some(0), "exit=0\nx"), [Passed]);
        assert_eq!(results(command, Some(0), "exit=101\nx"), [Failed]);
        assert_eq!(results(command, Some(0), "x"), [Unknown]);
        let both = "cargo clippy; echo $?; cargo test; echo $?";
        assert_eq!(results(both, Some(0), "0\n101"), [Passed, Failed]);
        // `$?` after a pipe is the last command's.
        assert_eq!(
            results("cargo test | tail -1; echo $?", Some(0), "x\n0"),
            [Unknown]
        );
        assert_eq!(
            results(
                "cargo test | tail -1; echo ${PIPESTATUS[0]}",
                Some(0),
                "x\n1"
            ),
            [Failed]
        );
    }

    #[test]
    fn reads_the_tools_own_words() {
        let ok = "test result: ok. 252 passed; 0 failed; 8 ignored";
        let failed = "test result: FAILED. 250 passed; 3 failed; 8 ignored";
        let piped = "cargo test 2>&1 | tail -20";
        assert_eq!(results(piped, Some(0), ok), [Passed]);
        assert_eq!(results(piped, Some(0), failed), [Failed]);
        assert_eq!(
            results(piped, Some(0), &format!("{ok}\n{failed}\n{ok}")),
            [Failed]
        );
        let vitest = "npx vitest run | tail -5";
        assert_eq!(results(vitest, Some(0), " Tests  12 passed (12)"), [Passed]);
        assert_eq!(
            results(vitest, Some(0), " Tests  1 failed | 12 passed (13)"),
            [Failed]
        );
        assert_eq!(
            results("pytest -q | tail -1", Some(0), "== 3 passed in 0.12s =="),
            [Passed]
        );
        assert_eq!(
            results(
                "swift test | tail",
                Some(0),
                "Executed 12 tests, with 0 failures (0 unexpected)"
            ),
            [Passed]
        );
        assert_eq!(
            results(
                "go test ./... | tail",
                Some(0),
                "ok  \tapp/a\t0.1s\nFAIL\tapp/b\t0.2s"
            ),
            [Failed]
        );
        assert_eq!(
            results(
                "npx tsc --noEmit | head -5",
                Some(0),
                "a.ts(1,2): error TS2345: no"
            ),
            [Failed]
        );
        assert_eq!(
            results(
                "npx eslint . | tail -3",
                Some(0),
                "✖ 3 problems (0 errors, 3 warnings)"
            ),
            [Passed]
        );
        assert_eq!(results(piped, Some(0), "passed 41 failed 0"), [Passed]);
        assert_eq!(
            results(
                "dotnet test | tail -1",
                Some(0),
                "Failed: 2, Passed: 40, Skipped: 0"
            ),
            [Failed]
        );
        // Another command's error.
        assert_eq!(
            results(
                "swift build | tail -3; find .build",
                Some(0),
                "find: error: .build: no"
            ),
            [Unknown]
        );
        assert_eq!(
            results(
                "git status; pnpm typecheck | tail -3",
                Some(0),
                "a.ts(1,2): error TS1: no"
            ),
            [Failed]
        );
        // A test that speaks of errors did not fail for that.
        assert_eq!(
            results(
                piped,
                Some(0),
                &format!("error: bad input, as expected\n{ok}")
            ),
            [Passed]
        );
    }

    #[test]
    fn a_filtered_output_proves_no_success() {
        let ok = "test result: ok. 252 passed; 0 failed";
        for command in [
            "cargo test | grep 'test result: ok'",
            "cargo test | grep ' passed'",
            "cargo test | grep -v FAILED",
            "cargo test | head -1",
            "cargo test | awk '/ok/'",
            "cargo test -p a | tail -1; cargo test -p b | tail -1",
        ] {
            assert!(
                results(command, Some(0), ok).iter().all(|r| *r == Unknown),
                "{command}"
            );
        }
        for command in [
            "cargo test | grep 'test result'",
            "cargo test | grep -E '^test result|FAILED|panicked' | head -20",
            "cargo test | tee log",
        ] {
            assert_eq!(results(command, Some(0), ok), [Passed], "{command}");
        }
    }

    #[test]
    fn tests_that_did_not_run_did_not_pass() {
        let none = "test result: ok. 0 passed; 0 failed; 0 ignored; 252 filtered out";
        assert_eq!(results("cargo test typo", Some(0), none), [Unknown]);
        let one = format!("{none}\ntest result: ok. 1 passed; 0 failed; 251 filtered out");
        assert_eq!(results("cargo test name", Some(0), &one), [Passed]);
    }

    #[test]
    fn tells_which_check_of_a_chain_failed() {
        let command = "cargo fmt --check && cargo clippy && cargo test";
        let out = "Finished `dev` profile\ntest result: FAILED. 2 passed; 1 failed";
        let found = results(command, Some(101), out);
        assert_eq!(found[2], Failed);
        assert_eq!(found[0], Passed);
        // Nothing tells which: no guess.
        assert_eq!(
            results("cargo clippy && cargo test", Some(1), ""),
            [Unknown, Unknown]
        );
    }

    #[test]
    fn one_tools_error_is_not_anothers() {
        let command = "npx eslint src | tail -3; npx tsc --noEmit | tail -3; npm test | tail -3";
        let eslint = "✖ 3 problems (3 errors, 0 warnings)";
        let tsc = "src/a.ts(1,2): error TS2345: no";
        let tests = "Tests  12 passed (12)";
        assert_eq!(
            results(command, Some(0), &format!("{eslint}\n{tests}")),
            [Failed, Unknown, Passed]
        );
        assert_eq!(
            results(
                command,
                Some(0),
                &format!("{tsc}\nTests  1 failed | 2 passed")
            ),
            [Unknown, Failed, Failed]
        );
        // Nothing says whose it is.
        assert_eq!(
            results(
                "npx prettier --check . ; cargo clippy",
                Some(0),
                "error: no"
            ),
            [Unknown, Unknown]
        );
    }

    #[test]
    fn says_why_a_result_is_unknown() {
        let doubt = |command: &str, exit_code: Option<i32>, output: &str| {
            let outcome = Outcome {
                exit_code,
                output: output.into(),
                hidden_failure: false,
            };
            read(command).unwrap().verdicts(&outcome)[0].doubt
        };
        assert_eq!(doubt("cargo test", None, ""), Some(Doubt::NotEnded));
        assert_eq!(
            doubt("npx tsc --noEmit | tail -3", Some(0), ""),
            Some(Doubt::NoErrorShown)
        );
        assert_eq!(
            doubt("cargo test > log; tail log", Some(0), "ok"),
            Some(Doubt::Hidden)
        );
        assert_eq!(
            doubt(
                "cargo test typo",
                Some(0),
                "test result: ok. 0 passed; 0 failed"
            ),
            Some(Doubt::NoTestRan)
        );
        assert_eq!(doubt("cargo test", Some(0), ""), None);
        assert_eq!(doubt("cargo test", Some(1), ""), None);
    }

    #[test]
    fn the_agents_own_flag_counts() {
        let outcome = Outcome {
            exit_code: Some(0),
            output: String::new(),
            hidden_failure: true,
        };
        let line = read("cargo test | grep panicked").unwrap();
        assert_eq!(line.verdicts(&outcome)[0].result, Failed);
    }

    #[test]
    fn keeps_the_command_and_the_line_that_proves_it() {
        let line = read("cd web && cargo test --workspace 2>&1 | tail -4").unwrap();
        let check = &line.checks[0];
        assert_eq!(check.text, "cargo test --workspace");
        assert_eq!(check.tool, "cargo test");
        assert_eq!(check.folder.as_deref(), Some("web"));
        assert!(check.whole);
        let whole = |command: &str| read(command).unwrap().checks[0].whole;
        for command in [
            "cargo clippy --all-targets -- -D warnings",
            "cargo test --features x -- --test-threads 1",
            "npm test",
            "npx eslint . --max-warnings 0",
            "go test ./...",
        ] {
            assert!(whole(command), "{command}");
        }
        for command in [
            "cargo test -p core",
            "cargo test links",
            "cargo test -- --ignored",
            "npm test -- src/a.test.ts",
            "pytest tests/test_a.py",
            "npx vitest run src/a.test.ts",
        ] {
            assert!(!whole(command), "{command}");
        }
        let verdicts = line.verdicts(&Outcome {
            exit_code: Some(0),
            output: "test result: ok. 2 passed; 0 failed\n\ntest result: ok. 12 passed; 0 failed\ntest result: ok. 0 passed; 0 failed".into(),
            hidden_failure: false,
        });
        assert_eq!(verdicts[0].result, Passed);
        assert_eq!(
            verdicts[0].proof.as_deref(),
            Some("test result: ok. 12 passed; 0 failed")
        );
    }
}
