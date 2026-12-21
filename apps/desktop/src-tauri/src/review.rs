//! « À relire » and « Publier » : the commands cross to the bridge's calls
//! (`ffi/src/review_sheet.rs`, `publish.rs`), whose views go to the interface as they are.
//! Nothing is committed, pushed, opened nor merged without a click.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use tauri::State;

// MARK: Reading

/// What a finished task hands over: the request, the report, the checks, the files. Reads the
/// session's transcript, and git for a copy.
#[tauri::command]
pub async fn review_sheet(
    mirador: State<'_, Mirador>,
    session_id: String,
    scope: ffi::ReviewScope,
) -> CommandResult<ffi::ReviewSheetView> {
    off_main(&mirador, move |core| core.review_sheet(session_id, scope)).await
}

/// The same in a line, for the list.
#[tauri::command]
pub async fn review_summary(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<ffi::ReviewSummaryView> {
    off_main(&mirador, move |core| core.review_summary(session_id)).await
}

/// « Ouvrir dans Cursor » on a file of the work, on a line of its diff when given: its place in
/// the new file, and its words to find it again if the file changed since.
#[tauri::command]
pub async fn open_session_file(
    mirador: State<'_, Mirador>,
    session_id: String,
    path: String,
    position: Option<u64>,
    text: Option<String>,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.open_session_file(session_id, path, position, text)
    })
    .await
}

// MARK: Comments

/// « Préparer le message » : the comments as one message, a draft for the user to send.
/// `request`: what the work was about, when it goes to a new conversation.
#[tauri::command]
pub fn review_comments_message(
    comments: Vec<ffi::ReviewCommentView>,
    request: Option<String>,
) -> String {
    ffi::review_comments_message(comments, request)
}

/// Whether « Créer une issue » is offered: a Linear key is saved. Asks nothing of Linear.
#[tauri::command]
pub async fn review_writes_issues(mirador: State<'_, Mirador>) -> CommandResult<bool> {
    off_main(&mirador, |core| Ok(!core.linear_connections().is_empty())).await
}

/// « Créer une issue » : the comments as an issue, for the user to read again before it is made.
#[tauri::command]
pub fn review_issue_draft(
    comments: Vec<ffi::ReviewCommentView>,
    session: String,
    request: Option<String>,
) -> ffi::LinearIssueDraft {
    ffi::linear_draft_from_review(comments, session, request)
}

// MARK: Publishing

/// Where the session's isolated copy stands on its way to GitHub; `None` when it works in none.
/// Runs git, asks nothing of the network.
#[tauri::command]
pub async fn session_publication(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<Option<ffi::CopyPublicationView>> {
    off_main(&mirador, move |core| core.session_publication(session_id)).await
}

/// The pull request of the copy's branch, if it has one. Asks GitHub.
#[tauri::command]
pub async fn copy_pull_request(
    mirador: State<'_, Mirador>,
    folder: String,
) -> CommandResult<Option<ffi::CopyPullRequestView>> {
    off_main(&mirador, move |core| core.copy_pull_request(folder)).await
}

/// What can go from the copy as it stands, the whole way first.
#[tauri::command]
pub fn publish_choices(
    publication: ffi::CopyPublicationView,
    pull_request: Option<ffi::CopyPullRequestView>,
) -> Vec<ffi::PublishChoiceView> {
    ffi::publish_choices(publication, pull_request)
}

/// « Demander le texte à l’agent » : the message, a draft for the user to send.
#[tauri::command]
pub fn publish_text_request(base: String) -> String {
    ffi::publish_text_request(base)
}

/// One button of « Publier », on its click: commits, pushes, opens the pull request, as far as
/// `order` says. Lasts as long as the project's hooks; `publish_progress` tells how it goes.
/// Returns the pull request's page when one was opened.
#[tauri::command]
pub async fn publish_copy(
    mirador: State<'_, Mirador>,
    folder: String,
    order: ffi::PublishOrder,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| core.publish_copy(folder, order)).await
}

/// How the publication of a copy goes, or how the last one ended.
#[tauri::command]
pub async fn publish_progress(
    mirador: State<'_, Mirador>,
    folder: String,
) -> CommandResult<Option<ffi::PublishProgressView>> {
    off_main(&mirador, move |core| Ok(core.publish_progress(folder))).await
}

/// « Arrêter » : the command under way stops, what is done stays.
#[tauri::command]
pub async fn cancel_publish(mirador: State<'_, Mirador>, folder: String) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.cancel_publish(folder);
        Ok(())
    })
    .await
}

/// « Fusionner », once the user confirmed `merge.question`. Asks GitHub.
#[tauri::command]
pub async fn merge_copy_pull_request(
    mirador: State<'_, Mirador>,
    merge: ffi::MergeView,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.merge_pull_request(merge)).await
}

/// « Supprimer la copie », once its pull request is merged (GitHub is asked again). Returns what
/// was done, in a sentence.
#[tauri::command]
pub async fn remove_merged_copy(
    mirador: State<'_, Mirador>,
    folder: String,
) -> CommandResult<String> {
    off_main(&mirador, move |core| core.remove_merged_copy(folder)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// The names of an object, sorted: those `src/review/types.ts` reads.
    fn names(value: &Value) -> Vec<&str> {
        let mut names: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_review_sheet_as_the_interface_reads_it() {
        let check = |result| ffi::ReviewCheckView {
            kind_label: "Tests".into(),
            command: "pnpm test".into(),
            folder: Some("web".into()),
            result,
            result_label: "Réussi".into(),
            proof: Some("Tests  31 passed (31)".into()),
            notes: vec!["3 exécutions".into()],
            time: "17:52".into(),
        };
        let line = |kind, text: &str, number, position| ffi::DiffLineView {
            kind,
            text: text.into(),
            number,
            position,
        };
        let sheet = ffi::ReviewSheetView {
            request: Some("La recherche doit ignorer les accents.".into()),
            first_request: Some("Ajoute une recherche.".into()),
            report: Some("**Fait** : recherche sans accents.".into()),
            done: Some("recherche sans accents.".into()),
            to_check: Some("« helene »".into()),
            next: Some("les adresses".into()),
            checks: vec![
                check(ffi::CheckResult::Failed),
                check(ffi::CheckResult::Unknown),
                check(ffi::CheckResult::Passed),
            ],
            older_checks: vec![check(ffi::CheckResult::Failed)],
            files_label: "1 fichier modifié".into(),
            files: vec![ffi::ReviewFileView {
                name: "src/search.ts".into(),
                path: "/code/portail/src/search.ts".into(),
                label: "Modifié".into(),
                added: 1,
                removed: 1,
                lines: vec![
                    line(ffi::DiffKind::Hunk, "@@ -4 +4 @@", None, None),
                    line(ffi::DiffKind::Removed, "a", Some(4), Some(4)),
                    line(ffi::DiffKind::Added, "b", Some(4), Some(4)),
                    line(ffi::DiffKind::Context, "}", Some(5), Some(5)),
                ],
                partial: false,
                is_there: true,
            }],
            added: 1,
            removed: 1,
            notes: vec!["7 autres fichiers modifiés plus tôt.".into()],
            proposed: Some(ffi::PublishTextView {
                commit: "Recherche sans accents".into(),
                title: "Recherche sans accents".into(),
                body: "« helene » trouve « Hélène ».".into(),
            }),
            editor: "Cursor".into(),
        };
        let json = serde_json::to_value(&sheet).unwrap();
        assert_eq!(
            names(&json),
            [
                "added",
                "checks",
                "done",
                "editor",
                "files",
                "filesLabel",
                "firstRequest",
                "next",
                "notes",
                "olderChecks",
                "proposed",
                "removed",
                "report",
                "request",
                "toCheck"
            ]
        );
        assert_eq!(
            names(&json["checks"][0]),
            [
                "command",
                "folder",
                "kindLabel",
                "notes",
                "proof",
                "result",
                "resultLabel",
                "time"
            ]
        );
        let results: Vec<&Value> = json["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| &c["result"])
            .collect();
        assert_eq!(results, ["failed", "unknown", "passed"]);
        let file = &json["files"][0];
        assert_eq!(
            names(file),
            [
                "added", "isThere", "label", "lines", "name", "partial", "path", "removed"
            ]
        );
        assert_eq!(
            file["lines"][1],
            json!({"kind": "removed", "text": "a", "number": 4, "position": 4})
        );
        assert_eq!(file["lines"][0]["kind"], "hunk");
        assert_eq!(file["lines"][2]["kind"], "added");
        assert_eq!(file["lines"][3]["kind"], "context");
        assert_eq!(names(&json["proposed"]), ["body", "commit", "title"]);

        let summary = serde_json::to_value(ffi::ReviewSummaryView {
            files_label: "1 fichier modifié".into(),
            added: 1,
            removed: 1,
            checks: Some(ffi::CheckResult::Passed),
            checks_label: Some("Réussi".into()),
        })
        .unwrap();
        assert_eq!(
            names(&summary),
            ["added", "checks", "checksLabel", "filesLabel", "removed"]
        );

        // What the interface sends back.
        let scopes: Vec<ffi::ReviewScope> =
            serde_json::from_value(json!(["lastRequest", "conversation", "copy"])).unwrap();
        assert_eq!(
            scopes,
            [
                ffi::ReviewScope::LastRequest,
                ffi::ReviewScope::Conversation,
                ffi::ReviewScope::Copy
            ]
        );
        let comments: Vec<ffi::ReviewCommentView> = serde_json::from_value(json!([
            {"file": "src/search.ts", "line": 4, "code": "b", "text": "Et les majuscules ?"},
            {"file": "src/search.ts", "line": null, "code": null, "text": "À découper."}
        ]))
        .unwrap();
        let message = review_comments_message(comments.clone(), None);
        assert!(message.contains("src/search.ts") && message.contains("Et les majuscules ?"));
        let draft = review_issue_draft(comments, "Portail · Recherche".into(), None);
        assert_eq!(
            names(&serde_json::to_value(draft).unwrap()),
            ["description", "title"]
        );
    }

    #[test]
    fn a_publication_as_the_interface_reads_it() {
        let publication = ffi::CopyPublicationView {
            folder: "/copies/portail/export".into(),
            branch: "mirador/export".into(),
            base: "main".into(),
            head: "abc".into(),
            state_label: "2 fichiers non commités".into(),
            has_uncommitted: true,
            has_commits: false,
            has_unpushed: false,
            can_push: true,
            on_github: true,
            blocked: Some("Claude travaille dans cette copie.".into()),
            warnings: vec!["Le commit prendrait .env.local.".into()],
            title: "Export des tournées".into(),
        };
        let json = serde_json::to_value(&publication).unwrap();
        assert_eq!(
            names(&json),
            [
                "base",
                "blocked",
                "branch",
                "canPush",
                "folder",
                "hasCommits",
                "hasUncommitted",
                "hasUnpushed",
                "head",
                "onGithub",
                "stateLabel",
                "title",
                "warnings"
            ]
        );

        // The interface hands both back to learn what can go.
        let pull_request = |stage| ffi::CopyPullRequestView {
            number: 48,
            title: "Export des tournées".into(),
            url: "https://github.com/atelier/portail/pull/48".into(),
            head: "abc".into(),
            stage,
            state_label: "Ouverte".into(),
            is_blocked: false,
            merge: Some(ffi::MergeView {
                repository: "atelier/portail".into(),
                number: 48,
                head: "abc".into(),
                method: ffi::MergeMethodKind::Squash,
                question: "Fusionner la pull request n° 48 dans main ?".into(),
                detail: "Ses commits réunis en un seul.".into(),
            }),
        };
        let open = serde_json::to_value(pull_request(ffi::PullRequestStage::Open)).unwrap();
        assert_eq!(
            names(&open),
            [
                "head",
                "isBlocked",
                "merge",
                "number",
                "stage",
                "stateLabel",
                "title",
                "url"
            ]
        );
        assert_eq!(
            names(&open["merge"]),
            [
                "detail",
                "head",
                "method",
                "number",
                "question",
                "repository"
            ]
        );
        assert_eq!(open["merge"]["method"], "squash");
        for (stage, name) in [
            (ffi::PullRequestStage::Open, "open"),
            (ffi::PullRequestStage::Merged, "merged"),
            (ffi::PullRequestStage::Closed, "closed"),
        ] {
            assert_eq!(serde_json::to_value(stage).unwrap(), name);
        }
        let choices =
            serde_json::to_value(publish_choices(serde_json::from_value(json).unwrap(), None))
                .unwrap();
        assert_eq!(
            names(&choices[0]),
            ["commits", "label", "opensPullRequest", "pushes"]
        );
        assert_eq!(choices[0]["opensPullRequest"], true);

        let order: ffi::PublishOrder = serde_json::from_value(json!({
            "commit": "Export des tournées",
            "push": true,
            "opensPullRequest": true,
            "title": "Export des tournées",
            "body": "",
            "draft": false
        }))
        .unwrap();
        assert_eq!(order.commit.as_deref(), Some("Export des tournées"));

        let step = |label: &str, state| ffi::PublishStepView {
            label: label.into(),
            state,
        };
        let progress = serde_json::to_value(ffi::PublishProgressView {
            steps: vec![
                step("Commit", ffi::PublishStepState::Done),
                step("Push", ffi::PublishStepState::Running),
                step("Pull request", ffi::PublishStepState::Waiting),
                step("Pull request", ffi::PublishStepState::Failed),
            ],
            output: vec!["pre-commit : eslint src".into()],
            running: true,
            failure: Some("« git » a échoué".into()),
        })
        .unwrap();
        assert_eq!(names(&progress), ["failure", "output", "running", "steps"]);
        let states: Vec<&Value> = progress["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| &s["state"])
            .collect();
        assert_eq!(states, ["done", "running", "waiting", "failed"]);
    }
}
