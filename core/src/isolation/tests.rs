//! On real repositories, in temporary folders.

use super::*;
use crate::detect;
use crate::model::{Workspace, WorkspaceStatus};
use std::fs;
use std::process::Command;

const NOW: i64 = 1_796_745_600_000;

pub(super) struct Fixture {
    _dir: tempfile::TempDir,
    /// Where the copies go.
    pub(super) root: PathBuf,
    /// `<temp>/code/atelier`, on `main`, with `README.md` and `src/app.txt` committed.
    pub(super) project: PathBuf,
}

pub(super) fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn new_repository(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    git(folder, &["init", "--initial-branch=main"]);
    // The module runs the user's git: their own configuration must not change the tests.
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        ("merge.ff", "true"),
        ("core.hooksPath", ".git/hooks"),
        ("core.excludesFile", "/dev/null"),
        ("core.autocrlf", "false"),
    ] {
        git(folder, &["config", key, value]);
    }
}

pub(super) fn commit(folder: &Path, file: &str, text: &str, message: &str) {
    let path = folder.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--message", message]);
}

pub(super) fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let home = crate::paths::canonical(dir.path()).unwrap();
    let project = home.join("code").join("atelier");
    new_repository(&project);
    commit(&project, "README.md", "Atelier\n", "Premier commit");
    commit(&project, "src/app.txt", "un\n", "Ajoute l'app");
    Fixture {
        root: home.join("copies"),
        project,
        _dir: dir,
    }
}

impl Fixture {
    fn source(&self) -> Source {
        sources(std::slice::from_ref(&self.project)).remove(0)
    }

    pub(super) fn copy(&self, task: &str) -> IsolatedCopy {
        create(&self.root, &self.source(), None, task, NOW).unwrap()
    }

    /// What must not move in the project when nothing is integrated.
    fn picture(&self) -> (String, String, String) {
        (
            git(&self.project, &["rev-parse", "HEAD"]),
            git(&self.project, &["status", "--porcelain"]),
            fs::read_to_string(self.project.join("src/app.txt")).unwrap(),
        )
    }
}

fn has_branch(folder: &Path, branch: &str) -> bool {
    branch_commit(folder, branch).is_some()
}

fn session(id: &str, cwd: &Path, state: SessionState) -> Session {
    Session {
        session_id: id.into(),
        workspace_id: None,
        title: None,
        state,
        cwd: cwd.to_path_buf(),
        transcript_path: None,
        entrypoint: None,
        started_at: NOW,
        last_activity_at: NOW,
        summary: None,
        ended_at: None,
        last_prompt_at: None,
        agent: Default::default(),
        mode: None,
    }
}

#[test]
fn a_task_gets_a_copy_of_its_own() {
    let f = fixture();
    let before = f.picture();
    let copy = f.copy("Corrige l’export PDF des tournées, puis relance les tests de bout en bout");

    assert_eq!(
        copy.branch,
        "mirador/corrige-l-export-pdf-des-tournees-puis"
    );
    assert_eq!(copy.base, "main");
    assert_eq!(
        copy.folder,
        f.root
            .join("atelier/corrige-l-export-pdf-des-tournees-puis")
    );
    assert_eq!(copy.working_folder(), copy.folder);
    assert!(copy.title.starts_with("Corrige l’export PDF des tournées"));
    assert_eq!(
        fs::read_to_string(copy.folder.join("src/app.txt")).unwrap(),
        "un\n"
    );
    assert_eq!(
        state(&copy).unwrap(),
        CopyState {
            folder_exists: true,
            branch: Some(copy.branch.clone()),
            base_exists: true,
            ..CopyState::default()
        }
    );
    assert!(loss(&copy).unwrap().is_empty());
    // The project does not see it.
    assert_eq!(f.picture(), before);
    assert_eq!(list(&f.root), [copy]);
}

#[test]
fn names_never_collide() {
    let f = fixture();
    let first = f.copy("Export PDF");
    let second = f.copy("Export PDF");
    assert_eq!(first.branch, "mirador/export-pdf");
    assert_eq!(second.branch, "mirador/export-pdf-2");
    assert_ne!(first.folder, second.folder);
    assert_eq!(f.copy("🎉").branch, "mirador/tache");

    // Another repository of the same name has its own folder.
    let twin = f.project.parent().unwrap().join("autre/atelier");
    new_repository(&twin);
    commit(&twin, "a.txt", "a\n", "Un");
    // A branch `mirador` leaves no room for `mirador/…`.
    git(&twin, &["branch", "mirador"]);
    let source = sources(&[twin]).remove(0);
    let copy = create(&f.root, &source, None, "Export PDF", NOW).unwrap();
    assert_eq!(copy.folder, f.root.join("atelier-2/export-pdf"));
    assert_eq!(copy.branch, "mirador-export-pdf");
}

#[test]
fn an_issue_gets_the_branch_linear_suggests() {
    let f = fixture();
    let copy_on = |branch: &str| {
        let name = CopyName {
            task: "ELO-142 Corriger l'export PDF",
            branch: Some(branch),
        };
        create(&f.root, &f.source(), None, name, NOW).unwrap()
    };
    let first = copy_on("elouan/elo-142-corriger-l-export-pdf");
    assert_eq!(first.branch, "elouan/elo-142-corriger-l-export-pdf");
    assert_eq!(
        first.folder,
        f.root.join("atelier/elo-142-corriger-l-export-pdf")
    );
    assert_eq!(first.title, "ELO-142 Corriger l'export PDF");
    assert_eq!(
        git(&first.folder, &["branch", "--show-current"]),
        first.branch
    );

    // Taken: the next one still names the issue, which is what Linear reads.
    let second = copy_on("elouan/elo-142-corriger-l-export-pdf");
    assert_eq!(second.branch, "elouan/elo-142-corriger-l-export-pdf-2");
    assert_eq!(
        second.folder,
        f.root.join("atelier/elo-142-corriger-l-export-pdf-2")
    );

    // Pushed by someone else, and never checked out here.
    let head = git(&f.project, &["rev-parse", "HEAD"]);
    git(
        &f.project,
        &["update-ref", "refs/remotes/origin/camille/elo-143", &head],
    );
    assert_eq!(copy_on("camille/elo-143").branch, "camille/elo-143-2");

    // Git cannot hold both a branch `dev` and a branch `dev/…`.
    git(&f.project, &["branch", "dev"]);
    assert_eq!(copy_on("dev/elo-144").branch, "dev-elo-144");

    // Never a name git would refuse, nor an option.
    for refused in ["", " ", "elo 142", "-elo-142", "elo..142", "elo-142.lock"] {
        assert!(
            copy_on(refused).branch.starts_with("mirador/elo-142-"),
            "{refused:?}"
        );
    }
}

#[test]
fn slugs_are_short_and_plain() {
    assert_eq!(slug("  Où est l'œuvre ? "), "ou-est-l-oeuvre");
    assert_eq!(slug("../../etc -rf"), "etc-rf");
    assert_eq!(slug("日本語"), "");
    assert_eq!(slug(&"a".repeat(90)).len(), MAX_SLUG_CHARS);
    assert!(slug(&"mot ".repeat(40)).len() <= MAX_SLUG_CHARS);
}

#[test]
fn the_repositories_of_a_project_are_offered() {
    let f = fixture();
    git(&f.project, &["branch", "ancienne"]);
    git(&f.project, &["switch", "--create", "travail"]);
    fs::write(f.project.join("src/app.txt"), "deux\n").unwrap();
    fs::write(f.project.join("note.txt"), "x\n").unwrap();
    let plain = f.project.parent().unwrap().join("notes");
    fs::create_dir_all(&plain).unwrap();
    let empty = f.project.parent().unwrap().join("vide");
    new_repository(&empty);

    let found = sources(&[plain, empty, f.project.join("src")]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].repository, f.project);
    assert_eq!(found[0].start_in, PathBuf::from("src"));
    assert_eq!(found[0].branch.as_deref(), Some("travail"));
    assert_eq!(found[0].branches[0], "travail");
    assert_eq!(found[0].branches.len(), 3);
    assert_eq!(found[0].uncommitted, 2);

    // A project that is a folder of its repository starts there.
    let copy = create(&f.root, &found[0], None, "Tâche", NOW).unwrap();
    assert_eq!(copy.working_folder(), copy.folder.join("src"));
    // What was not committed is not in it.
    assert_eq!(
        fs::read_to_string(copy.folder.join("src/app.txt")).unwrap(),
        "un\n"
    );
    // Two folders of one repository: the whole of it.
    let both = sources(&[f.project.join("src"), f.project.clone()]);
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].start_in, PathBuf::new());
}

#[test]
fn a_copy_starts_from_the_branch_picked() {
    let f = fixture();
    git(&f.project, &["switch", "--create", "v2"]);
    commit(&f.project, "v2.txt", "2\n", "Deux");
    git(&f.project, &["switch", "main"]);
    let source = f.source();
    let copy = create(&f.root, &source, Some("v2"), "Suite", NOW).unwrap();
    assert_eq!(copy.base, "v2");
    assert!(copy.folder.join("v2.txt").exists());

    assert_eq!(
        create(&f.root, &source, Some("--force"), "Suite", NOW),
        Err(IsolationError::UnknownBranch("--force".into()))
    );
    git(&f.project, &["switch", "--detach"]);
    assert_eq!(
        create(&f.root, &f.source(), None, "Suite", NOW),
        Err(IsolationError::NoCurrentBranch("atelier".into()))
    );
    assert!(create(&f.root, &f.source(), Some("main"), "Suite", NOW).is_ok());
}

#[cfg(unix)]
#[test]
fn a_hook_that_fails_does_not_lose_the_copy() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    let hook = f.project.join(".git/hooks/post-checkout");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nexit 3\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let copy = f.copy("Avec un hook");
    assert!(copy.folder.join("README.md").exists());
}

#[test]
fn a_copy_that_cannot_be_made_leaves_nothing() {
    let f = fixture();
    // The copies' folder is a file.
    fs::write(&f.root, "x").unwrap();
    let error = create(&f.root, &f.source(), None, "Tâche", NOW).unwrap_err();
    assert!(matches!(error, IsolationError::Folder(_)));
    assert!(!has_branch(&f.project, "mirador/tache"));
    assert_eq!(worktrees(&f.project).unwrap().len(), 1);
}

#[test]
fn the_work_goes_back_into_its_branch() {
    let f = fixture();
    let copy = f.copy("Deuxième écran");
    assert_eq!(
        integrate(&copy),
        Err(IsolationError::NothingToIntegrate("main".into()))
    );
    commit(&copy.folder, "src/ecran.txt", "écran\n", "Ajoute l'écran");
    fs::write(copy.folder.join("src/brouillon.txt"), "…\n").unwrap();
    assert_eq!(integrate(&copy), Err(IsolationError::CopyNotCommitted(1)));
    git(&copy.folder, &["add", "--all"]);
    git(&copy.folder, &["commit", "--message", "Brouillon"]);
    // The project moved on meanwhile: a real merge.
    commit(&f.project, "README.md", "Atelier, suite\n", "Suite");
    assert_eq!(state(&copy).unwrap().ahead, 2);
    assert_eq!(state(&copy).unwrap().behind, 1);

    assert_eq!(
        integrate(&copy),
        Ok(Integrated {
            commits: 2,
            base: "main".into()
        })
    );
    assert!(f.project.join("src/ecran.txt").exists());
    assert_eq!(
        fs::read_to_string(f.project.join("README.md")).unwrap(),
        "Atelier, suite\n"
    );
    assert_eq!(git(&f.project, &["status", "--porcelain"]), "");
    assert!(loss(&copy).unwrap().is_empty());
    // Integrated, it goes without a question, its branch too.
    assert_eq!(remove(&copy, None), Ok(Removed::default()));
    assert!(!copy.folder.exists());
    assert!(!has_branch(&f.project, &copy.branch));
    assert!(list(&f.root).is_empty());
}

#[test]
fn a_project_with_work_of_its_own_is_left_alone() {
    let f = fixture();
    let copy = f.copy("Tâche");
    commit(&copy.folder, "nouveau.txt", "copie\n", "Nouveau");
    fs::write(f.project.join("src/app.txt"), "en cours\n").unwrap();
    let before = f.picture();
    assert_eq!(
        integrate(&copy),
        Err(IsolationError::ProjectNotCommitted {
            files: 1,
            project: "atelier".into()
        })
    );
    assert_eq!(f.picture(), before);

    // A new file of the project's that the copy would write over: git refuses by itself.
    git(&f.project, &["checkout", "--", "src/app.txt"]);
    fs::write(f.project.join("nouveau.txt"), "projet\n").unwrap();
    let before = f.picture();
    assert!(matches!(integrate(&copy), Err(IsolationError::Git(_))));
    assert_eq!(f.picture(), before);
    assert_eq!(
        fs::read_to_string(f.project.join("nouveau.txt")).unwrap(),
        "projet\n"
    );
}

/// The copy and the project changed the same line.
fn with_a_conflict(f: &Fixture) -> IsolatedCopy {
    let copy = f.copy("Conflit");
    commit(&copy.folder, "src/app.txt", "copie\n", "Côté copie");
    commit(&f.project, "src/app.txt", "projet\n", "Côté projet");
    copy
}

#[test]
fn a_conflict_changes_nothing_and_is_said() {
    let f = fixture();
    let copy = with_a_conflict(&f);
    let before = f.picture();
    let conflict = IsolationError::Conflict {
        base: "main".into(),
        files: vec!["src/app.txt".into()],
    };
    assert_eq!(integrate(&copy), Err(conflict.clone()));
    assert_eq!(f.picture(), before);
    assert_eq!(
        conflict.to_string(),
        "Conflit avec main dans src/app.txt. Rien n’a été intégré. Fusionner main dans la copie pour le résoudre, puis intégrer à nouveau."
    );
    // A git that cannot tell beforehand: the merge is started, then undone.
    assert_eq!(merge(&f.project, "main", &copy.branch), Err(conflict));
    assert_eq!(f.picture(), before);
    assert!(!is_merging(&f.project));
    // The copy kept its work.
    assert_eq!(state(&copy).unwrap().ahead, 1);
}

#[test]
fn a_merge_of_the_users_is_never_undone() {
    let f = fixture();
    let copy = f.copy("Tâche");
    commit(&copy.folder, "nouveau.txt", "x\n", "Nouveau");
    git(&f.project, &["switch", "--create", "autre"]);
    commit(&f.project, "autre.txt", "x\n", "Autre");
    git(&f.project, &["switch", "main"]);
    // Going on, with nothing left to resolve.
    git(
        &f.project,
        &[
            "merge",
            "--no-ff",
            "--no-commit",
            "--strategy=ours",
            "autre",
        ],
    );
    assert_eq!(
        integrate(&copy),
        Err(IsolationError::AlreadyMerging("atelier".into()))
    );
    assert!(is_merging(&f.project));
}

#[test]
fn the_base_branch_must_be_open_somewhere() {
    let f = fixture();
    let copy = f.copy("Tâche");
    commit(&copy.folder, "nouveau.txt", "x\n", "Nouveau");
    git(&f.project, &["switch", "--create", "autre"]);
    let before = f.picture();
    assert_eq!(
        integrate(&copy),
        Err(IsolationError::BaseNotCheckedOut("main".into()))
    );
    assert_eq!(f.picture(), before);
    // In another worktree of the user's: there.
    let elsewhere = f.project.parent().unwrap().join("atelier-main");
    git(
        &f.project,
        &["worktree", "add", elsewhere.to_str().unwrap(), "main"],
    );
    assert!(integrate(&copy).is_ok());
    assert!(elsewhere.join("nouveau.txt").exists());
    assert_eq!(f.picture(), before);
}

#[test]
fn work_is_never_lost_without_a_yes() {
    let f = fixture();
    let copy = f.copy("Essai");
    commit(&copy.folder, "a.txt", "a\n", "Un");
    commit(&copy.folder, "b.txt", "b\n", "Deux");
    fs::write(copy.folder.join("a.txt"), "modifié\n").unwrap();
    fs::create_dir(copy.folder.join("neuf")).unwrap();
    fs::write(copy.folder.join("neuf/c.txt"), "c\n").unwrap();
    fs::write(copy.folder.join("neuf/d.txt"), "d\n").unwrap();

    let seen = loss(&copy).unwrap();
    assert_eq!(
        seen,
        Loss {
            uncommitted: 3,
            unmerged: 2
        }
    );
    let refusal = remove(&copy, None).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "3 fichiers non commités et 2 commits absents de main seront perdus."
    );
    // Work came in after the user read it: asked again.
    fs::write(copy.folder.join("e.txt"), "e\n").unwrap();
    assert!(matches!(
        remove(&copy, Some(seen)),
        Err(IsolationError::WouldLose(Loss { uncommitted: 4, .. }, _))
    ));
    assert!(copy.folder.join("neuf/c.txt").exists());

    let tip = branch_commit(&f.project, &copy.branch).unwrap();
    let removed = remove(&copy, Some(loss(&copy).unwrap())).unwrap();
    assert_eq!(removed.last_commit.as_deref(), Some(&tip[..10]));
    assert_eq!(removed.branch_kept, None);
    assert!(!copy.folder.exists());
    assert!(!has_branch(&f.project, &copy.branch));
    assert!(list(&f.root).is_empty());
}

#[test]
fn each_loss_has_its_sentence() {
    let sentence = |uncommitted, unmerged| {
        Loss {
            uncommitted,
            unmerged,
        }
        .sentence("main")
    };
    assert_eq!(sentence(1, 0), "1 fichier non commité sera perdu.");
    assert_eq!(sentence(0, 1), "1 commit absent de main sera perdu.");
    assert_eq!(sentence(0, 4), "4 commits absents de main seront perdus.");
    assert_eq!(
        sentence(1, 1),
        "1 fichier non commité et 1 commit absent de main seront perdus."
    );
}

#[test]
fn a_branch_of_the_agents_own_is_kept() {
    let f = fixture();
    let copy = f.copy("Essai");
    git(&copy.folder, &["switch", "--create", "refonte"]);
    commit(&copy.folder, "a.txt", "a\n", "Un");
    let now = state(&copy).unwrap();
    assert_eq!(now.branch.as_deref(), Some("refonte"));
    assert_eq!(now.ahead, 1);
    // Its commits stay on `refonte`: nothing is lost.
    assert!(loss(&copy).unwrap().is_empty());
    assert_eq!(integrate(&copy).unwrap().commits, 1);
    assert!(remove(&copy, None).is_ok());
    assert!(has_branch(&f.project, "refonte"));

    // Without a branch, they would be lost, and cannot be integrated.
    let copy = f.copy("Essai");
    git(&copy.folder, &["switch", "--detach"]);
    commit(&copy.folder, "b.txt", "b\n", "Deux");
    assert_eq!(loss(&copy).unwrap().unmerged, 1);
    assert_eq!(integrate(&copy), Err(IsolationError::CopyDetached));
}

#[test]
fn a_base_branch_gone_is_said() {
    let f = fixture();
    git(&f.project, &["branch", "livraison"]);
    let copy = create(&f.root, &f.source(), Some("livraison"), "Tâche", NOW).unwrap();
    commit(&copy.folder, "a.txt", "a\n", "Un");
    git(&f.project, &["branch", "--delete", "livraison"]);
    assert!(!state(&copy).unwrap().base_exists);
    assert_eq!(
        integrate(&copy),
        Err(IsolationError::UnknownBranch("livraison".into()))
    );
    assert_eq!(loss(&copy).unwrap().unmerged, 1);
}

#[test]
fn a_folder_deleted_by_hand_can_be_taken_off_the_list() {
    let f = fixture();
    let copy = f.copy("Tâche");
    commit(&copy.folder, "a.txt", "a\n", "Un");
    fs::remove_dir_all(&copy.folder).unwrap();
    let now = state(&copy).unwrap();
    assert!(!now.folder_exists);
    assert_eq!(now.ahead, 1);
    assert_eq!(integrate(&copy), Err(IsolationError::FolderMissing));
    // Its commits are still on its branch.
    let left = loss(&copy).unwrap();
    assert_eq!(left.unmerged, 1);
    assert!(remove(&copy, None).is_err());
    assert!(remove(&copy, Some(left)).is_ok());
    assert!(!has_branch(&f.project, &copy.branch));
    assert_eq!(worktrees(&f.project).unwrap().len(), 1);
    assert!(list(&f.root).is_empty());
}

#[test]
fn only_the_copies_mirador_made_are_listed() {
    let f = fixture();
    let copy = f.copy("Tâche");
    let theirs = copy.folder.parent().unwrap().join("a-la-main");
    git(
        &f.project,
        &["worktree", "add", "-b", "perso", theirs.to_str().unwrap()],
    );
    fs::write(theirs.with_extension("json"), "pas du JSON").unwrap();
    assert_eq!(list(&f.root), [copy]);
    assert!(list(&f.root.join("absent")).is_empty());
}

#[test]
fn the_files_of_a_task_are_its_copys_own() {
    let f = fixture();
    fs::write(f.project.join("local.txt"), "pas commité\n").unwrap();
    let outside = f.project.parent().unwrap().join("maquette.png");
    fs::write(&outside, "png").unwrap();
    let copy = f.copy("Tâche");
    let (mentions, joined) = files_in_copy(
        &copy,
        &copy.folder,
        &f.project,
        &[
            "src/app.txt".into(),
            "@src".into(),
            "local.txt".into(),
            "absent".into(),
        ],
        &[f.project.join("README.md"), outside.clone()],
    );
    assert_eq!(mentions, ["src/app.txt", "src", "absent"]);
    assert_eq!(
        joined,
        [
            f.project.join("local.txt"),
            copy.folder.join("README.md"),
            outside
        ]
    );
    // From a folder of the repository, what is outside it is joined.
    let (mentions_in_src, joined_in_src) = files_in_copy(
        &copy,
        &copy.folder.join("src"),
        &f.project,
        &["src/app.txt".into(), "README.md".into()],
        &[],
    );
    assert_eq!(mentions_in_src, ["app.txt"]);
    assert_eq!(joined_in_src, [copy.folder.join("README.md")]);
    // What is copied next to the work does not count as work.
    crate::chat_tools::compose::compose(
        &copy.working_folder(),
        "Va",
        &mentions,
        &joined,
        crate::chat_tools::compose::Cited::FromFolder,
    )
    .unwrap();
    assert!(copy.folder.join(".mirador/attachments").is_dir());
    assert!(loss(&copy).unwrap().is_empty());
    assert!(remove(&copy, None).is_ok());
}

#[test]
fn the_sessions_of_a_copy_stay_with_their_workspace() {
    let f = fixture();
    let workspace = Workspace {
        id: 7,
        key: f.project.to_string_lossy().into_owned(),
        name: "Atelier".into(),
        client: None,
        folders: vec![f.project.clone()],
        code_workspace: None,
        keywords: vec![],
        description: None,
        linear_team: None,
        linear_label: None,
        last_opened_at: None,
        status: WorkspaceStatus::Validated,
        sources: vec![],
        pinned: false,
        tags: vec![],
    };
    let workspaces = [workspace];
    let copy = f.copy("Tâche");
    let inside = copy.folder.join("src");
    assert_eq!(detect::attach(&workspaces, &inside), Some(7));
    assert_eq!(detect::project_folder(&inside), f.project);
    assert_eq!(
        detect::repository_of_worktree(&inside),
        f.project.join("src")
    );
    remove(&copy, None).unwrap();
    assert!(!inside.exists());
    assert_eq!(detect::attach(&workspaces, &inside), Some(7));
    // The folder that holds the copies is no copy.
    let holder = copy.folder.parent().unwrap();
    assert_eq!(detect::repository_of_worktree(holder), holder);
}

#[test]
fn a_session_at_work_holds_its_copy() {
    let f = fixture();
    let copy = f.copy("Tâche");
    commit(&copy.folder, "a.txt", "a\n", "Un");
    let inside = copy.folder.join("src");
    let elsewhere = session("autre", &f.project, SessionState::Running);
    let mut mine = session("s1", &inside, SessionState::Running);
    let shown = listed(copy.clone(), &[elsewhere.clone(), mine.clone()]);
    assert_eq!(shown.session.unwrap().session_id, "s1");
    assert_eq!(
        shown.cannot_integrate.as_deref(),
        Some("Une session travaille dans cette copie : attendre la fin de son tour.")
    );
    mine.state = SessionState::Idle;
    let shown = listed(copy, &[elsewhere, mine]);
    assert_eq!(shown.cannot_integrate, None);
    assert_eq!(shown.state.unwrap().0.ahead, 1);
}

// Preparation

/// The project ignores `.env` and `CLAUDE.local.md`, has them, commits `.env.example`, and
/// leaves `.env.local` neither committed nor ignored.
fn with_local_files(f: &Fixture) {
    commit(
        &f.project,
        ".gitignore",
        ".env\nCLAUDE.local.md\n",
        "Ignore",
    );
    commit(&f.project, ".env.example", "KEY=\n", "Exemple");
    fs::write(f.project.join(".env"), "KEY=secret\n").unwrap();
    fs::write(f.project.join(".env.local"), "KEY=local\n").unwrap();
    fs::write(f.project.join("CLAUDE.local.md"), "Mes notes\n").unwrap();
}

/// A project's command, as each system's shell reads it.
fn for_shell(sh: &str, cmd: &str) -> String {
    if cfg!(windows) { cmd } else { sh }.to_string()
}

fn prepared(
    copy: &IsolatedCopy,
    settings: config::CopySettings,
) -> std::result::Result<(), String> {
    prepare::start(copy, settings, NOW, Box::new(|| {}));
    prepare::wait(copy)
}

fn fresh(copy: &IsolatedCopy) -> IsolatedCopy {
    read_record(&record_path(&copy.folder)).unwrap()
}

#[test]
fn a_copy_takes_the_ignored_files_then_runs_the_project_s_commands() {
    let f = fixture();
    with_local_files(&f);
    let copy = create_with_ports(&f.root, &f.source(), None, "Tâche", NOW, 3).unwrap();
    let ports = copy.ports.unwrap();
    assert_eq!(ports.count, 3);
    let settings = config::CopySettings {
        setup: vec![
            for_shell(
                "echo \"$PORT $MIRADOR_PORT_COUNT $MIRADOR_BASE_BRANCH\" > port.txt",
                ">port.txt echo \"%PORT% %MIRADOR_PORT_COUNT% %MIRADOR_BASE_BRANCH%\"",
            ),
            for_shell(
                "printf 'étape\\r100%%\\n' && echo fini >&2",
                "echo 100%&& >&2 echo fini",
            ),
        ],
        ..config::CopySettings::default()
    };
    prepared(&copy, settings).unwrap();

    let read = |file: &str| fs::read_to_string(copy.folder.join(file)).ok();
    assert_eq!(read(".env").as_deref(), Some("KEY=secret\n"));
    assert_eq!(read("CLAUDE.local.md").as_deref(), Some("Mes notes\n"));
    // Committed: the copy's own; not ignored: left out, never committed by mistake there.
    assert_eq!(read(".env.example").as_deref(), Some("KEY=\n"));
    assert_eq!(read(".env.local"), None);
    // `cmd` keeps the quotes `sh` takes off.
    let written = read("port.txt").unwrap();
    assert_eq!(
        written.trim_end().trim_matches('"'),
        format!("{} 3 main", ports.first)
    );
    assert_eq!(written.contains('"'), cfg!(windows), "{written}");
    let log = fs::read_to_string(prepare::log_path(&copy)).unwrap();
    assert!(log.contains("Recopié : .env\n"), "{log}");
    assert!(log.contains(".env.local n'est pas ignoré par git"), "{log}");
    assert!(log.contains("100%\nfini\n"), "{log}");
    assert!(matches!(
        fresh(&copy).preparation,
        Some(Preparation::Ready { .. })
    ));
    assert_eq!(prepare::status(&fresh(&copy)), prepare::Status::Ready);
    // The next copy gets the next range.
    let next = create_with_ports(&f.root, &f.source(), None, "Autre", NOW, 3).unwrap();
    assert!(next.ports.unwrap().first > ports.last());
    // Removed: its log goes with it.
    remove(&copy, Some(loss(&copy).unwrap())).unwrap();
    assert!(!prepare::log_path(&copy).exists());
}

#[test]
fn a_command_that_fails_stops_the_preparation_and_says_so() {
    let f = fixture();
    let copy = f.copy("Tâche");
    let settings = config::CopySettings {
        setup: vec!["exit 3".into(), "touch jamais.txt".into()],
        ..config::CopySettings::default()
    };
    let error = prepared(&copy, settings).unwrap_err();
    assert_eq!(
        error,
        "La préparation de la copie a échoué : « exit 3 » a échoué (code 3)."
    );
    assert!(!copy.folder.join("jamais.txt").exists());
    let failed = prepare::Status::Failed("« exit 3 » a échoué (code 3).".into());
    assert_eq!(prepare::status(&fresh(&copy)), failed);
    assert_eq!(prepare::wait(&fresh(&copy)).unwrap_err(), error);
    assert!(copy.folder.is_dir(), "kept, to see what happened");
}

#[test]
fn a_preparation_stops_on_the_user_s_word() {
    let long = for_shell(
        "echo commence; sleep 30",
        "echo commence&& ping -n 30 127.0.0.1 >nul",
    );
    let f = fixture();
    let copy = f.copy("Tâche");
    let settings = config::CopySettings {
        setup: vec![long.clone()],
        ..config::CopySettings::default()
    };
    prepare::start(&copy, settings, NOW, Box::new(|| {}));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match prepare::status(&copy) {
            prepare::Status::Running { step, last_line } if last_line == "commence" => {
                assert_eq!(step, long);
                break;
            }
            _ => assert!(Instant::now() < deadline, "never started"),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let asked = Instant::now();
    assert!(prepare::cancel(&copy.folder));
    assert_eq!(
        prepare::wait(&copy).unwrap_err(),
        "La préparation de la copie a été arrêtée."
    );
    assert!(asked.elapsed() < Duration::from_secs(5));
    assert_eq!(prepare::status(&fresh(&copy)), prepare::Status::Stopped);
}

#[test]
fn a_preparation_whose_mirador_quit_is_stopped() {
    let f = fixture();
    let mut copy = f.copy("Tâche");
    // Not this process, and gone.
    copy.preparation = Some(Preparation::Running {
        started_at: NOW,
        owner: u32::MAX - 1,
    });
    assert_eq!(prepare::status(&copy), prepare::Status::Stopped);
    assert!(prepare::wait(&copy).is_err());
    copy.preparation = None;
    assert_eq!(prepare::status(&copy), prepare::Status::Ready);
}

#[test]
fn the_teardown_runs_in_the_copy_and_says_when_it_fails() {
    let f = fixture();
    let mut copy = f.copy("Tâche");
    let done = f.project.parent().unwrap().join("nettoyée.txt");
    // The copy keeps the teardown it was prepared with.
    let settings = config::CopySettings {
        teardown: vec![for_shell(
            &format!("pwd > '{}'", done.display()),
            &format!("cd > \"{}\"", done.display()),
        )],
        ..config::CopySettings::default()
    };
    prepared(&copy, settings).unwrap();
    copy = fresh(&copy);
    assert_eq!(copy.teardown.len(), 1);
    prepare::teardown(&copy).unwrap();
    assert_eq!(
        fs::read_to_string(&done).unwrap().trim(),
        copy.folder.to_string_lossy()
    );
    copy.teardown = vec!["exit 1".into()];
    assert_eq!(
        prepare::teardown(&copy).unwrap_err(),
        "« exit 1 » a échoué (code 1)."
    );
}

#[test]
fn a_project_folder_takes_its_own_ignored_files_too() {
    let f = fixture();
    commit(&f.project, ".gitignore", ".env\n", "Ignore");
    fs::write(f.project.join("src/.env"), "KEY=src\n").unwrap();
    let source = sources(&[f.project.join("src")]).remove(0);
    let copy = create(&f.root, &source, None, "Tâche", NOW).unwrap();
    prepared(&copy, config::CopySettings::default()).unwrap();
    assert_eq!(
        fs::read_to_string(copy.folder.join("src/.env")).unwrap(),
        "KEY=src\n"
    );
}

#[test]
fn a_session_in_a_copy_gets_its_ports() {
    let f = fixture();
    let root = f.root.clone();
    let copy = create_with_ports(&root, &f.source(), None, "Tâche", NOW, 10).unwrap();
    let env = prepare::environment(&copy);
    let port = copy.ports.unwrap().first.to_string();
    assert!(env.contains(&("PORT".into(), port.clone())));
    assert!(env.contains(&("MIRADOR_PORT".into(), port)));
    assert!(env.contains(&(
        "MIRADOR_PROJECT_PATH".into(),
        f.project.to_string_lossy().into_owned()
    )));
    assert!(env.contains(&("MIRADOR_TASK".into(), "tache".into())));
}
