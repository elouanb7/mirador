//! The « À relire » page, as Swift sees it. The work is in `mirador_core::review_sheet`,
//! `mirador_core::checks` and `mirador_core::transcript::work`; this file only crosses the
//! bridge.

use super::conversation::{DiffLineView, diff_line_views};
use super::publish::PublishTextView;
use super::{CoreError, MiradorCore, failed};
use mirador_core::{checks, present, review_sheet};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// How much of a conversation a review covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum ReviewScope {
    LastRequest,
    Conversation,
    /// The conversation, with the files as git has them in the session's isolated copy.
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CheckResult {
    Passed,
    Failed,
    /// Nothing in the conversation proves it passed or failed.
    Unknown,
}

/// What a finished task hands over for review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSheetView {
    /// The last request, with what the user added while the agent worked.
    pub request: Option<String>,
    /// The request that started the conversation, when it is another one.
    pub first_request: Option<String>,
    /// The agent's last message (Markdown).
    pub report: Option<String>,
    /// Its closing lines, when it wrote them.
    pub done: Option<String>,
    pub to_check: Option<String>,
    pub next: Option<String>,
    /// What failed first, then what nothing proves, then what passed.
    pub checks: Vec<ReviewCheckView>,
    /// Runs made out of date by later ones.
    #[uniffi(default = [])]
    pub older_checks: Vec<ReviewCheckView>,
    /// « 12 fichiers modifiés ».
    pub files_label: String,
    pub files: Vec<ReviewFileView>,
    pub added: u32,
    pub removed: u32,
    /// What the sheet does not show, in sentences.
    #[uniffi(default = [])]
    pub notes: Vec<String>,
    /// The text the agent proposed to publish the work, once asked.
    #[uniffi(default = None)]
    pub proposed: Option<PublishTextView>,
    /// « Cursor », where `open_session_file` opens the files; empty when they cannot open.
    #[uniffi(default = "")]
    pub editor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCheckView {
    /// « Tests », « Compilation », « Analyse du code ».
    pub kind_label: String,
    /// `cargo test --workspace`.
    pub command: String,
    /// Where it ran, when not in the session's folder.
    #[uniffi(default = None)]
    pub folder: Option<String>,
    pub result: CheckResult,
    /// « Réussi », « Échec », « Résultat inconnu ».
    pub result_label: String,
    /// The line of its output that shows the result.
    #[uniffi(default = None)]
    pub proof: Option<String>,
    /// « 2 fichiers modifiés depuis », « Aucun test exécuté »…
    #[uniffi(default = [])]
    pub notes: Vec<String>,
    /// « 17:52 »; empty when unknown.
    #[uniffi(default = "")]
    pub time: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFileView {
    /// Relative to the session's folder, else `~/…`.
    pub name: String,
    pub path: String,
    /// « Créé », « Modifié 3 fois », « Supprimé ».
    pub label: String,
    pub added: u32,
    pub removed: u32,
    pub lines: Vec<DiffLineView>,
    /// The conversation does not hold the lines of one of its changes.
    #[uniffi(default = false)]
    pub partial: bool,
    /// False once it was deleted, or with its copy: it no longer opens.
    #[uniffi(default = true)]
    pub is_there: bool,
}

/// A task's review in a line, for the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSummaryView {
    pub files_label: String,
    pub added: u32,
    pub removed: u32,
    /// The worst result among its checks; `None` when it ran none.
    pub checks: Option<CheckResult>,
    /// « Échec »; `None` when it ran none.
    pub checks_label: Option<String>,
}

/// What the user noted on a file, or on one of its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentView {
    /// The file as the sheet names it.
    pub file: String,
    pub line: Option<u64>,
    /// The line's text.
    pub code: Option<String>,
    pub text: String,
}

#[uniffi::export]
impl MiradorCore {
    /// The review of a session's work. Reads its transcript (kept until it changes): call it
    /// off the main thread.
    pub fn review_sheet(
        &self,
        session_id: String,
        scope: ReviewScope,
    ) -> Result<ReviewSheetView, CoreError> {
        let scope = match scope {
            ReviewScope::LastRequest => review_sheet::ReviewScope::LastRequest,
            ReviewScope::Conversation => review_sheet::ReviewScope::Conversation,
            ReviewScope::Copy => review_sheet::ReviewScope::Copy,
        };
        self.handle
            .review_sheet(&session_id, scope)
            .map(|sheet| ReviewSheetView {
                editor: self.handle.editor_for_files(&session_id).name,
                ..sheet_view(sheet)
            })
            .map_err(failed)
    }

    /// The review of a session's last request, in a line. Reads its transcript: call it off the
    /// main thread.
    pub fn review_summary(&self, session_id: String) -> Result<ReviewSummaryView, CoreError> {
        let sheet = self
            .handle
            .review_sheet(&session_id, review_sheet::ReviewScope::LastRequest)
            .map_err(failed)?;
        let checks = sheet.overall();
        Ok(ReviewSummaryView {
            files_label: sheet.files_label(),
            added: sheet.added,
            removed: sheet.removed,
            checks: checks.map(check_result),
            checks_label: checks.map(|c| c.label().to_string()),
        })
    }
}

impl From<ReviewCommentView> for review_sheet::ReviewComment {
    fn from(comment: ReviewCommentView) -> Self {
        Self {
            file: comment.file,
            line: comment.line,
            code: comment.code,
            text: comment.text,
        }
    }
}

/// The comments as one message, for the user to read again and send. `request`: what the work
/// was about, when the message goes to a new conversation.
#[uniffi::export]
pub fn review_comments_message(
    comments: Vec<ReviewCommentView>,
    request: Option<String>,
) -> String {
    let comments: Vec<review_sheet::ReviewComment> = comments.into_iter().map(Into::into).collect();
    review_sheet::comments_message(&comments, request.as_deref())
}

fn sheet_view(sheet: review_sheet::ReviewSheet) -> ReviewSheetView {
    let (files_label, notes) = (sheet.files_label(), sheet.notes());
    let (older, current): (Vec<_>, Vec<_>) = sheet.checks.iter().partition(|c| c.outdated);
    ReviewSheetView {
        checks: current.into_iter().map(check_view).collect(),
        older_checks: older.into_iter().map(check_view).collect(),
        files_label,
        notes,
        proposed: sheet.proposed.map(Into::into),
        request: sheet.request,
        first_request: sheet.first_request,
        report: sheet.report,
        done: sheet.closing.done,
        to_check: sheet.closing.to_check,
        next: sheet.closing.next,
        added: sheet.added,
        removed: sheet.removed,
        files: sheet.files.into_iter().map(file_view).collect(),
        editor: String::new(),
    }
}

fn check_view(check: &review_sheet::ReviewedCheck) -> ReviewCheckView {
    ReviewCheckView {
        kind_label: check.kind.label().to_string(),
        command: check.command.clone(),
        folder: check.folder.clone(),
        result: check_result(check.result),
        result_label: check.result.label().to_string(),
        proof: check.proof.clone(),
        notes: check.notes(),
        time: if check.at > 0 {
            present::clock(check.at)
        } else {
            String::new()
        },
    }
}

fn check_result(result: checks::CheckResult) -> CheckResult {
    match result {
        checks::CheckResult::Passed => CheckResult::Passed,
        checks::CheckResult::Failed => CheckResult::Failed,
        checks::CheckResult::Unknown => CheckResult::Unknown,
    }
}

fn file_view(file: review_sheet::ReviewedFile) -> ReviewFileView {
    ReviewFileView {
        lines: diff_line_views(&file.lines),
        is_there: Path::new(&file.path).is_file(),
        name: file.name,
        path: file.path,
        label: file.label,
        added: file.added,
        removed: file.removed,
        partial: file.partial,
    }
}
