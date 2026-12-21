//! « À relire » : what a finished task hands over for review. What the user asked, what the
//! agent says it did and left, the checks it ran with their real result, and the files it
//! changed with their lines.
//!
//! Nothing here knows which agent worked: a reader of its history (`transcript::work` for Claude
//! Code) turns it into [`WorkEvent`]s, [`Work`] keeps them by request, and [`Work::sheet`] lays
//! out the review. When a session is « À relire » and when it stops being so: [`crate::review`].

use crate::chat_tools::changes::is_temporary;
use crate::checks::{self, CheckKind, CheckLine, CheckResult, Doubt, Outcome};
use crate::conversation::short_path;
use crate::isolation::publish::{self, CopyChanges, ProposedText};
use crate::reply_suggestion::{ClosingLines, closing_lines};
use crate::util::truncate;
use std::path::Path;

/// Longest request and report shown.
const REQUEST_CHARS: usize = 8_000;
const REPORT_CHARS: usize = 20_000;
/// Lines of a file's changes shown; the rest is counted.
const FILE_DIFF_LINES: usize = 3_000;
/// In a message made from comments: a line of code, and the request it is about.
const QUOTED_LINE_CHARS: usize = 120;
const QUOTED_REQUEST_CHARS: usize = 300;

// MARK: - What the agent's history tells

/// One step of the work, in the order it happened.
#[derive(Debug, Clone, PartialEq)]
pub enum WorkEvent {
    /// The user asked for something: a new piece of work starts.
    Request { text: String },
    /// The user added something while the agent worked: same piece of work.
    Addition { text: String },
    /// The agent wrote to the user.
    Said { text: String },
    /// The agent changed a file.
    Changed(FileChange),
    /// The agent ran a command. `id`: what [`WorkEvent::Ended`] names when it was left running.
    Ran {
        id: String,
        command: String,
        outcome: Outcome,
        at: i64,
    },
    /// A command left running came to its end.
    Ended { id: String, exit_code: Option<i32> },
    /// The agent handed part of the work to another one, whose changes are not in its history.
    Delegated,
}

/// A change of one file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileChange {
    /// The full path.
    pub path: String,
    /// The file did not exist before.
    pub created: bool,
    /// The file is gone.
    pub deleted: bool,
    /// Its lines, as [`crate::conversation::ChatMessage::diff`] has them: `+`, `-` or ` ` then
    /// the text, each hunk under its `@@ -a,b +c,d @@` header. Empty when the history does not
    /// hold them.
    pub lines: Vec<String>,
}

// MARK: - The work

/// The work of a conversation, request by request.
#[derive(Debug, Clone, Default)]
pub struct Work {
    tasks: Vec<Task>,
    /// Steps taken: what came before what.
    steps: u64,
    /// The last request was Mirador's « Demander à l'agent » ([`publish::text_request`]): what
    /// is said next answers it, and is no part of the work.
    asked_text: bool,
    proposed: Option<ProposedText>,
}

/// What followed one request.
#[derive(Debug, Clone, Default)]
struct Task {
    request: String,
    report: Option<String>,
    changes: Vec<(u64, FileChange)>,
    runs: Vec<Run>,
    delegated: bool,
}

/// A command line holding checks.
#[derive(Debug, Clone)]
struct Run {
    step: u64,
    id: String,
    line: CheckLine,
    verdicts: Vec<checks::Verdict>,
    at: i64,
}

/// How much of a conversation a review covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReviewScope {
    /// What followed the user's last request.
    LastRequest,
    /// Everything since the conversation started.
    Conversation,
    /// The conversation, with the changes as git has them in the session's isolated copy
    /// ([`ReviewSheet::with_copy`]).
    Copy,
}

impl Work {
    pub fn take(&mut self, event: WorkEvent) {
        self.steps += 1;
        let step = self.steps;
        match event {
            WorkEvent::Request { text } => {
                self.asked_text = publish::is_text_request(&text);
                self.proposed = None;
                if !self.asked_text {
                    self.tasks.push(Task {
                        request: truncate(text.trim(), REQUEST_CHARS),
                        ..Task::default()
                    });
                }
            }
            WorkEvent::Addition { text } => {
                let task = self.task();
                let request = if task.request.is_empty() {
                    text.trim().to_string()
                } else {
                    format!("{}\n\n{}", task.request, text.trim())
                };
                task.request = truncate(&request, REQUEST_CHARS);
            }
            WorkEvent::Said { text } if self.asked_text => {
                self.proposed = publish::proposed_text(&text).or(self.proposed.take());
            }
            WorkEvent::Said { text } => {
                self.task().report = Some(truncate(text.trim(), REPORT_CHARS));
            }
            WorkEvent::Changed(change) => {
                if !is_temporary(&change.path) {
                    self.task().changes.push((step, change));
                }
            }
            WorkEvent::Ran {
                id,
                command,
                outcome,
                at,
            } => {
                if let Some(line) = checks::read(&command) {
                    let verdicts = line.verdicts(&outcome);
                    self.task().runs.push(Run {
                        step,
                        id,
                        line,
                        verdicts,
                        at,
                    });
                }
            }
            WorkEvent::Ended { id, exit_code } => {
                let run = self
                    .tasks
                    .iter_mut()
                    .rev()
                    .flat_map(|t| t.runs.iter_mut().rev())
                    .find(|run| run.id == id);
                if let Some(run) = run {
                    run.verdicts = run.line.verdicts(&Outcome {
                        exit_code,
                        ..Outcome::default()
                    });
                }
            }
            WorkEvent::Delegated => self.task().delegated = true,
        }
    }

    /// The current piece of work; one without a request when the history starts in the middle.
    fn task(&mut self) -> &mut Task {
        if self.tasks.is_empty() {
            self.tasks.push(Task::default());
        }
        let last = self.tasks.len() - 1;
        &mut self.tasks[last]
    }

    /// The review of the work. `folder`: where the session works, to name its files.
    pub fn sheet(&self, scope: ReviewScope, folder: Option<&Path>) -> ReviewSheet {
        let tasks = match scope {
            ReviewScope::LastRequest => &self.tasks[self.tasks.len().saturating_sub(1)..],
            ReviewScope::Conversation | ReviewScope::Copy => &self.tasks[..],
        };
        let Some(last) = tasks.last() else {
            return ReviewSheet::default();
        };
        let request = text_of(&last.request);
        let files = files(tasks.iter().flat_map(|t| &t.changes), folder);
        ReviewSheet {
            first_request: self
                .tasks
                .first()
                .and_then(|t| text_of(&t.request))
                .filter(|first| Some(first) != request.as_ref()),
            request,
            closing: last
                .report
                .as_deref()
                .and_then(closing_lines)
                .unwrap_or_default(),
            report: last.report.clone(),
            added: files.iter().map(|f| f.added).sum(),
            removed: files.iter().map(|f| f.removed).sum(),
            checks: checks_of(tasks, folder),
            delegated: tasks.iter().any(|t| t.delegated),
            files_in_conversation: distinct_files(&self.tasks),
            files,
            complete: true,
            more_files: 0,
            copy_unread: None,
            proposed: self.proposed.clone(),
        }
    }
}

fn text_of(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

fn distinct_files(tasks: &[Task]) -> u32 {
    let mut paths: Vec<&str> = tasks
        .iter()
        .flat_map(|t| &t.changes)
        .map(|(_, c)| c.path.as_str())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths.len() as u32
}

// MARK: - The sheet

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReviewSheet {
    /// The last request, with what the user added while the agent worked.
    pub request: Option<String>,
    /// The request that started the conversation, when it is another one.
    pub first_request: Option<String>,
    /// The agent's last message (Markdown).
    pub report: Option<String>,
    /// Its closing lines, when it wrote them: what it did, what is left.
    pub closing: ClosingLines,
    /// What failed first, then what nothing proves, then what passed.
    pub checks: Vec<ReviewedCheck>,
    /// The latest changed first.
    pub files: Vec<ReviewedFile>,
    pub added: u32,
    pub removed: u32,
    /// Files changed since the conversation started, whatever the scope.
    pub files_in_conversation: u32,
    /// Part of the work was handed to other agents: their changes are not in `files`.
    pub delegated: bool,
    /// `false` when the history was too long to be read from its start.
    pub complete: bool,
    /// Files changed in the copy that are not in `files`: too many.
    pub more_files: usize,
    /// Why git could not read the copy: `files` are the conversation's.
    pub copy_unread: Option<String>,
    /// The text the agent proposed to publish the work, when the last request asked for it.
    pub proposed: Option<ProposedText>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReviewedFile {
    /// Relative to the session's folder, else `~/…`.
    pub name: String,
    pub path: String,
    pub created: bool,
    pub deleted: bool,
    /// « Créé », « Modifié 3 fois », « Supprimé ».
    pub label: String,
    /// Change after change: a line changed twice counts twice, except in a file created here,
    /// shown as it ended.
    pub added: u32,
    pub removed: u32,
    pub lines: Vec<String>,
    /// The history does not hold the lines of one of its changes.
    pub partial: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReviewedCheck {
    pub kind: CheckKind,
    /// `cargo test --workspace`.
    pub command: String,
    /// Where it ran when the command line went there first (`cd web`).
    pub folder: Option<String>,
    pub result: CheckResult,
    /// The line of its output that shows it.
    pub proof: Option<String>,
    /// Why the result is unknown.
    pub doubt: Option<Doubt>,
    /// How many times it ran.
    pub runs: u32,
    /// Files changed after its last run, documents left out.
    pub changed_since: u32,
    /// The same tool ran again after files changed, on as much or more: this run tells how
    /// things were, not how they are.
    pub outdated: bool,
    /// Milliseconds; 0 when the history does not tell.
    pub at: i64,
}

// MARK: - Words

impl CheckKind {
    pub fn label(self) -> &'static str {
        match self {
            CheckKind::Tests => tr!("Tests"),
            CheckKind::Build => tr!("Compilation"),
            CheckKind::Lint => tr!("Analyse du code"),
        }
    }
}

impl CheckResult {
    pub fn label(self) -> &'static str {
        match self {
            CheckResult::Passed => tr!("Réussi"),
            CheckResult::Failed => tr!("Échec"),
            CheckResult::Unknown => tr!("Résultat inconnu"),
        }
    }
}

impl Doubt {
    pub fn label(self) -> &'static str {
        match self {
            Doubt::NotEnded => tr!("Interrompu ou encore en cours"),
            Doubt::NoTestRan => tr!("Aucun test exécuté"),
            Doubt::NoErrorShown => tr!("Aucune erreur affichée, code de sortie non visible"),
            Doubt::Hidden => tr!("Sortie et code de sortie masqués par la commande"),
        }
    }
}

impl ReviewedCheck {
    /// What to know about the result: why it is unknown, what changed since, how many runs.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        notes.extend(self.doubt.map(|d| d.label().to_string()));
        if self.changed_since > 0 {
            notes.push(trn!(
                self.changed_since,
                "{0} fichier modifié depuis",
                "{0} fichiers modifiés depuis"
            ));
        }
        if self.runs > 1 {
            notes.push(trn!(self.runs, "{0} exécution", "{0} exécutions"));
        }
        notes
    }
}

impl ReviewSheet {
    /// The sheet with the changes git has in the session's copy, whoever made them, in place of
    /// those of the conversation.
    pub fn with_copy(mut self, changes: CopyChanges) -> Self {
        self.added = changes.files.iter().map(|f| f.added).sum();
        self.removed = changes.files.iter().map(|f| f.removed).sum();
        self.files_in_conversation = 0;
        self.delegated = false;
        self.more_files = changes.more;
        self.files = changes.files;
        self
    }

    /// « 12 fichiers modifiés ».
    pub fn files_label(&self) -> String {
        match self.files.len() {
            0 => tr!("Aucun fichier modifié").to_string(),
            n => trn!(n, "{0} fichier modifié", "{0} fichiers modifiés"),
        }
    }

    /// What the sheet does not show, in sentences.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        let earlier = (self.files_in_conversation as usize).saturating_sub(self.files.len());
        if earlier > 0 {
            notes.push(trn!(
                earlier,
                "{0} autre fichier modifié plus tôt dans la conversation.",
                "{0} autres fichiers modifiés plus tôt dans la conversation."
            ));
        }
        if let Some(reason) = &self.copy_unread {
            notes.push(tr!(
                "Les fichiers de la copie n’ont pas pu être lus ; ceux de la conversation sont montrés. {0}",
                reason
            ));
        }
        if self.more_files > 0 {
            notes.push(trn!(
                self.more_files,
                "{0} autre fichier modifié dans la copie n’est pas montré.",
                "{0} autres fichiers modifiés dans la copie ne sont pas montrés."
            ));
        }
        if self.delegated {
            notes.push(
                tr!("Une partie du travail a été confiée à d’autres agents : leurs modifications ne figurent pas ici.")
                    .to_string(),
            );
        }
        if !self.complete {
            notes.push(
                tr!("Conversation très longue : seule sa dernière partie a été lue.").to_string(),
            );
        }
        notes
    }

    /// The worst result among the checks that still hold.
    pub fn overall(&self) -> Option<CheckResult> {
        self.checks.iter().find(|c| !c.outdated).map(|c| c.result)
    }
}

/// The changes by file, the latest changed first.
fn files<'a>(
    changes: impl Iterator<Item = &'a (u64, FileChange)>,
    folder: Option<&Path>,
) -> Vec<ReviewedFile> {
    struct Building {
        path: String,
        created: bool,
        deleted: bool,
        partial: bool,
        changes: u32,
        lines: Vec<String>,
    }
    let mut files: Vec<Building> = Vec::new();
    for (_, change) in changes {
        let mut file = match files.iter().position(|f| f.path == change.path) {
            Some(index) => files.remove(index),
            None => Building {
                path: change.path.clone(),
                created: change.created,
                deleted: false,
                partial: false,
                changes: 0,
                lines: Vec::new(),
            },
        };
        file.changes += 1;
        file.deleted = change.deleted;
        file.partial |= change.lines.is_empty();
        // A file made here is read as it ended, not as it was first written then corrected.
        let merged = (file.created && file.changes > 1 && !file.partial)
            .then(|| apply_to_created(&file.lines, &change.lines))
            .flatten();
        match merged {
            Some(lines) => file.lines = lines,
            None => file.lines.extend(change.lines.iter().cloned()),
        }
        files.push(file);
    }
    files
        .into_iter()
        .rev()
        // Made then removed: nothing is left to review.
        .filter(|f| !(f.created && f.deleted))
        .map(|f| {
            let count = |mark: char| f.lines.iter().filter(|l| l.starts_with(mark)).count() as u32;
            let (added, removed) = (count('+'), count('-'));
            ReviewedFile {
                name: short_path(&f.path, folder),
                label: file_label(f.created, f.deleted, f.changes),
                path: f.path,
                created: f.created,
                deleted: f.deleted,
                added,
                removed,
                lines: cut(f.lines),
                partial: f.partial,
            }
        })
        .collect()
}

fn file_label(created: bool, deleted: bool, changes: u32) -> String {
    match (created, deleted, changes) {
        (_, true, _) => tr!("Supprimé").to_string(),
        (true, ..) => tr!("Créé").to_string(),
        (_, _, 1) => tr!("Modifié").to_string(),
        (.., changes) => tr!("Modifié {0} fois", changes),
    }
}

/// A created file's lines (a header, then `+` lines) with a later change applied; `None` when
/// the change does not fit them (the file was also changed some other way).
fn apply_to_created(created: &[String], change: &[String]) -> Option<Vec<String>> {
    let mut content: Vec<&str> = created
        .iter()
        .filter(|l| !l.starts_with("@@"))
        .map(|l| l.strip_prefix('+'))
        .collect::<Option<_>>()?;
    // Where the next hunk applies, as the lines before it were added and removed: hunks are
    // numbered in the new file.
    let mut at: Option<usize> = None;
    for line in change {
        if line.starts_with("@@") {
            let (_, new) = crate::conversation::hunk_starts(line)?;
            at = Some((new as usize).saturating_sub(1));
            continue;
        }
        let index = at?;
        let (mark, text) = (line.chars().next()?, line.get(1..)?);
        match mark {
            '+' => {
                if index > content.len() {
                    return None;
                }
                content.insert(index, text);
                at = Some(index + 1);
            }
            '-' if content.get(index) == Some(&text) => {
                content.remove(index);
            }
            ' ' if content.get(index) == Some(&text) => at = Some(index + 1),
            // « \ No newline at end of file ».
            '\\' => {}
            _ => return None,
        }
    }
    let mut lines = vec![format!("@@ -0,0 +1,{} @@", content.len())];
    lines.extend(content.iter().map(|l| format!("+{l}")));
    Some(lines)
}

fn cut(mut lines: Vec<String>) -> Vec<String> {
    if lines.len() > FILE_DIFF_LINES {
        let more = lines.len() - FILE_DIFF_LINES;
        lines.truncate(FILE_DIFF_LINES);
        lines.push(format!(
            "@@ … {}",
            trn!(more, "{0} ligne de plus", "{0} lignes de plus")
        ));
    }
    lines
}

/// The last run of each check. One on a part is forgotten once the whole passed.
fn checks_of(tasks: &[Task], folder: Option<&Path>) -> Vec<ReviewedCheck> {
    struct Entry<'a> {
        check: &'a checks::CheckCommand,
        /// Relative to the session's folder; `None` for that folder itself.
        folder: Option<String>,
        verdict: &'a checks::Verdict,
        step: u64,
        at: i64,
        runs: u32,
    }
    let mut entries: Vec<Entry> = Vec::new();
    for run in tasks.iter().flat_map(|t| &t.runs) {
        for (check, verdict) in run.line.checks.iter().zip(&run.verdicts) {
            let place = place_of(check.folder.as_deref(), folder);
            let mut runs = 1;
            entries.retain(|e| {
                let same_place = e.check.tool == check.tool && e.folder == place;
                let again = same_place && e.check.text == check.text;
                if again {
                    runs += e.runs;
                }
                let covered = same_place && check.whole && verdict.result == CheckResult::Passed;
                !again && !covered
            });
            entries.push(Entry {
                check,
                folder: place,
                verdict,
                step: run.step,
                at: run.at,
                runs,
            });
        }
    }
    // The files changed, documents left out, with when.
    let changes: Vec<(u64, &str)> = tasks
        .iter()
        .flat_map(|t| &t.changes)
        .filter(|(_, change)| !is_document(&change.path))
        .map(|(step, change)| (*step, change.path.as_str()))
        .collect();
    let mut checks: Vec<ReviewedCheck> = (0..entries.len())
        .rev()
        .map(|i| {
            let e = &entries[i];
            let mut since: Vec<&str> = changes
                .iter()
                .filter(|(step, _)| *step > e.step)
                .map(|(_, path)| *path)
                .collect();
            since.sort_unstable();
            since.dedup();
            let outdated = entries[i + 1..].iter().any(|later| {
                later.check.tool == e.check.tool
                    && (later.check.whole && later.folder == e.folder || !e.check.whole)
                    && changes
                        .iter()
                        .any(|(step, _)| (e.step..later.step).contains(step))
            });
            ReviewedCheck {
                kind: e.check.kind,
                command: e.check.text.clone(),
                folder: e.folder.clone(),
                result: e.verdict.result,
                proof: e.verdict.proof.clone(),
                doubt: e.verdict.doubt,
                runs: e.runs,
                changed_since: since.len() as u32,
                outdated,
                at: e.at,
            }
        })
        .collect();
    // Stable: the latest first within each result, what is out of date last.
    checks.sort_by_key(|c| {
        let rank = match c.result {
            CheckResult::Failed => 0,
            CheckResult::Unknown => 1,
            CheckResult::Passed => 2,
        };
        (c.outdated, rank)
    });
    checks
}

/// Where a check ran, as the user reads it: relative to the session's folder, `None` there.
fn place_of(went: Option<&str>, folder: Option<&Path>) -> Option<String> {
    let went = went?.trim_end_matches('/');
    let inside = folder.and_then(|f| Path::new(went).strip_prefix(f).ok());
    let place = match inside {
        Some(inside) => inside.to_string_lossy().into_owned(),
        None if Path::new(went).is_absolute() => crate::present::tilde(went),
        None => went.to_string(),
    };
    (!place.is_empty() && place != ".").then_some(place)
}

/// Notes and documents: changing them after the tests does not make the tests out of date.
fn is_document(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["md", "mdx", "txt", "rst", "adoc"].contains(&e.to_lowercase().as_str()))
}

// MARK: - Comments

/// What the user noted on a file, or on one of its lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReviewComment {
    /// As the sheet names it.
    pub file: String,
    pub line: Option<u64>,
    /// The line's text.
    pub code: Option<String>,
    pub text: String,
}

/// The comments as one message for the conversation, for the user to read again and send.
/// `request`: what the work was about, when the message goes to a new conversation.
pub fn comments_message(comments: &[ReviewComment], request: Option<&str>) -> String {
    let mut message = match request.map(str::trim).filter(|r| !r.is_empty()) {
        Some(request) => format!(
            "{}\n\n{}",
            tr!(
                "Retours de relecture sur cette demande : « {0} »",
                truncate(
                    &request.split_whitespace().collect::<Vec<_>>().join(" "),
                    QUOTED_REQUEST_CHARS
                )
            ),
            tr!("À corriger ou à préciser :")
        ),
        None => tr!("Retours de relecture :").to_string(),
    };
    message.push('\n');
    for comment in comments.iter().filter(|c| !c.text.trim().is_empty()) {
        let place = match comment.line {
            Some(line) => tr!("`{0}`, ligne {1}", comment.file, line),
            None => format!("`{}`", comment.file),
        };
        let code = comment
            .code
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(|code| format!(" ({})", quoted(&truncate(code, QUOTED_LINE_CHARS))))
            .unwrap_or_default();
        let text = comment.text.trim().replace('\n', "\n  ");
        message.push_str(&format!("\n- {place}{code}\n  {text}"));
    }
    message
}

/// A line of code in Markdown, whatever backticks it holds.
fn quoted(code: &str) -> String {
    if code.contains('`') {
        format!("`` {code} ``")
    } else {
        format!("`{code}`")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn request(text: &str) -> WorkEvent {
        WorkEvent::Request { text: text.into() }
    }

    fn said(text: &str) -> WorkEvent {
        WorkEvent::Said { text: text.into() }
    }

    fn edit(path: &str, diff: &str) -> WorkEvent {
        WorkEvent::Changed(FileChange {
            path: path.into(),
            lines: lines(diff),
            ..FileChange::default()
        })
    }

    fn create(path: &str, diff: &str) -> WorkEvent {
        WorkEvent::Changed(FileChange {
            path: path.into(),
            created: true,
            lines: lines(diff),
            ..FileChange::default()
        })
    }

    fn ran(command: &str, exit_code: i32, output: &str) -> WorkEvent {
        WorkEvent::Ran {
            id: command.into(),
            command: command.into(),
            outcome: Outcome {
                exit_code: Some(exit_code),
                output: output.into(),
                hidden_failure: false,
            },
            at: 5,
        }
    }

    fn work(events: Vec<WorkEvent>) -> Work {
        let mut work = Work::default();
        events.into_iter().for_each(|e| work.take(e));
        work
    }

    fn folder() -> Option<&'static Path> {
        Some(Path::new("/w/app"))
    }

    const SMALL_EDIT: &str = "@@ -1,2 +1,2 @@\n a\n-b\n+c";

    #[test]
    fn asking_for_the_text_to_publish_is_no_part_of_the_work() {
        let mut work = Work::default();
        for event in [
            request("Ajoute l'export"),
            edit("/w/a.rs", "+a"),
            said("Fait."),
            request(&publish::text_request("main")),
            said("Je regarde les derniers commits."),
            said("<commit>Ajoute l'export</commit><pull-request-title>Export</pull-request-title>"),
        ] {
            work.take(event);
        }
        let sheet = work.sheet(ReviewScope::LastRequest, None);
        assert_eq!(sheet.request.as_deref(), Some("Ajoute l'export"));
        assert_eq!(sheet.report.as_deref(), Some("Fait."));
        assert_eq!(sheet.files.len(), 1);
        assert_eq!(sheet.proposed.unwrap().title, "Export");

        // The work goes on: the text was about what came before.
        work.take(request("Ajoute aussi les tests"));
        let sheet = work.sheet(ReviewScope::LastRequest, None);
        assert_eq!((sheet.proposed, sheet.files.len()), (None, 0));
    }

    #[test]
    fn a_copy_s_changes_take_the_place_of_the_conversation_s() {
        let mut work = Work::default();
        for event in [
            request("Génère"),
            edit("/w/a.rs", "+a"),
            WorkEvent::Delegated,
        ] {
            work.take(event);
        }
        let generated = ReviewedFile {
            name: "généré.rs".into(),
            path: "/w/généré.rs".into(),
            created: true,
            deleted: false,
            label: String::new(),
            added: 12,
            removed: 3,
            lines: Vec::new(),
            partial: false,
        };
        let sheet = work.sheet(ReviewScope::Copy, None).with_copy(CopyChanges {
            files: vec![generated],
            more: 2,
        });
        assert_eq!((sheet.files.len(), sheet.added, sheet.removed), (1, 12, 3));
        assert_eq!(sheet.notes().len(), 1);
        assert_eq!(sheet.request.as_deref(), Some("Génère"));
    }

    #[test]
    fn gathers_the_last_request_and_the_first_one() {
        let work = work(vec![
            request("Ajoute l'export"),
            edit("/w/app/src/a.rs", SMALL_EDIT),
            said("Fait — L'export.\nÀ valider — Le nom.\nSuite — Les filtres."),
            request("Oui vas-y"),
            said("Je commence."),
            WorkEvent::Addition {
                text: "et en CSV".into(),
            },
            edit("/w/app/src/b.rs", SMALL_EDIT),
            said("C'est fait.\n\nFait — Les filtres.\nÀ valider — Le tri."),
        ]);
        let sheet = work.sheet(ReviewScope::LastRequest, folder());
        assert_eq!(sheet.request.as_deref(), Some("Oui vas-y\n\net en CSV"));
        assert_eq!(sheet.first_request.as_deref(), Some("Ajoute l'export"));
        assert_eq!(sheet.closing.done.as_deref(), Some("Les filtres."));
        assert_eq!(sheet.closing.to_check.as_deref(), Some("Le tri."));
        assert_eq!(sheet.closing.next, None);
        assert_eq!(sheet.files.len(), 1);
        assert_eq!(sheet.files[0].name, "src/b.rs");
        assert_eq!(sheet.files_in_conversation, 2);
        let whole = work.sheet(ReviewScope::Conversation, folder());
        let names: Vec<&str> = whole.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["src/b.rs", "src/a.rs"]);
        assert_eq!((whole.added, whole.removed), (2, 2));
    }

    #[test]
    fn a_single_request_is_not_said_twice() {
        let sheet = work(vec![request("Une chose"), said("Voilà.")])
            .sheet(ReviewScope::LastRequest, folder());
        assert_eq!(sheet.request.as_deref(), Some("Une chose"));
        assert_eq!(sheet.first_request, None);
        assert_eq!(sheet.report.as_deref(), Some("Voilà."));
        assert_eq!(sheet.closing, ClosingLines::default());
        assert_eq!(
            Work::default().sheet(ReviewScope::LastRequest, None),
            ReviewSheet::default()
        );
    }

    #[test]
    fn groups_the_changes_by_file() {
        let sheet = work(vec![
            request("x"),
            edit("/w/app/a.rs", SMALL_EDIT),
            edit("/w/app/b.rs", SMALL_EDIT),
            edit("/w/app/a.rs", "@@ -9,1 +9,2 @@\n z\n+y"),
            edit("/private/tmp/notes.py", SMALL_EDIT),
            WorkEvent::Changed(FileChange {
                path: "/w/app/big.lock".into(),
                ..FileChange::default()
            }),
        ])
        .sheet(ReviewScope::LastRequest, folder());
        let names: Vec<&str> = sheet.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["big.lock", "a.rs", "b.rs"]);
        assert!(sheet.files[0].partial);
        assert_eq!((sheet.files[1].added, sheet.files[1].removed), (2, 1));
        assert_eq!(sheet.files[1].lines.len(), 7);
    }

    #[test]
    fn a_created_file_is_shown_as_it_ended() {
        let sheet = work(vec![
            request("x"),
            create("/w/app/new.rs", "@@ -0,0 +1,3 @@\n+one\n+two\n+three"),
            edit(
                "/w/app/new.rs",
                "@@ -1,3 +1,4 @@\n+zero\n one\n-two\n+2\n three",
            ),
        ])
        .sheet(ReviewScope::LastRequest, folder());
        assert_eq!(
            sheet.files[0].lines,
            lines("@@ -0,0 +1,4 @@\n+zero\n+one\n+2\n+three")
        );
        assert_eq!((sheet.files[0].added, sheet.files[0].removed), (4, 0));
        assert!(sheet.files[0].created);
        // A change that does not fit stays below, as it was.
        let sheet = work(vec![
            request("x"),
            create("/w/app/new.rs", "@@ -0,0 +1,1 @@\n+one"),
            edit("/w/app/new.rs", "@@ -1,1 +1,1 @@\n-other\n+2"),
        ])
        .sheet(ReviewScope::LastRequest, folder());
        assert_eq!(sheet.files[0].lines.len(), 5);
    }

    #[test]
    fn a_file_made_then_removed_is_not_listed() {
        let removed = WorkEvent::Changed(FileChange {
            path: "/w/app/try.rs".into(),
            deleted: true,
            lines: lines("@@ -1,1 +0,0 @@\n-one"),
            ..FileChange::default()
        });
        let made = create("/w/app/try.rs", "@@ -0,0 +1,1 @@\n+one");
        let sheet = work(vec![request("x"), made, removed.clone()])
            .sheet(ReviewScope::LastRequest, folder());
        assert_eq!(sheet.files, []);
        let sheet = work(vec![request("x"), removed]).sheet(ReviewScope::LastRequest, folder());
        assert!(sheet.files[0].deleted);
    }

    #[test]
    fn keeps_the_last_run_of_each_check() {
        let sheet = work(vec![
            request("x"),
            ran("cargo test -p core links", 101, ""),
            ran("cargo clippy", 101, "error: unused"),
            ran("cargo test", 101, ""),
            edit("/w/app/a.rs", SMALL_EDIT),
            ran("cargo test", 0, "test result: ok. 3 passed; 0 failed"),
            edit("/w/app/b.rs", SMALL_EDIT),
            edit("/w/app/STATUS.md", SMALL_EDIT),
            ran("ls", 0, ""),
        ])
        .sheet(ReviewScope::LastRequest, folder());
        assert_eq!(sheet.checks.len(), 2);
        // What failed first; the narrow run is covered by the whole one that passed.
        let clippy = &sheet.checks[0];
        assert_eq!(
            (clippy.command.as_str(), clippy.result, clippy.changed_since),
            ("cargo clippy", CheckResult::Failed, 2)
        );
        let tests = &sheet.checks[1];
        assert_eq!(
            (tests.result, tests.runs, tests.changed_since),
            (CheckResult::Passed, 2, 1)
        );
        assert_eq!(
            tests.proof.as_deref(),
            Some("test result: ok. 3 passed; 0 failed")
        );
    }

    #[test]
    fn a_part_that_passes_does_not_hide_the_whole_that_failed() {
        let sheet = work(vec![
            request("x"),
            ran("cargo test", 101, ""),
            ran("cargo test links", 0, "test result: ok. 1 passed; 0 failed"),
        ])
        .sheet(ReviewScope::LastRequest, folder());
        let results: Vec<_> = sheet.checks.iter().map(|c| c.result).collect();
        assert_eq!(results, [CheckResult::Failed, CheckResult::Passed]);
    }

    #[test]
    fn a_part_checked_before_the_latest_changes_is_out_of_date() {
        let sheet = work(vec![
            request("x"),
            ran("cd /w/app && npx vitest run a.test.ts", 1, ""),
            ran("cd /w/app/web && cargo test", 101, ""),
            edit("/w/app/a.ts", SMALL_EDIT),
            ran("npx vitest run b.test.ts", 0, ""),
            ran("cargo test links", 0, ""),
        ])
        .sheet(ReviewScope::LastRequest, folder());
        let checks: Vec<_> = sheet
            .checks
            .iter()
            .map(|c| (c.command.as_str(), c.folder.as_deref(), c.outdated))
            .collect();
        assert_eq!(
            checks,
            [
                // The whole was not run again: still what is known of it.
                ("cargo test", Some("web"), false),
                ("cargo test links", None, false),
                ("npx vitest run b.test.ts", None, false),
                ("npx vitest run a.test.ts", None, true),
            ]
        );
    }

    #[test]
    fn a_command_left_running_gets_its_result_at_its_end() {
        let started = WorkEvent::Ran {
            id: "t1".into(),
            command: "cargo test".into(),
            outcome: Outcome::default(),
            at: 0,
        };
        let mut work = work(vec![request("x"), started]);
        let result = |work: &Work| work.sheet(ReviewScope::LastRequest, None).checks[0].result;
        assert_eq!(result(&work), CheckResult::Unknown);
        work.take(WorkEvent::Ended {
            id: "t1".into(),
            exit_code: Some(0),
        });
        assert_eq!(result(&work), CheckResult::Passed);
    }

    #[test]
    fn says_what_the_sheet_does_not_show() {
        let mut sheet = work(vec![
            request("x"),
            edit("/w/app/a.rs", SMALL_EDIT),
            request("y"),
            WorkEvent::Delegated,
            ran("cargo test | awk 1", 0, ""),
            ran("cargo clippy", 0, ""),
        ])
        .sheet(ReviewScope::LastRequest, folder());
        assert_eq!(sheet.notes().len(), 2);
        assert_eq!(sheet.overall(), Some(CheckResult::Unknown));
        assert_eq!(sheet.checks[0].notes().len(), 1);
        assert_eq!(sheet.checks[1].notes(), Vec::<String>::new());
        sheet.complete = false;
        assert_eq!(sheet.notes().len(), 3);
        assert_eq!(ReviewSheet::default().overall(), None);
    }

    #[test]
    fn writes_one_message_from_the_comments() {
        let comments = [
            ReviewComment {
                file: "src/a.rs".into(),
                line: Some(12),
                code: Some("    let x = `1`;".into()),
                text: "Pourquoi 1 ?\nPrends la constante.".into(),
            },
            ReviewComment {
                file: "src/b.rs".into(),
                text: "Ajoute un test.".into(),
                ..ReviewComment::default()
            },
            ReviewComment {
                file: "src/c.rs".into(),
                text: "  ".into(),
                ..ReviewComment::default()
            },
        ];
        let message = comments_message(&comments, None);
        assert!(message.contains("`src/a.rs`"));
        assert!(message.contains("(`` let x = `1`; ``)\n  Pourquoi 1 ?\n  Prends la constante."));
        assert!(message.ends_with("- `src/b.rs`\n  Ajoute un test."));
        assert!(!message.contains("src/c.rs"));
        assert!(comments_message(&comments, Some("Ajoute\nl'export")).contains("Ajoute l'export"));
    }
}
