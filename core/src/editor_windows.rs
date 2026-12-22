//! Which editor window shows which workspace, from what the system tells about each window: its
//! title, and the file it shows when the system knows it (`AXDocument` on macOS).
//!
//! Used to put the right window in front (« Ouvrir dans Cursor »), to show a live thumbnail of
//! each window next to its workspace, and to type a follow-up message into the right window. The
//! rules live here so the Windows and Linux interface matches windows the same way.
//!
//! Cursor and VS Code title a window `${dirty}${activeEditorShort} — ${rootName}`, sometimes
//! followed by a profile and the app's name. The root name is the folder's name, or the
//! `.code-workspace` file's stem followed by « (Workspace) ». Examples seen on a Mac:
//! « Commissions », « file.rs — Commissions », « ● file.ts — nord-connect — Cursor »,
//! « Borne verticale mairie d… — atelier (Workspace) » (the active tab is a Claude Code session).

use crate::launcher::Editor;
use crate::model::Workspace;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// What the system tells about one editor window.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditorWindow {
    pub title: String,
    /// The file shown in the window, when the system knows it (absolute path).
    pub document_path: Option<PathBuf>,
    /// The editor titles its windows folder first (Antigravity: « mirador — main.rs »).
    pub folder_first: bool,
}

impl EditorWindow {
    pub fn titled(title: &str) -> Self {
        Self {
            title: title.to_string(),
            document_path: None,
            folder_first: false,
        }
    }
}

/// Points for each kind of match; 0 means the window does not show the workspace.
mod points {
    /// The window's document lives under one of the workspace's folders: this tells apart two
    /// windows whose titles look alike.
    pub const DOCUMENT: u32 = 100;
    /// The title's root name is the workspace's root name (its folder or `.code-workspace`).
    pub const ROOT: u32 = 20;
    /// Another part of the title is the root name (a profile name may follow it).
    pub const PART: u32 = 10;
    /// A part of the title is one of the workspace's other folders: that folder opened alone,
    /// with no workspace of its own.
    pub const SUBFOLDER: u32 = 4;
    /// The root name appears as a whole word somewhere in the title.
    pub const WORD: u32 = 2;
}

/// Suffixes the editor adds to a `.code-workspace` root name, lowercased.
const WORKSPACE_SUFFIXES: [&str; 2] = [" (workspace)", " (espace de travail)"];

/// App names an editor may put at the end of its titles, lowercased.
const APP_NAMES: [&str; 11] = [
    "cursor",
    "visual studio code",
    "visual studio code - insiders",
    "code",
    "code - oss",
    "vscodium",
    "windsurf",
    "kiro",
    "antigravity",
    "trae",
    "vs code",
];

/// The parts of a window title, lowercased and cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleParts {
    /// Every part, in order, the app name left out.
    pub parts: Vec<String>,
    /// The root name: the last part in the default title of VS Code and most forks, the first
    /// for an editor that puts the folder first.
    pub root: Option<String>,
    /// The root name came with « (Workspace) »: the window shows a `.code-workspace` file.
    pub root_is_workspace_file: bool,
}

/// Splits a title on the editor's separator (« — » on macOS, « - » elsewhere), drops the dirty
/// mark, the « (Workspace) » suffix, a remote suffix (« [SSH: host] ») and the app's name.
pub fn title_parts(title: &str) -> TitleParts {
    title_parts_ordered(title, false)
}

/// As [`title_parts`], for an editor that puts the folder first when `folder_first`.
pub fn title_parts_ordered(title: &str, folder_first: bool) -> TitleParts {
    let separator = [" — ", " – ", " - "]
        .into_iter()
        .find(|s| title.contains(s))
        .unwrap_or(" — ");
    let mut cleaned: Vec<(String, bool)> = title
        .split(separator)
        .map(clean_part)
        .filter(|(p, _)| !p.is_empty())
        .collect();
    while cleaned.len() > 1
        && cleaned
            .last()
            .is_some_and(|(p, _)| APP_NAMES.contains(&p.as_str()))
    {
        cleaned.pop();
    }
    if cleaned.len() == 1 && APP_NAMES.contains(&cleaned[0].0.as_str()) {
        // A window with nothing open (« Cursor »).
        cleaned.clear();
    }
    let root = if folder_first {
        cleaned.first()
    } else {
        cleaned.last()
    };
    TitleParts {
        root: root.map(|(p, _)| p.clone()),
        root_is_workspace_file: root.is_some_and(|(_, file)| *file),
        parts: cleaned.into_iter().map(|(p, _)| p).collect(),
    }
}

/// The part cleaned, and whether it carried « (Workspace) ».
fn clean_part(part: &str) -> (String, bool) {
    let mut text = part
        .trim()
        .trim_start_matches(['●', '•'])
        .trim()
        .to_lowercase();
    // « mirador [SSH: box] » : the remote is not part of the name.
    if text.ends_with(']') {
        if let Some(open) = text.rfind(" [") {
            text.truncate(open);
        }
    }
    let mut workspace_file = false;
    for suffix in WORKSPACE_SUFFIXES {
        if let Some(stripped) = text.strip_suffix(suffix) {
            text = stripped.to_string();
            workspace_file = true;
        }
    }
    (text.trim().to_string(), workspace_file)
}

/// What a window is matched against: a workspace, or the folder of a session outside every
/// workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTarget {
    pub id: i64,
    pub name: String,
    /// What the editor opens: the `.code-workspace` file, else the folder.
    pub root: PathBuf,
    /// `root` is a `.code-workspace` file (the title shows its stem and « (Workspace) »).
    pub is_workspace_file: bool,
    pub folders: Vec<PathBuf>,
}

impl From<&Workspace> for WindowTarget {
    fn from(workspace: &Workspace) -> Self {
        Self {
            id: workspace.id,
            name: workspace.name.clone(),
            root: workspace.open_target(),
            is_workspace_file: workspace.code_workspace.is_some(),
            folders: workspace.folders.clone(),
        }
    }
}

impl WindowTarget {
    /// A session outside every workspace: its folder alone, with the id
    /// [`FOLDER_TARGET_ID`], which never collides with a workspace's.
    pub fn folder(folder: &Path) -> Self {
        Self {
            id: FOLDER_TARGET_ID,
            name: folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            root: folder.to_path_buf(),
            is_workspace_file: false,
            folders: vec![folder.to_path_buf()],
        }
    }
}

/// The id of [`WindowTarget::folder`].
pub const FOLDER_TARGET_ID: i64 = -1;

/// The names a title may show for a target, lowercased: its root names (folder or
/// `.code-workspace` stem, and the workspace's own name), then its other folders' names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetNames {
    pub roots: HashSet<String>,
    pub subfolders: HashSet<String>,
}

pub fn target_names(target: &WindowTarget) -> TargetNames {
    let mut roots = HashSet::new();
    let root_name = if target.is_workspace_file {
        target.root.file_stem()
    } else {
        target.root.file_name()
    };
    if let Some(name) = root_name {
        roots.insert(name.to_string_lossy().to_lowercase());
    }
    roots.insert(target.name.trim().to_lowercase());
    roots.remove("");

    let mut subfolders: HashSet<String> = target
        .folders
        .iter()
        .filter_map(|f| f.file_name())
        .map(|n| n.to_string_lossy().to_lowercase())
        .filter(|n| !roots.contains(n))
        .collect();
    subfolders.remove("");
    TargetNames { roots, subfolders }
}

/// How well a window matches a target; 0 means not at all.
pub fn score(window: &EditorWindow, target: &WindowTarget) -> u32 {
    let mut total = 0;
    let shows_a_file_inside = window
        .document_path
        .as_deref()
        .is_some_and(|document| target.folders.iter().any(|f| is_under(document, f)));
    if shows_a_file_inside {
        total += points::DOCUMENT;
    }
    let names = target_names(target);
    let title = title_parts_ordered(&window.title, window.folder_first);
    if title.root.as_ref().is_some_and(|r| names.roots.contains(r)) {
        // « atelier (Workspace) » is the `.code-workspace` file, not a folder named atelier: a
        // folder of that name (or a workspace file shown without the suffix) scores less, so
        // two workspaces of the same name no longer tie and lose the window.
        total += if title.root_is_workspace_file == target.is_workspace_file {
            points::ROOT
        } else {
            points::PART
        };
    } else if title.parts.iter().any(|p| names.roots.contains(p)) {
        total += points::PART;
    } else if title.parts.iter().any(|p| names.subfolders.contains(p)) {
        total += points::SUBFOLDER;
    } else {
        let lowered = window.title.to_lowercase();
        if names.roots.iter().any(|name| contains_word(&lowered, name)) {
            total += points::WORD;
        }
    }
    total
}

/// The folder of `target` a window shows: the one holding its document, else the one named
/// like its title's root (or another part of its title).
fn shown_folder<'a>(window: &EditorWindow, target: &'a WindowTarget) -> Option<&'a PathBuf> {
    if let Some(document) = window.document_path.as_deref() {
        if let Some(folder) = target
            .folders
            .iter()
            .filter(|f| is_under(document, f))
            .max_by_key(|f| f.components().count())
        {
            return Some(folder);
        }
    }
    let title = title_parts_ordered(&window.title, window.folder_first);
    let named = |name: &str| {
        target.folders.iter().find(|f| {
            f.file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase() == name)
        })
    };
    title
        .root
        .as_deref()
        .and_then(named)
        .or_else(|| title.parts.iter().find_map(|p| named(p)))
}

/// Of targets that tie for a window, the one a session in the folder they all show belongs to
/// (`detect::attach`): the narrowest, whose top folder is deepest, then the one with fewer
/// folders. `None` when they show different folders (two folders of the same name) or are as
/// narrow as each other.
fn narrowest_showing_one_folder(
    window: &EditorWindow,
    targets: &[WindowTarget],
    tied: &[usize],
) -> Option<usize> {
    let folder = shown_folder(window, &targets[tied[0]])?;
    if !tied
        .iter()
        .all(|&k| shown_folder(window, &targets[k]) == Some(folder))
    {
        return None;
    }
    let rank = |k: usize| {
        let target = &targets[k];
        let top = target.folders.iter().map(|f| f.components().count()).min();
        (top, std::cmp::Reverse(target.folders.len()))
    };
    let best = tied.iter().copied().max_by_key(|&k| rank(k))?;
    let unique = tied.iter().filter(|&&k| rank(k) == rank(best)).count() == 1;
    unique.then_some(best)
}

/// For each window (same order), the workspace it shows, or `None`.
///
/// Each window goes to the workspace it matches best, and each workspace gets at most one
/// window: the best match, the front one on a tie (windows come front to back). A window that
/// matches two workspaces equally well goes to the one its sessions belong to when both list
/// the folder it shows (a folder opened alone, listed by a wide folder and by a narrower
/// workspace file), and to neither otherwise (two folders with the same name): no thumbnail is
/// better than a wrong one, and « Ouvrir dans Cursor » then opens the folder, which finds the
/// right window by itself.
pub fn assign(windows: &[EditorWindow], targets: &[WindowTarget]) -> Vec<Option<i64>> {
    let mut pairs: Vec<(u32, usize, usize)> = Vec::new();
    for (w, window) in windows.iter().enumerate() {
        for (k, target) in targets.iter().enumerate() {
            let points = score(window, target);
            if points > 0 {
                pairs.push((points, w, k));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));

    let mut result = vec![None; windows.len()];
    let mut window_done = vec![false; windows.len()];
    let mut workspace_done = vec![false; targets.len()];
    for &(points, w, k) in &pairs {
        if window_done[w] || workspace_done[k] {
            continue;
        }
        let mut tied: Vec<usize> = pairs
            .iter()
            .filter(|&&(p, w2, k2)| p == points && w2 == w && k2 != k && !workspace_done[k2])
            .map(|&(_, _, k2)| k2)
            .collect();
        window_done[w] = true;
        let chosen = if tied.is_empty() {
            Some(k)
        } else {
            tied.push(k);
            narrowest_showing_one_folder(&windows[w], targets, &tied)
        };
        if let Some(k) = chosen {
            workspace_done[k] = true;
            result[w] = Some(targets[k].id);
        }
    }
    result
}

/// The window showing the target `id` among `windows`, by [`assign`]; `None` when no window
/// shows it (the caller then opens the folder instead).
pub fn window_for(windows: &[EditorWindow], targets: &[WindowTarget], id: i64) -> Option<usize> {
    assign(windows, targets)
        .iter()
        .position(|found| *found == Some(id))
}

/// The folder a window shows when it is not its workspace's own window: one folder of a
/// `.code-workspace` opened alone (« nord-connect » of « Infra »). Opening the workspace would
/// open another window; opening this folder brings this one back. `None` for the
/// `.code-workspace`'s own window, for a workspace of a single folder, and when the title does
/// not name the folder.
pub fn folder_opened_alone<'a>(
    window: &EditorWindow,
    target: &'a WindowTarget,
) -> Option<&'a PathBuf> {
    if !target.is_workspace_file || target.folders.len() < 2 {
        return None;
    }
    let title = title_parts_ordered(&window.title, window.folder_first);
    if title.root_is_workspace_file {
        return None;
    }
    let root = title.root?;
    let stem = target
        .root
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase());
    if stem.as_deref() == Some(root.as_str()) || target.name.to_lowercase() == root {
        return None;
    }
    let folder = shown_folder(window, target)?;
    let name = folder.file_name()?.to_string_lossy().to_lowercase();
    (name == root).then_some(folder)
}

/// The editor's application identifier on macOS (from its `Info.plist`); empty when unknown.
pub fn macos_bundle_id(editor: &Editor) -> String {
    editor.bundle_id().unwrap_or_default().to_string()
}

/// The path in a window's document attribute: `AXDocument` on macOS holds a URL string
/// (« file:///Users/…/main.rs »), sometimes a plain path. A remote file gives `None`.
pub fn document_path(value: &str) -> Option<PathBuf> {
    match url::Url::parse(value) {
        // A one-letter scheme is a Windows drive (« C:\… »), not a URL.
        Ok(url) if url.scheme().len() > 1 => {
            if url.scheme() == "file" {
                url.to_file_path().ok()
            } else {
                None
            }
        }
        _ => Path::new(value).is_absolute().then(|| PathBuf::from(value)),
    }
}

fn is_under(path: &Path, folder: &Path) -> bool {
    if path.starts_with(folder) {
        return true;
    }
    // Symbolic links (`/tmp` and `/private/tmp` on macOS): compare the real paths.
    match (
        crate::paths::canonical(path),
        crate::paths::canonical(folder),
    ) {
        (Ok(path), Ok(folder)) => path.starts_with(folder),
        _ => false,
    }
}

/// Whether `word` appears in `text` with no name character on either side (letters, digits,
/// « - », « _ », « . »): « core » is not found in « mirador-core ».
fn contains_word(text: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let is_name = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || "-_.".contains(c));
    text.match_indices(word).any(|(start, found)| {
        let before = text[..start].chars().next_back();
        let after = text[start + found.len()..].chars().next();
        !is_name(before) && !is_name(after)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(
        id: i64,
        name: &str,
        folders: &[&str],
        code_workspace: Option<&str>,
    ) -> WindowTarget {
        let folders: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
        WindowTarget {
            id,
            name: name.to_string(),
            root: code_workspace
                .map(PathBuf::from)
                .unwrap_or_else(|| folders[0].clone()),
            is_workspace_file: code_workspace.is_some(),
            folders,
        }
    }

    fn commissions() -> WindowTarget {
        workspace(
            1,
            "Commissions",
            &[
                "/code/Commissions",
                "/code/Commissions/backend",
                "/code/Commissions/frontend",
            ],
            None,
        )
    }

    fn atelier() -> WindowTarget {
        workspace(
            2,
            "atelier",
            &["/code/atelier-vitrine", "/code/clarte-play"],
            Some("/code/atelier.code-workspace"),
        )
    }

    fn nord_connect() -> WindowTarget {
        workspace(3, "Nord Connect", &["/code/nord-connect"], None)
    }

    #[test]
    fn reads_the_editor_titles() {
        let parts = |t: &str| title_parts(t);
        assert_eq!(parts("Commissions").root.as_deref(), Some("commissions"));
        assert_eq!(
            parts("file.rs — Commissions").root.as_deref(),
            Some("commissions")
        );
        assert_eq!(
            parts("atelier (Workspace)").root.as_deref(),
            Some("atelier")
        );
        let dirty = parts("● file.ts — nord-connect — Cursor");
        assert_eq!(dirty.parts, vec!["file.ts", "nord-connect"]);
        assert_eq!(dirty.root.as_deref(), Some("nord-connect"));
        assert_eq!(
            parts("Borne verticale mairie d… — atelier (Workspace)")
                .root
                .as_deref(),
            Some("atelier")
        );
        assert_eq!(
            parts("main.rs - mirador [SSH: box] - Visual Studio Code")
                .root
                .as_deref(),
            Some("mirador")
        );
        assert_eq!(parts("Cursor").root, None);
        assert_eq!(parts("").root, None);
    }

    #[test]
    fn root_names_come_from_the_folder_or_the_workspace_file() {
        let names = target_names(&atelier());
        assert!(names.roots.contains("atelier"));
        assert!(names.subfolders.contains("atelier-vitrine"));
        let names = target_names(&nord_connect());
        assert!(names.roots.contains("nord-connect"));
        assert!(names.roots.contains("nord connect"));
        let names = target_names(&commissions());
        assert_eq!(names.roots, HashSet::from(["commissions".to_string()]));
        assert!(names.subfolders.contains("frontend"));
    }

    #[test]
    fn scores_each_kind_of_match() {
        let c = commissions();
        assert_eq!(
            score(&EditorWindow::titled("file.rs — Commissions"), &c),
            20
        );
        assert_eq!(score(&EditorWindow::titled("Commissions — Perso"), &c), 10);
        assert_eq!(score(&EditorWindow::titled("App.vue — frontend"), &c), 4);
        assert_eq!(score(&EditorWindow::titled("notes Commissions v2"), &c), 2);
        assert_eq!(score(&EditorWindow::titled("commissions-api"), &c), 0);
        let with_document = EditorWindow {
            title: "file.rs — Commissions".into(),
            document_path: Some(PathBuf::from("/code/Commissions/backend/src/main.rs")),
            folder_first: false,
        };
        assert_eq!(score(&with_document, &c), 120);
        assert_eq!(
            score(&EditorWindow::titled("atelier (Workspace)"), &atelier()),
            20
        );
        assert_eq!(
            score(
                &EditorWindow::titled("● file.ts — nord-connect — Cursor"),
                &nord_connect()
            ),
            20
        );
    }

    #[test]
    fn a_workspace_file_and_a_folder_of_the_same_name_keep_their_own_window() {
        // A `atelier.code-workspace` and a parent folder « Atelier » holding the same repositories.
        let file = atelier();
        let folder = workspace(
            4,
            "Atelier",
            &[
                "/code/Atelier",
                "/code/atelier-vitrine",
                "/code/clarte-play",
            ],
            None,
        );
        let workspaces = [folder.clone(), file.clone()];
        let windows = [
            EditorWindow::titled("Borne verticale mairie d… — atelier (Workspace)"),
            EditorWindow::titled("notes.md — Atelier"),
        ];
        assert_eq!(assign(&windows, &workspaces), vec![Some(2), Some(4)]);
        // Alone, each still finds its window.
        assert_eq!(
            assign(&windows[..1], std::slice::from_ref(&folder)),
            vec![Some(4)]
        );
        assert_eq!(assign(&windows[1..], &[file]), vec![Some(2)]);
        assert!(title_parts("atelier (Espace de travail)").root_is_workspace_file);
        assert!(!title_parts("file.rs — atelier").root_is_workspace_file);
    }

    #[test]
    fn each_window_goes_to_its_best_workspace() {
        let workspaces = [commissions(), atelier(), nord_connect()];
        let windows = [
            EditorWindow::titled("● file.ts — nord-connect — Cursor"),
            EditorWindow::titled("Projet depuis le zip — Commissions"),
            EditorWindow::titled("Borne verticale mairie d… — atelier (Workspace)"),
            EditorWindow::titled("Welcome"),
        ];
        assert_eq!(
            assign(&windows, &workspaces),
            vec![Some(3), Some(1), Some(2), None]
        );
        assert_eq!(window_for(&windows, &workspaces, 2), Some(2));
        assert_eq!(window_for(&windows, &[], 2), None);
    }

    #[test]
    fn a_file_named_like_another_workspace_does_not_mislead() {
        // The active tab is called « commissions », the window is nord-connect's.
        let workspaces = [commissions(), nord_connect()];
        let windows = [EditorWindow::titled("commissions — nord-connect")];
        assert_eq!(assign(&windows, &workspaces), vec![Some(3)]);
    }

    #[test]
    fn nested_workspaces_keep_their_own_window() {
        let frontend = workspace(4, "frontend", &["/code/Commissions/frontend"], None);
        let workspaces = [commissions(), frontend];
        let windows = [
            EditorWindow::titled("App.vue — frontend"),
            EditorWindow::titled("Commissions"),
        ];
        assert_eq!(assign(&windows, &workspaces), vec![Some(4), Some(1)]);
        // Without its own workspace, the folder opened alone goes to the one that holds it.
        assert_eq!(
            assign(&windows[..1], &[commissions()]),
            vec![Some(1)],
            "a subfolder opened alone"
        );
    }

    #[test]
    fn one_window_per_workspace_the_front_one_first() {
        let windows = [
            EditorWindow::titled("a.rs — Commissions"),
            EditorWindow::titled("b.rs — Commissions"),
        ];
        assert_eq!(assign(&windows, &[commissions()]), vec![Some(1), None]);
    }

    #[test]
    fn a_folder_opened_alone_goes_to_the_narrowest_workspace_listing_it() {
        // `Infra.code-workspace` inside nord-connect lists it with Relais; the whole Atelier folder,
        // opened once, lists it too. A window on nord-connect alone ties on both: it goes to Infra,
        // where its sessions are (`detect::attach`).
        let infra = workspace(
            9,
            "Infra",
            &["/code/Atelier/nord-connect", "/code/Atelier/Relais"],
            Some("/code/Atelier/nord-connect/Infra.code-workspace"),
        );
        let all = workspace(
            36,
            "Atelier",
            &[
                "/code/Atelier",
                "/code/Atelier/nord-connect",
                "/code/Atelier/Relais",
                "/code/Atelier/pointage",
            ],
            None,
        );
        let window = EditorWindow::titled("Next.js 16.5.1 et reactD… — nord-connect");
        assert_eq!(
            assign(std::slice::from_ref(&window), &[all.clone(), infra.clone()]),
            vec![Some(9)]
        );
        assert_eq!(
            assign(std::slice::from_ref(&window), &[infra, all]),
            vec![Some(9)]
        );
    }

    #[test]
    fn tells_a_folder_opened_alone_from_the_workspace_window() {
        let infra = workspace(
            9,
            "Infra",
            &["/code/Atelier/nord-connect", "/code/Atelier/Relais"],
            Some("/code/Atelier/nord-connect/Infra.code-workspace"),
        );
        let alone = EditorWindow::titled("Next.js 16.5.1 et reactD… — nord-connect");
        assert_eq!(
            folder_opened_alone(&alone, &infra),
            Some(&PathBuf::from("/code/Atelier/nord-connect"))
        );
        let own = EditorWindow::titled("page.tsx — Infra (Workspace)");
        assert_eq!(folder_opened_alone(&own, &infra), None);
        let single = workspace(5, "app", &["/code/client-a/app"], None);
        assert_eq!(
            folder_opened_alone(&EditorWindow::titled("main.ts — app"), &single),
            None
        );
    }

    #[test]
    fn two_folders_with_the_same_name_are_told_apart_by_the_document_only() {
        let a = workspace(5, "app", &["/code/client-a/app"], None);
        let b = workspace(6, "app", &["/code/client-b/app"], None);
        let workspaces = [a, b];
        let ambiguous = [EditorWindow::titled("main.ts — app")];
        assert_eq!(assign(&ambiguous, &workspaces), vec![None]);
        let known = [EditorWindow {
            title: "main.ts — app".into(),
            document_path: Some(PathBuf::from("/code/client-b/app/src/main.ts")),
            folder_first: false,
        }];
        assert_eq!(assign(&known, &workspaces), vec![Some(6)]);
    }

    #[test]
    fn an_editor_that_puts_the_folder_first() {
        // Antigravity: « folder — profile — file ».
        let parts = title_parts_ordered("Commissions — main.rs", true);
        assert_eq!(parts.root.as_deref(), Some("commissions"));
        assert_eq!(
            title_parts("main.rs — Commissions").root.as_deref(),
            Some("commissions")
        );
        assert_eq!(
            title_parts("Commissions — Windsurf").root.as_deref(),
            Some("commissions")
        );
    }

    #[test]
    fn a_session_outside_every_workspace_matches_its_folder() {
        let folder = WindowTarget::folder(Path::new("/tmp/essai-hook"));
        assert_eq!(folder.id, FOLDER_TARGET_ID);
        let windows = [EditorWindow::titled("settings.local.json — essai-hook")];
        assert_eq!(
            window_for(&windows, &[commissions(), folder], FOLDER_TARGET_ID),
            Some(0)
        );
    }

    #[cfg(unix)]
    #[test]
    fn reads_the_document_attribute() {
        assert_eq!(
            document_path("file:///Users/me/Code/a%20b/main.rs"),
            Some(PathBuf::from("/Users/me/Code/a b/main.rs"))
        );
        assert_eq!(
            document_path("/Users/me/main.rs"),
            Some(PathBuf::from("/Users/me/main.rs"))
        );
        assert_eq!(
            document_path("vscode-remote://ssh-remote+box/main.rs"),
            None
        );
        assert_eq!(document_path("main.rs"), None);
    }

    #[test]
    fn whole_words_only() {
        assert!(contains_word("notes commissions v2", "commissions"));
        assert!(!contains_word("mirador-core", "core"));
        assert!(!contains_word("cores", "core"));
        assert!(!contains_word("anything", ""));
    }

    #[test]
    fn targets_come_from_the_registry() {
        let mut registered = Workspace {
            id: 7,
            key: "/code/atelier.code-workspace".into(),
            name: "Atelier".into(),
            client: None,
            folders: vec![PathBuf::from("/code/atelier-vitrine")],
            code_workspace: Some(PathBuf::from("/code/atelier.code-workspace")),
            keywords: Vec::new(),
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: crate::model::WorkspaceStatus::Validated,
            sources: Vec::new(),
            pinned: false,
            tags: Vec::new(),
        };
        let target = WindowTarget::from(&registered);
        assert!(target.is_workspace_file);
        assert_eq!(
            score(&EditorWindow::titled("atelier (Workspace)"), &target),
            20
        );
        registered.code_workspace = None;
        let target = WindowTarget::from(&registered);
        assert_eq!(target.root, PathBuf::from("/code/atelier-vitrine"));
        assert_eq!(
            score(&EditorWindow::titled("x — atelier-vitrine"), &target),
            20
        );
    }

    #[test]
    fn bundle_identifiers() {
        assert_eq!(
            macos_bundle_id(&crate::editors::known("cursor").unwrap()),
            "com.todesktop.230313mzl4w4u92"
        );
        assert_eq!(
            macos_bundle_id(&crate::editors::known("vscode").unwrap()),
            "com.microsoft.VSCode"
        );
    }
}
