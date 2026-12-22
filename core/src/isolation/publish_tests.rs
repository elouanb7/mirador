//! On real repositories, in temporary folders, pushed to a bare one beside them; `gh` is a script.

use super::super::tests::{Fixture, commit, fixture, git};
use super::*;
use std::fs;

/// A copy with one commit of its own and work not committed: a file changed, one moved, one new.
fn worked_on(f: &Fixture) -> IsolatedCopy {
    let copy = f.copy("Ajoute l'export");
    commit(&copy.folder, "src/export.txt", "a\nb\n", "Ajoute l'export");
    fs::write(copy.folder.join("src/app.txt"), "un\ndeux\n").unwrap();
    fs::write(copy.folder.join("notes été.txt"), "ligne\n").unwrap();
    copy
}

fn with_remote(f: &Fixture) -> PathBuf {
    let remote = f.project.parent().unwrap().join("remote.git");
    fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "--bare", "--initial-branch=main"]);
    let address = remote.to_string_lossy().into_owned();
    git(&f.project, &["remote", "add", "origin", &address]);
    git(&f.project, &["push", "origin", "main"]);
    remote
}

/// Git runs one on Windows too, with the shell it comes with.
fn script(path: &Path, text: &str) {
    fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// The project's own hook, which its copies run too.
fn hook(f: &Fixture, name: &str, text: &str) {
    let hooks = f.project.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    let folder = hooks.to_string_lossy().into_owned();
    git(&f.project, &["config", "core.hooksPath", &folder]);
    script(&hooks.join(name), text);
}

fn commits(message: &str) -> PublishRequest {
    PublishRequest {
        commit: Some(message.into()),
        ..PublishRequest::default()
    }
}

#[test]
fn a_copy_s_changes_are_all_of_its_branch_s_committed_or_not() {
    let f = fixture();
    let copy = worked_on(&f);
    git(&copy.folder, &["mv", "README.md", "LISEZMOI.md"]);
    fs::write(copy.folder.join("image.bin"), [0u8, 1, 2]).unwrap();
    // The base branch goes on: its own commits are not the copy's.
    commit(&f.project, "autre.txt", "x\n", "Autre chose");

    let changes = changes(&copy).unwrap();
    assert_eq!(changes.more, 0);
    let seen: Vec<(&str, &str, u32, u32, bool)> = changes
        .files
        .iter()
        .map(|f| {
            (
                f.name.as_str(),
                f.label.as_str(),
                f.added,
                f.removed,
                f.partial,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("LISEZMOI.md", "Déplacé depuis README.md", 0, 0, false),
            ("image.bin", "Créé", 0, 0, true),
            ("notes été.txt", "Créé", 1, 0, false),
            ("src/app.txt", "Modifié", 1, 0, false),
            ("src/export.txt", "Créé", 2, 0, false),
        ]
    );
    assert_eq!(
        changes.files[3].lines,
        ["@@ -1 +1,2 @@", " un", "+deux"].map(String::from)
    );
    assert_eq!(changes.files[2].lines, ["@@ -0,0 +1,1 @@", "+ligne"]);
}

#[test]
fn a_patch_s_own_lines_never_pass_for_git_s() {
    let text = "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n-diff --git a/y b/y\n+new file mode 1\n --- a\n\\ No newline at end of file\ndiff --git a/z b/z\ndeleted file mode 100644\n";
    let patches = parse_patches(text);
    assert_eq!(patches.len(), 2);
    assert!(!patches[0].created);
    assert_eq!(patches[0].lines.len(), 4);
    assert!(patches[1].deleted && patches[1].lines.is_empty());
}

#[test]
fn a_task_is_committed_pushed_and_opened_as_a_pull_request() {
    let f = fixture();
    let remote = with_remote(&f);
    let copy = worked_on(&f);
    let before = publication(&copy).unwrap();
    assert_eq!(
        (before.uncommitted, before.commits, before.unpushed),
        (2, 1, 1)
    );
    assert_eq!(before.remote.as_deref(), Some("origin"));
    assert_eq!((before.github, before.base_unpushed), (None, 0));

    // The user's hooks run, and what they say shows.
    hook(&f, "pre-commit", "echo 'Vérification : 12 tests'");
    let request = PublishRequest {
        push: true,
        ..commits("Ajoute l'export PDF\n\nAvec le détail.\n# gardé")
    };
    assert_eq!(publish(&copy, &request, None).unwrap(), None);
    assert_eq!(
        git(&copy.folder, &["log", "-1", "--format=%B"]),
        "Ajoute l'export PDF\n\nAvec le détail.\n# gardé"
    );
    assert_eq!(
        git(&remote, &["rev-parse", &copy.branch]),
        git(&copy.folder, &["rev-parse", "HEAD"])
    );
    let shown = progress(&copy.folder).unwrap();
    assert_eq!(
        shown.steps,
        [
            (Step::Commit, StepState::Done),
            (Step::Push, StepState::Done)
        ]
    );
    assert!(!shown.running && shown.failure.is_none());
    assert!(shown.output.iter().any(|l| l == "Vérification : 12 tests"));
    let after = publication(&copy).unwrap();
    assert_eq!(
        (after.uncommitted, after.commits, after.unpushed),
        (0, 2, 0)
    );

    // The same remote, said to be on GitHub: `gh` gets the text whole. Here a script Windows
    // cannot start.
    if cfg!(windows) {
        return;
    }
    let address = remote.to_string_lossy().into_owned();
    git(
        &f.project,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/Acme/App.git",
        ],
    );
    git(
        &f.project,
        &["remote", "set-url", "--push", "origin", &address],
    );
    let gh = f.project.parent().unwrap().join("gh");
    script(
        &gh,
        "printf '%s\\n' \"$@\" > ../args\ncat > ../body\necho 'https://github.com/Acme/App/pull/7'",
    );
    let request = PublishRequest {
        pull_request: Some(PullRequestText {
            title: "Export PDF; echo $HOME".into(),
            body: "Une ligne\n\n- un point".into(),
            draft: true,
        }),
        ..PublishRequest::default()
    };
    assert_eq!(
        publish(&copy, &request, Some(&gh)).unwrap().as_deref(),
        Some("https://github.com/Acme/App/pull/7")
    );
    let beside = copy.folder.parent().unwrap();
    let args = fs::read_to_string(beside.join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "pr",
            "create",
            "--repo",
            "acme/app",
            "--base",
            "main",
            "--head",
            copy.branch.as_str(),
            "--title",
            "Export PDF; echo $HOME",
            "--body-file",
            "-",
            "--draft"
        ]
    );
    assert_eq!(
        fs::read_to_string(beside.join("body")).unwrap(),
        "Une ligne\n\n- un point\n"
    );
}

#[test]
fn nothing_goes_when_a_hook_refuses() {
    let f = fixture();
    let remote = with_remote(&f);
    let copy = worked_on(&f);
    hook(&f, "pre-commit", "echo 'Un test échoue' >&2\nexit 1");
    let request = PublishRequest {
        push: true,
        ..commits("Ajoute l'export")
    };
    let failure = publish(&copy, &request, None).unwrap_err();
    assert!(failure.contains("Un test échoue"), "{failure}");
    let shown = progress(&copy.folder).unwrap();
    assert_eq!(
        shown.steps,
        [
            (Step::Commit, StepState::Failed),
            (Step::Push, StepState::Waiting)
        ]
    );
    assert_eq!(git(&remote, &["branch", "--list", &copy.branch]), "");
    assert_eq!(publication(&copy).unwrap().uncommitted, 2);
}

#[test]
fn a_remote_branch_someone_else_moved_is_never_overwritten() {
    let f = fixture();
    let remote = with_remote(&f);
    let copy = worked_on(&f);
    let push = PublishRequest {
        push: true,
        ..PublishRequest::default()
    };
    publish(&copy, &push, None).unwrap();
    let other = f.project.parent().unwrap().join("other");
    let address = remote.to_string_lossy().into_owned();
    git(
        f.project.parent().unwrap(),
        &["clone", "--branch", &copy.branch, &address, "other"],
    );
    git(&other, &["config", "user.name", "Other"]);
    git(&other, &["config", "user.email", "other@example.com"]);
    commit(&other, "ailleurs.txt", "x\n", "D'ailleurs");
    git(&other, &["push"]);
    let theirs = git(&remote, &["rev-parse", &copy.branch]);

    let request = PublishRequest {
        push: true,
        ..commits("Suite")
    };
    assert!(publish(&copy, &request, None).is_err());
    assert_eq!(git(&remote, &["rev-parse", &copy.branch]), theirs);
}

#[test]
fn what_cannot_be_published_is_said_before_anything_runs() {
    let f = fixture();
    let copy = worked_on(&f);
    let head = git(&copy.folder, &["rev-parse", "HEAD"]);
    let push = PublishRequest {
        push: true,
        ..commits("Message")
    };
    // No remote, no message, no title, not on GitHub.
    assert!(publish(&copy, &push, None).is_err());
    assert!(publish(&copy, &commits("  \n"), None).is_err());
    with_remote(&f);
    let opens = PublishRequest {
        pull_request: Some(PullRequestText {
            title: "Titre".into(),
            ..PullRequestText::default()
        }),
        ..commits("Message")
    };
    assert!(publish(&copy, &opens, None).unwrap_err().contains("GitHub"));
    assert_eq!(git(&copy.folder, &["rev-parse", "HEAD"]), head);

    // On the branch it starts from.
    let mut on_base = copy.clone();
    on_base.base = copy.branch.clone();
    assert!(publish(&on_base, &commits("Message"), None).is_err());
    assert_eq!(git(&copy.folder, &["rev-parse", "HEAD"]), head);
}

#[test]
fn a_merged_copy_goes_only_when_all_of_it_was_merged() {
    use super::super::{merged_loss, remove};
    let f = fixture();
    let copy = f.copy("Ajoute l'export");
    commit(&copy.folder, "src/export.txt", "a\n", "Ajoute l'export");
    // Squashed on GitHub: no branch here has this commit, yet nothing would be lost.
    let merged = git(&copy.folder, &["rev-parse", "HEAD"]);
    assert_eq!(merged_loss(&copy, &merged).unwrap().unmerged, 1);
    // One commit more, or a file not committed, and it stays.
    assert!(merged_loss(&copy, &git(&f.project, &["rev-parse", "HEAD"])).is_err());
    fs::write(copy.folder.join("reste.txt"), "x\n").unwrap();
    assert!(merged_loss(&copy, &merged).is_err());
    fs::remove_file(copy.folder.join("reste.txt")).unwrap();
    let accepted = merged_loss(&copy, &merged).unwrap();
    remove(&copy, Some(accepted)).unwrap();
    assert!(!copy.folder.exists());
}

#[test]
fn a_pull_request_is_found_back_to_its_copy() {
    let f = fixture();
    let copy = f.copy("Ajoute l'export");
    let of = |repository: &str, branch: &str| is_branch_of(&copy, repository, branch);
    assert!(!of("acme/app", &copy.branch), "no remote");
    git(
        &f.project,
        &["remote", "add", "origin", "git@github.com:Acme/App.git"],
    );
    assert!(of("acme/app", &copy.branch));
    assert!(!of("someone/app", &copy.branch));
    assert!(!of("acme/app", "main"));
}

#[test]
fn a_new_file_named_like_a_secret_is_told() {
    let f = fixture();
    let copy = f.copy("Clés");
    for name in [".env", ".env.example", "certs.pem", "keyboard.rs"] {
        fs::write(copy.folder.join(name), "x\n").unwrap();
    }
    assert_eq!(publication(&copy).unwrap().secrets, [".env", "certs.pem"]);
}

#[test]
fn the_agent_s_text_is_found_in_its_answer() {
    let asked = text_request("main");
    assert!(is_text_request(&asked) && asked.contains("`main`"));
    assert!(!is_text_request("Ajoute une balise <commit> au rapport"));
    // The block as it was asked holds nothing.
    assert_eq!(proposed_text(&asked), None);
    let answer = "Voici :\n```\n<commit>\nAjoute l'export\n\nDétail\n</commit>\n<pull-request-title>Export PDF</pull-request-title>\n<pull-request-body>\n- un\n- deux\n</pull-request-body>\n```";
    assert_eq!(
        proposed_text(answer),
        Some(ProposedText {
            commit: "Ajoute l'export\n\nDétail".into(),
            title: "Export PDF".into(),
            body: "- un\n- deux".into(),
        })
    );
    assert_eq!(proposed_text("Je ne peux pas."), None);
}
