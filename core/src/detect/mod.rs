//! Builds the workspace registry from what the tools already record: the editors' recent
//! lists, the folders Claude Code ran in, and the code folders set in the settings. Everything is
//! read-only; editor databases are copied before being read.
//!
//! Merging rules (docs/decisions.md, « Détection des workspaces »): workspaces follow what the
//! user opens in the editor, not the git repositories.
//! - paths are deduplicated, worktrees go to their repository;
//! - a `.code-workspace` takes the folders it lists;
//! - a folder opened in the editor is a workspace, even when it only holds other projects; it
//!   takes what was only found elsewhere inside it (Claude Code sessions, code folders),
//!   repositories included, and lists the repositories inside it;
//! - a folder opened alone inside another opened one stays a workspace of its own; sessions go
//!   to the narrowest workspace (see [`attach`]);
//! - outside opened folders: a plain folder that only holds other workspaces (`~/Code`) is not a
//!   workspace, and a folder inside another one stays separate only if it is a repository;
//! - the home folder, the code folders of the settings and the ignored folders never are.

pub mod claude;
pub mod editors;
pub mod manifest;
pub mod scan;

use crate::model::Workspace;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SightingKind {
    Folder,
    CodeWorkspace,
}

/// One place where a folder or a `.code-workspace` was seen.
#[derive(Debug, Clone, PartialEq)]
pub struct Sighting {
    pub path: PathBuf,
    pub kind: SightingKind,
    /// `cursor`, `vscode`, `claude` or `scan`.
    pub source: String,
    /// Last time it was used, when the source tells.
    pub seen_at: Option<i64>,
    /// Position in an editor's "Open Recent" list (0 = most recent).
    pub editor_rank: Option<usize>,
}

/// A workspace proposed by detection, before the user validates it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Candidate {
    /// The `.code-workspace` file, else the folder.
    pub key: PathBuf,
    pub name: String,
    pub client: Option<String>,
    pub folders: Vec<PathBuf>,
    pub code_workspace: Option<PathBuf>,
    pub keywords: Vec<String>,
    pub description: Option<String>,
    pub linear_team: Option<String>,
    pub linear_label: Option<String>,
    pub last_opened_at: Option<i64>,
    pub sources: BTreeSet<String>,
    pub editor_rank: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct DetectConfig {
    pub home: PathBuf,
    /// (source name, editor folder), e.g. ("cursor", ~/Library/Application Support/Cursor).
    pub editors: Vec<(String, PathBuf)>,
    pub claude_home: PathBuf,
    pub claude_json: PathBuf,
    /// Codex's folder, for its sessions (`codex`); empty: none.
    pub codex_home: PathBuf,
    pub scan_roots: Vec<PathBuf>,
    /// Folders never proposed, nor anything inside them (temporary folders, Mirador's data).
    pub ignored: Vec<PathBuf>,
    /// Folders never proposed themselves, though a project inside them may be: the one-off
    /// folders and the scratch folder (`one_off`).
    pub excluded: Vec<PathBuf>,
}

impl DetectConfig {
    /// The current user's editors and Claude Code, plus the given code folders.
    pub fn for_current_user(scan_roots: Vec<PathBuf>) -> Self {
        let mut ignored = vec![
            std::env::temp_dir(),
            PathBuf::from("/tmp"),
            PathBuf::from("/var/folders"),
            crate::paths::data_dir(),
        ];
        if let Some(cache) = dirs::cache_dir() {
            ignored.push(cache);
        }
        Self {
            home: crate::paths::home(),
            editors: editors::default_editors(),
            claude_home: crate::paths::claude_home(),
            claude_json: crate::paths::claude_json(),
            codex_home: crate::codex::home(),
            scan_roots,
            ignored,
            excluded: Vec::new(),
        }
    }

    fn editor_sources(&self) -> BTreeSet<&str> {
        self.editors.iter().map(|(name, _)| name.as_str()).collect()
    }
}

pub fn detect(config: &DetectConfig) -> Vec<Candidate> {
    let mut sightings = Vec::new();
    for (source, dir) in &config.editors {
        sightings.extend(editors::sightings(source, dir));
    }
    sightings.extend(claude::sightings(&config.claude_home, &config.claude_json));
    sightings.extend(scan::sightings(&config.scan_roots));
    merge(sightings, config)
}

#[derive(Debug, Clone)]
struct Entry {
    kind: SightingKind,
    /// This very path was opened in an editor (not only found inside something opened).
    opened: bool,
    sources: BTreeSet<String>,
    seen_at: Option<i64>,
    editor_rank: Option<usize>,
    /// Folders of a `.code-workspace`; the folder itself otherwise.
    folders: Vec<PathBuf>,
}

impl Entry {
    fn absorb(&mut self, other: &Entry) {
        self.sources.extend(other.sources.iter().cloned());
        self.seen_at = self.seen_at.max(other.seen_at);
        self.editor_rank = match (self.editor_rank, other.editor_rank) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
}

pub fn merge(sightings: Vec<Sighting>, config: &DetectConfig) -> Vec<Candidate> {
    let ignored = IgnoreList::new(config);
    let editor_sources = config.editor_sources();
    let mut entries: BTreeMap<PathBuf, Entry> = BTreeMap::new();
    for s in sightings {
        let Some(path) = normalize(&s.path, s.kind, &ignored) else {
            continue;
        };
        let sighting = Entry {
            kind: s.kind,
            opened: editor_sources.contains(s.source.as_str()),
            sources: BTreeSet::from([s.source.clone()]),
            seen_at: s.seen_at,
            editor_rank: s.editor_rank,
            folders: Vec::new(),
        };
        entries
            .entry(path)
            .and_modify(|e| {
                e.opened |= sighting.opened;
                e.absorb(&sighting);
            })
            .or_insert(sighting);
    }

    // A .code-workspace lists its folders; one with no local folder is dropped.
    entries.retain(|path, entry| {
        entry.folders = match entry.kind {
            SightingKind::Folder => vec![path.clone()],
            SightingKind::CodeWorkspace => manifest::code_workspace_folders(path)
                .into_iter()
                .filter_map(|f| crate::paths::canonical(f).ok())
                .filter(|f| f.is_dir() && !ignored.contains(f))
                .collect(),
        };
        !entry.folders.is_empty()
    });

    // The .code-workspace takes the folders it lists (most recent workspace first).
    let mut code_workspaces: Vec<(PathBuf, Vec<PathBuf>, Option<i64>)> = entries
        .iter()
        .filter(|(_, e)| e.kind == SightingKind::CodeWorkspace)
        .map(|(p, e)| (p.clone(), e.folders.clone(), e.seen_at))
        .collect();
    code_workspaces.sort_by_key(|w| std::cmp::Reverse(w.2));
    let folders: Vec<PathBuf> = entries
        .iter()
        .filter(|(_, e)| e.kind == SightingKind::Folder)
        .map(|(p, _)| p.clone())
        .collect();
    for folder in folders {
        let owner = code_workspaces
            .iter()
            .find(|(_, ws_folders, _)| ws_folders.iter().any(|f| folder.starts_with(f)));
        if let Some((ws_path, _, _)) = owner {
            absorb_into(&mut entries, &folder, ws_path);
        }
    }

    // A folder opened in the editor takes what was only found elsewhere inside it (Claude Code
    // sessions, code folders, repositories included); the deepest opened folder wins.
    let opened: Vec<PathBuf> = entries
        .iter()
        .filter(|(_, e)| e.kind == SightingKind::Folder && e.opened)
        .map(|(p, _)| p.clone())
        .collect();
    let found_elsewhere: Vec<PathBuf> = entries
        .iter()
        .filter(|(_, e)| !e.opened)
        .map(|(p, _)| p.clone())
        .collect();
    for path in found_elsewhere {
        let folders = &entries[&path].folders;
        let owner = opened
            .iter()
            .filter(|o| folders.iter().all(|f| f.starts_with(o)))
            .max_by_key(|o| o.components().count());
        if let Some(owner) = owner {
            absorb_into(&mut entries, &path, owner);
        }
    }

    // Outside opened folders, a plain folder that holds other workspaces is a container.
    let all_folders: Vec<PathBuf> = entries.values().flat_map(|e| e.folders.clone()).collect();
    entries.retain(|path, entry| {
        entry.kind != SightingKind::Folder
            || entry.opened
            || manifest::has_project_marker(path)
            || !all_folders.iter().any(|f| f != path && f.starts_with(path))
    });

    // Outside opened folders, a folder inside another stays separate only if it is a repository
    // (an opened one always does).
    let folders: Vec<PathBuf> = entries
        .iter()
        .filter(|(_, e)| e.kind == SightingKind::Folder)
        .map(|(p, _)| p.clone())
        .collect();
    for inner in folders.iter().rev() {
        let Some(outer) = folders
            .iter()
            .filter(|o| *o != inner && inner.starts_with(o) && entries.contains_key(*o))
            .max_by_key(|o| o.components().count())
        else {
            continue;
        };
        if !entries[inner].opened && !inner.join(".git").exists() {
            absorb_into(&mut entries, inner, outer);
        }
    }

    // An opened folder that is not a repository lists the repositories inside it, after itself.
    for (path, entry) in entries.iter_mut() {
        if entry.kind == SightingKind::Folder && entry.opened && !path.join(".git").exists() {
            entry.folders.extend(inner_repositories(path, &ignored));
        }
    }

    let mut candidates: Vec<Candidate> = entries
        .into_iter()
        .map(|(path, entry)| build_candidate(path, entry, config))
        .collect();
    candidates.sort_by(|a, b| {
        b.last_opened_at
            .cmp(&a.last_opened_at)
            .then(
                a.editor_rank
                    .unwrap_or(usize::MAX)
                    .cmp(&b.editor_rank.unwrap_or(usize::MAX)),
            )
            .then(a.name.cmp(&b.name))
    });
    candidates
}

/// Moves `path`'s sources and dates into `owner` and drops `path`.
fn absorb_into(entries: &mut BTreeMap<PathBuf, Entry>, path: &Path, owner: &Path) {
    let absorbed = entries.remove(path).expect("absorbed entry exists");
    entries
        .get_mut(owner)
        .expect("owner entry exists")
        .absorb(&absorbed);
}

/// How deep an opened folder's repositories are listed (`commissions/backend`, `group/sub/repo`).
const OPENED_FOLDER_DEPTH: usize = 2;

/// The git repositories inside an opened folder, worktrees left out, sorted.
fn inner_repositories(dir: &Path, ignored: &IgnoreList) -> Vec<PathBuf> {
    let mut repos: Vec<PathBuf> = scan::repositories(dir, OPENED_FOLDER_DEPTH)
        .into_iter()
        .filter_map(|p| crate::paths::canonical(p).ok())
        .filter(|p| p != dir && p.starts_with(dir) && !ignored.contains(p))
        .collect();
    repos.sort();
    repos.dedup();
    repos
}

fn build_candidate(path: PathBuf, entry: Entry, config: &DetectConfig) -> Candidate {
    let is_workspace_file = entry.kind == SightingKind::CodeWorkspace;
    let fallback_name = if is_workspace_file {
        path.file_stem()
    } else {
        path.file_name()
    }
    .map(|n| n.to_string_lossy().into_owned())
    .unwrap_or_else(|| path.to_string_lossy().into_owned());

    let (description, mut keywords) = if is_workspace_file {
        let names = entry
            .folders
            .iter()
            .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        (None, names)
    } else {
        let found = manifest::describe(&path);
        (found.description, found.keywords)
    };
    let own = if is_workspace_file {
        path.parent().and_then(manifest::mirador_json)
    } else {
        manifest::mirador_json(&path)
    };
    let own = own.unwrap_or_default();
    keywords.extend(own.keywords);
    keywords.sort();
    keywords.dedup();

    Candidate {
        name: own.name.unwrap_or(fallback_name),
        client: own.client.or_else(|| guess_client(&path, config)),
        code_workspace: is_workspace_file.then(|| path.clone()),
        folders: entry.folders,
        keywords,
        description: own.description.or(description),
        linear_team: own.linear.as_ref().and_then(|l| l.team.clone()),
        linear_label: own.linear.as_ref().and_then(|l| l.label.clone()),
        last_opened_at: entry.seen_at,
        sources: entry.sources,
        editor_rank: entry.editor_rank,
        key: path,
    }
}

/// Folder names too generic to be a client (`~/Code/app` has no client "Code").
const GENERIC_PARENTS: &[&str] = &[
    "code",
    "codes",
    "projects",
    "projets",
    "project",
    "dev",
    "developer",
    "development",
    "src",
    "source",
    "sources",
    "repos",
    "repositories",
    "git",
    "github",
    "gitlab",
    "workspace",
    "workspaces",
    "documents",
    "desktop",
    "bureau",
    "work",
    "sites",
    "apps",
];

/// The parent folder's name, when it is not a generic one, a scan root or the home folder.
fn guess_client(path: &Path, config: &DetectConfig) -> Option<String> {
    let parent = path.parent()?;
    let canonical = |p: &Path| crate::paths::canonical(p).unwrap_or_else(|_| p.to_path_buf());
    if parent == canonical(&config.home)
        || parent.parent().is_none()
        || config.scan_roots.iter().any(|r| canonical(r) == parent)
    {
        return None;
    }
    let name = parent.file_name()?.to_string_lossy().into_owned();
    (!GENERIC_PARENTS.contains(&name.to_lowercase().as_str())).then_some(name)
}

/// Paths never proposed. Compared after canonicalization (`/tmp` is `/private/tmp` on macOS).
struct IgnoreList {
    prefixes: Vec<PathBuf>,
    exact: Vec<PathBuf>,
}

impl IgnoreList {
    fn new(config: &DetectConfig) -> Self {
        let canonical = |p: &PathBuf| crate::paths::canonical(p).unwrap_or_else(|_| p.clone());
        let mut prefixes: Vec<PathBuf> = config.ignored.iter().map(canonical).collect();
        prefixes.push(canonical(&config.claude_home));
        // A code folder of the settings holds projects: it never is one, even opened.
        let mut exact: Vec<PathBuf> = config.scan_roots.iter().map(canonical).collect();
        exact.push(canonical(&config.home));
        // A one-off folder holds no project of its own.
        exact.extend(config.excluded.iter().map(canonical));
        Self { prefixes, exact }
    }

    fn contains(&self, path: &Path) -> bool {
        path.parent().is_none()
            || self.exact.iter().any(|p| p == path)
            || self.prefixes.iter().any(|p| path.starts_with(p))
    }
}

fn normalize(path: &Path, kind: SightingKind, ignored: &IgnoreList) -> Option<PathBuf> {
    let path = crate::paths::canonical(repository_of_worktree(path)).ok()?;
    let path = main_repository_of_git_worktree(&path).unwrap_or(path);
    let fits = match kind {
        SightingKind::Folder => path.is_dir(),
        SightingKind::CodeWorkspace => {
            path.is_file() && path.extension().is_some_and(|e| e == "code-workspace")
        }
    };
    (fits && !ignored.contains(&path)).then_some(path)
}

/// In the folder holding a repository's isolated copies (`isolation`): the repository's path.
pub const COPIES_MARKER: &str = ".mirador-repository";

/// `<repo>/.claude/worktrees/<name>/…` belongs to `<repo>`, and so does a folder beside a
/// [`COPIES_MARKER`] naming it, even once that copy is removed.
pub fn repository_of_worktree(path: &Path) -> PathBuf {
    let components: Vec<Component> = path.components().collect();
    let end = (0..components.len().saturating_sub(1))
        .find(|&i| {
            components[i].as_os_str() == ".claude" && components[i + 1].as_os_str() == "worktrees"
        })
        .unwrap_or(components.len());
    let path: PathBuf = components[..end].iter().collect();
    repository_of_isolated_copy(&path).unwrap_or(path)
}

/// `<copies>/<name>/src` is `<repo>/src`, `<repo>` written in `<copies>/.mirador-repository`.
fn repository_of_isolated_copy(path: &Path) -> Option<PathBuf> {
    path.ancestors().skip(1).find_map(|copies| {
        let text = std::fs::read_to_string(copies.join(COPIES_MARKER)).ok()?;
        let mut inside = path.strip_prefix(copies).ok()?.components();
        inside.next()?;
        let repository = Path::new(text.lines().next()?);
        Some(inside.fold(repository.to_path_buf(), |to, part| to.join(part)))
    })
}

/// A path inside a git worktree (`git worktree add`), mapped to the same place in the main
/// repository: the worktree's `.git` is a file whose `gitdir:` points into
/// `<repository>/.git/worktrees/<name>`. `None` when the path is not in such a worktree (a
/// plain repository, a submodule, or no repository). `path` must be canonical.
pub fn main_repository_of_git_worktree(path: &Path) -> Option<PathBuf> {
    let root = path.ancestors().find(|dir| dir.join(".git").exists())?;
    let text = std::fs::read_to_string(root.join(".git")).ok()?;
    let gitdir = text.lines().find_map(|line| line.strip_prefix("gitdir:"))?;
    let gitdir = crate::paths::canonical(root.join(gitdir.trim())).ok()?;
    // <repository>/.git/worktrees/<name>
    let worktrees = gitdir.parent()?;
    let dot_git = worktrees.parent()?;
    if worktrees.file_name()? != "worktrees" || dot_git.file_name()? != ".git" {
        return None;
    }
    let repository = dot_git.parent()?;
    Some(repository.join(path.strip_prefix(root).ok()?))
}

/// The folder to make a workspace of for a session that has none (« Créer un workspace pour ce
/// dossier »): its git repository (the main one for a worktree), else the folder itself.
pub fn project_folder(cwd: &Path) -> PathBuf {
    let cwd = repository_of_worktree(cwd);
    let cwd = crate::paths::canonical(&cwd).unwrap_or(cwd);
    let cwd = main_repository_of_git_worktree(&cwd).unwrap_or(cwd);
    let home =
        crate::paths::canonical(crate::paths::home()).unwrap_or_else(|_| crate::paths::home());
    cwd.ancestors()
        .take_while(|dir| *dir != home)
        .find(|dir| dir.join(".git").exists())
        .map_or(cwd.clone(), Path::to_path_buf)
}

/// The workspace a session belongs to: the one with the deepest folder that contains its working
/// directory, whole path components only (`/a/back` does not contain `/a/backend`). When two
/// workspaces share that folder (an opened folder lists a repository also opened alone), the
/// narrower one wins: the one whose top folder is deepest.
pub fn attach(workspaces: &[Workspace], cwd: &Path) -> Option<i64> {
    let cwd = repository_of_worktree(cwd);
    let cwd = crate::paths::canonical(&cwd).unwrap_or(cwd);
    let cwd = main_repository_of_git_worktree(&cwd).unwrap_or(cwd);
    let depth = |folder: &PathBuf| folder.components().count();
    workspaces
        .iter()
        .filter(|w| w.status != crate::model::WorkspaceStatus::Ignored)
        .filter_map(|w| {
            let matched = w
                .folders
                .iter()
                .filter(|f| cwd.starts_with(f))
                .map(depth)
                .max()?;
            let top = w.folders.iter().map(depth).min()?;
            Some(((matched, top), w.id))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::WorkspaceStatus;
    use std::fs;

    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        config: DetectConfig,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::paths::canonical(dir.path()).unwrap();
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let config = DetectConfig {
            home: home.clone(),
            editors: vec![("cursor".into(), root.join("cursor"))],
            claude_home: home.join(".claude"),
            claude_json: home.join(".claude.json"),
            codex_home: PathBuf::new(),
            scan_roots: vec![],
            ignored: vec![root.join("ignored")],
            excluded: vec![],
        };
        Fixture {
            _dir: dir,
            root,
            config,
        }
    }

    fn mkdir(path: &Path) -> PathBuf {
        fs::create_dir_all(path).unwrap();
        path.to_path_buf()
    }

    fn seen(path: &Path, kind: SightingKind, source: &str, at: Option<i64>) -> Sighting {
        Sighting {
            path: path.to_path_buf(),
            kind,
            source: source.into(),
            seen_at: at,
            editor_rank: None,
        }
    }

    #[test]
    fn dedupes_and_drops_containers_temp_and_home() {
        let f = fixture();
        let code = mkdir(&f.config.home.join("Code"));
        let app = mkdir(&code.join("app"));
        fs::write(
            app.join("package.json"),
            r#"{"description": "Boutique en ligne", "keywords": ["shop"]}"#,
        )
        .unwrap();
        let other = mkdir(&code.join("Client/other"));
        mkdir(&other.join(".git"));
        let ignored = mkdir(&f.root.join("ignored/tmp-session"));

        let candidates = merge(
            vec![
                seen(&app, SightingKind::Folder, "cursor", Some(10)),
                seen(&app, SightingKind::Folder, "claude", Some(30)),
                seen(&other, SightingKind::Folder, "claude", Some(20)),
                seen(&code, SightingKind::Folder, "claude", None),
                seen(&f.config.home, SightingKind::Folder, "claude", None),
                seen(&ignored, SightingKind::Folder, "claude", None),
                seen(
                    &f.root.join("missing"),
                    SightingKind::Folder,
                    "cursor",
                    None,
                ),
            ],
            &f.config,
        );
        let names: Vec<&str> = candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["app", "other"]);
        assert_eq!(candidates[0].last_opened_at, Some(30));
        assert_eq!(
            candidates[0].sources,
            BTreeSet::from(["claude".into(), "cursor".into()])
        );
        assert_eq!(
            candidates[0].description.as_deref(),
            Some("Boutique en ligne")
        );
        assert_eq!(candidates[0].keywords, vec!["shop"]);
        assert_eq!(candidates[0].client, None, "generic parent is not a client");
        assert_eq!(candidates[1].client.as_deref(), Some("Client"));
    }

    #[test]
    fn a_one_off_folder_is_never_proposed_but_a_project_inside_it_is() {
        let mut f = fixture();
        let scratch = mkdir(&f.config.home.join("Mirador"));
        let project = mkdir(&scratch.join("outil"));
        mkdir(&project.join(".git"));
        f.config.excluded = vec![scratch.clone()];
        let candidates = merge(
            vec![
                seen(&scratch, SightingKind::Folder, "cursor", Some(10)),
                seen(&project, SightingKind::Folder, "cursor", Some(20)),
            ],
            &f.config,
        );
        let names: Vec<&str> = candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["outil"]);
    }

    #[test]
    fn code_workspace_takes_its_folders() {
        let f = fixture();
        let group = mkdir(&f.config.home.join("Code/Group"));
        let a = mkdir(&group.join("a"));
        let b = mkdir(&group.join("b"));
        let alone = mkdir(&group.join("alone"));
        mkdir(&alone.join(".git"));
        let ws = group.join("group.code-workspace");
        fs::write(
            &ws,
            "{\n // comment\n \"folders\": [{\"path\": \"a\"}, {\"path\": \"b\"},],\n}",
        )
        .unwrap();

        let candidates = merge(
            vec![
                seen(&ws, SightingKind::CodeWorkspace, "cursor", Some(5)),
                seen(&a, SightingKind::Folder, "cursor", Some(50)),
                seen(&b.join("src"), SightingKind::Folder, "claude", None),
                seen(&alone, SightingKind::Folder, "cursor", None),
            ],
            &f.config,
        );
        assert_eq!(candidates.len(), 2);
        let group_ws = candidates.iter().find(|c| c.name == "group").unwrap();
        assert_eq!(group_ws.folders, vec![a.clone(), b.clone()]);
        assert_eq!(group_ws.code_workspace.as_deref(), Some(ws.as_path()));
        assert_eq!(group_ws.last_opened_at, Some(50));
        assert_eq!(group_ws.client.as_deref(), Some("Group"));
        assert!(candidates.iter().any(|c| c.name == "alone"));
    }

    #[test]
    fn nested_folders_merge_unless_repo_or_window() {
        let f = fixture();
        let repo = mkdir(&f.config.home.join("Code/repo"));
        mkdir(&repo.join(".git"));
        let sub = mkdir(&repo.join("packages/sub"));
        let window = mkdir(&repo.join("frontend"));
        let worktree = mkdir(&repo.join(".claude/worktrees/feature"));

        let candidates = merge(
            vec![
                seen(&repo, SightingKind::Folder, "claude", Some(1)),
                seen(&sub, SightingKind::Folder, "claude", Some(9)),
                seen(&window, SightingKind::Folder, "cursor", Some(2)),
                seen(&worktree, SightingKind::Folder, "claude", Some(7)),
            ],
            &f.config,
        );
        let names: Vec<&str> = candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["repo", "frontend"]);
        assert_eq!(candidates[0].last_opened_at, Some(9));
        assert_eq!(candidates[1].client.as_deref(), Some("repo"));
    }

    /// What the store would hold for these candidates, numbered from 1.
    fn registry(candidates: &[Candidate]) -> Vec<Workspace> {
        candidates
            .iter()
            .zip(1..)
            .map(|(c, id)| Workspace {
                id,
                key: c.key.to_string_lossy().into(),
                name: c.name.clone(),
                client: c.client.clone(),
                folders: c.folders.clone(),
                code_workspace: c.code_workspace.clone(),
                keywords: c.keywords.clone(),
                description: c.description.clone(),
                linear_team: None,
                linear_label: None,
                last_opened_at: c.last_opened_at,
                status: WorkspaceStatus::Suggested,
                sources: c.sources.iter().cloned().collect(),
                pinned: false,
                tags: Vec::new(),
            })
            .collect()
    }

    fn id_of(workspaces: &[Workspace], name: &str) -> Option<i64> {
        workspaces.iter().find(|w| w.name == name).map(|w| w.id)
    }

    #[test]
    fn an_opened_folder_is_one_workspace_with_its_repos() {
        let f = fixture();
        let code = mkdir(&f.config.home.join("Code"));
        let commissions = mkdir(&code.join("commissions"));
        let backend = mkdir(&commissions.join("backend"));
        mkdir(&backend.join(".git"));
        let frontend = mkdir(&commissions.join("frontend"));
        mkdir(&frontend.join(".git"));
        mkdir(&commissions.join("docs"));
        let elsewhere = mkdir(&code.join("terminal-only"));
        mkdir(&elsewhere.join(".git"));

        let candidates = merge(
            vec![
                seen(&commissions, SightingKind::Folder, "cursor", Some(10)),
                seen(&backend, SightingKind::Folder, "claude", Some(30)),
                seen(&backend.join("src"), SightingKind::Folder, "claude", None),
                seen(&frontend, SightingKind::Folder, "claude", Some(20)),
                seen(&elsewhere, SightingKind::Folder, "claude", Some(5)),
                seen(&code, SightingKind::Folder, "claude", None),
            ],
            &f.config,
        );
        let names: Vec<&str> = candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["commissions", "terminal-only"]);
        let one = &candidates[0];
        assert_eq!(one.key, commissions);
        assert_eq!(one.folders, vec![commissions.clone(), backend, frontend]);
        assert_eq!(one.code_workspace, None);
        assert_eq!(one.last_opened_at, Some(30));
        assert_eq!(
            one.sources,
            BTreeSet::from(["claude".into(), "cursor".into()])
        );
        let workspaces = registry(&candidates);
        assert_eq!(workspaces[0].open_target(), commissions);
    }

    #[test]
    fn a_container_opened_in_the_editor_is_a_workspace_unless_a_code_folder() {
        let mut f = fixture();
        let code = mkdir(&f.config.home.join("Code"));
        let group = mkdir(&code.join("Group"));
        let a = mkdir(&group.join("a"));
        mkdir(&a.join(".git"));
        let b = mkdir(&group.join("b"));
        mkdir(&b.join(".git"));
        let worktree = mkdir(&group.join("_worktrees/a-feature"));
        fs::write(
            worktree.join(".git"),
            "gitdir: ../../a/.git/worktrees/a-feature\n",
        )
        .unwrap();
        mkdir(&group.join("too/deep/repo/.git"));
        f.config.scan_roots = vec![code.clone()];

        let candidates = merge(
            vec![
                seen(&code, SightingKind::Folder, "cursor", None),
                seen(&group, SightingKind::Folder, "cursor", None),
                seen(&a, SightingKind::Folder, "cursor", None),
                seen(&b, SightingKind::Folder, "scan", None),
            ],
            &f.config,
        );
        let names: Vec<&str> = candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Group", "a"]);
        assert_eq!(candidates[0].folders, vec![group, a.clone(), b]);
        assert_eq!(candidates[1].folders, vec![a]);
    }

    #[test]
    fn a_repo_also_opened_alone_keeps_its_own_sessions() {
        let f = fixture();
        let commissions = mkdir(&f.config.home.join("Code/commissions"));
        let backend = mkdir(&commissions.join("backend"));
        mkdir(&backend.join(".git"));
        let frontend = mkdir(&commissions.join("frontend"));
        mkdir(&frontend.join(".git"));
        let feature = mkdir(&frontend.join("src/feature"));

        let candidates = merge(
            vec![
                seen(&commissions, SightingKind::Folder, "cursor", Some(10)),
                seen(&frontend, SightingKind::Folder, "cursor", Some(20)),
                seen(&feature, SightingKind::Folder, "claude", Some(40)),
                seen(&backend, SightingKind::Folder, "claude", Some(5)),
            ],
            &f.config,
        );
        let names: Vec<&str> = candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["frontend", "commissions"]);
        assert_eq!(candidates[0].folders, vec![frontend.clone()]);
        assert_eq!(candidates[0].last_opened_at, Some(40));
        assert_eq!(
            candidates[1].folders,
            vec![commissions.clone(), backend.clone(), frontend.clone()]
        );

        // Both orders of the registry give the same answer.
        let mut workspaces = registry(&candidates);
        for _ in 0..2 {
            let commissions_id = id_of(&workspaces, "commissions");
            let frontend_id = id_of(&workspaces, "frontend");
            assert_eq!(attach(&workspaces, &feature), frontend_id);
            assert_eq!(attach(&workspaces, &frontend), frontend_id);
            assert_eq!(attach(&workspaces, &backend.join("src")), commissions_id);
            assert_eq!(attach(&workspaces, &commissions), commissions_id);
            workspaces.reverse();
        }
    }

    #[test]
    fn mirador_json_overrides_detection() {
        let f = fixture();
        let app = mkdir(&f.config.home.join("Code/app"));
        fs::write(
            app.join("mirador.json"),
            r#"{"name": "Jalon — Portail", "client": "Jalon", "keywords": ["portail"], "linear": {"team": "JAL"}}"#,
        )
        .unwrap();
        let c = &merge(
            vec![seen(&app, SightingKind::Folder, "cursor", None)],
            &f.config,
        )[0];
        assert_eq!(c.name, "Jalon — Portail");
        assert_eq!(c.client.as_deref(), Some("Jalon"));
        assert_eq!(c.keywords, vec!["portail"]);
        assert_eq!(c.linear_team.as_deref(), Some("JAL"));
    }

    #[test]
    fn attach_picks_the_longest_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::paths::canonical(dir.path()).unwrap();
        let outer = mkdir(&root.join("outer"));
        let inner = mkdir(&outer.join("inner"));
        let deep = mkdir(&inner.join("src/deep"));
        let worktree = mkdir(&outer.join(".claude/worktrees/x"));
        let workspace = |id, folder: &Path| Workspace {
            id,
            key: folder.to_string_lossy().into(),
            name: String::new(),
            client: None,
            folders: vec![folder.to_path_buf()],
            code_workspace: None,
            keywords: vec![],
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Suggested,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        };
        let list = vec![workspace(1, &outer), workspace(2, &inner)];
        assert_eq!(attach(&list, &deep), Some(2));
        assert_eq!(attach(&list, &outer), Some(1));
        assert_eq!(attach(&list, &worktree), Some(1));
        assert_eq!(attach(&list, &root), None);

        // Whole path components: `back` does not contain `backend`.
        let back = mkdir(&root.join("a/back"));
        let backend = mkdir(&root.join("a/backend"));
        let list = vec![workspace(1, &back), workspace(2, &backend)];
        assert_eq!(attach(&list, &backend.join("src")), Some(2));
        assert_eq!(attach(&list, &back.join("src")), Some(1));
        assert_eq!(attach(&[workspace(1, &back)], &backend), None);

        // A git worktree (`git worktree add ../_worktrees/app-fix`) counts for its repository,
        // even inside an opened container folder; hiding a workspace hands its sessions over.
        let group = mkdir(&root.join("group"));
        let app = mkdir(&group.join("app"));
        mkdir(&app.join(".git/worktrees/app-fix"));
        let copy = mkdir(&group.join("_worktrees/app-fix"));
        fs::write(
            copy.join(".git"),
            "gitdir: ../../app/.git/worktrees/app-fix\n",
        )
        .unwrap();
        let src = mkdir(&copy.join("src"));
        assert_eq!(main_repository_of_git_worktree(&src), Some(app.join("src")));
        assert_eq!(main_repository_of_git_worktree(&app), None);
        // « Créer un workspace pour ce dossier » takes the repository, the main one for a copy.
        assert_eq!(project_folder(&src), app);
        assert_eq!(project_folder(&app.join("src/x")), app);
        let loose = mkdir(&root.join("loose/sub"));
        assert_eq!(project_folder(&loose), loose);
        let mut list = vec![workspace(1, &group), workspace(2, &app)];
        assert_eq!(attach(&list, &src), Some(2));
        list[1].status = WorkspaceStatus::Ignored;
        assert_eq!(attach(&list, &src), Some(1));
    }
}
