//! What a project asks of its copies: the files they take from it, what runs when one is made
//! and when it goes, the ports it gets, and when a new task starts in one. Three files, read in
//! this order, each key of a later one replacing the earlier's:
//! - `.mirador/config.toml` in the repository: the project's, committed;
//! - `.mirador/config.local.toml` beside it: the user's for this checkout, not committed;
//! - `config.toml` in the project's folder of copies (`~/.mirador/copies/<project>/`): the
//!   user's own, outside the repository.
//!
//! ```toml
//! [copies]
//! files = [".env", ".env.*"]
//! setup = ["pnpm install"]
//! teardown = ["docker compose down"]
//! ports = 10
//! by_default = "busy"
//! ```
//!
//! Nothing here runs anything: [`super::prepare`] does, on the user's click.

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// The project's file, from the repository's top folder.
pub const PROJECT_FILE: &str = ".mirador/config.toml";
/// The checkout's own, not committed.
pub const LOCAL_FILE: &str = ".mirador/config.local.toml";
/// The user's own, in the project's folder of copies.
pub const PERSONAL_FILE: &str = "config.toml";

/// The files git ignores that a copy takes from the project when no file says otherwise: its
/// variables, and what Claude Code reads there (`CLAUDE.local.md`, the « Toujours autorisé » of
/// `.claude/settings.local.json`). Those a commit already holds are left as the copy has them.
pub const DEFAULT_FILES: [&str; 4] = [
    ".env",
    ".env.*",
    "CLAUDE.local.md",
    ".claude/settings.local.json",
];
/// Ports a copy gets when no file says otherwise.
pub const DEFAULT_PORTS: u16 = 10;
/// The most a copy gets.
pub const MAX_PORTS: u16 = 100;

/// When a new task starts in a copy without the user asking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByDefault {
    /// When another session works or waits in the project.
    #[default]
    Busy,
    Always,
    Never,
}

/// The three files read together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopySettings {
    /// Paths from the repository's top folder; `*` and `?` stand for any characters of a name.
    pub files: Vec<String>,
    /// `files` is [`DEFAULT_FILES`]: also looked for in the project's folder, when the project
    /// is a folder of its repository.
    pub default_files: bool,
    /// Shell commands, in order, in the new copy.
    pub setup: Vec<String>,
    /// Shell commands, in order, before the copy goes.
    pub teardown: Vec<String>,
    pub ports: u16,
    pub by_default: ByDefault,
    /// The files that were there, in the order read.
    pub read_from: Vec<PathBuf>,
    /// The file `setup` comes from; `None` when no file names it.
    pub setup_from: Option<PathBuf>,
    /// The file `teardown` comes from.
    pub teardown_from: Option<PathBuf>,
}

/// The commands a project's copies run, as the user confirms them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectCommands {
    #[serde(default)]
    pub setup: Vec<String>,
    #[serde(default)]
    pub teardown: Vec<String>,
}

impl CopySettings {
    /// The commands written in a file of `repository`, which a clone brings with it: the user
    /// confirms them before a copy runs them. Those of the personal file, outside the
    /// repository, are the user's own. `None`: nothing to confirm.
    pub fn repository_commands(&self, repository: &Path) -> Option<(ProjectCommands, PathBuf)> {
        let in_repository = |from: &Option<PathBuf>, commands: &[String]| {
            !commands.is_empty()
                && from
                    .as_ref()
                    .is_some_and(|file| file.starts_with(repository))
        };
        let setup = in_repository(&self.setup_from, &self.setup);
        let teardown = in_repository(&self.teardown_from, &self.teardown);
        let file = match (setup, teardown) {
            (true, _) => self.setup_from.clone()?,
            (false, true) => self.teardown_from.clone()?,
            (false, false) => return None,
        };
        Some((
            ProjectCommands {
                setup: self.setup.clone(),
                teardown: self.teardown.clone(),
            },
            file,
        ))
    }
}

impl Default for CopySettings {
    fn default() -> Self {
        Self {
            files: DEFAULT_FILES.iter().map(|f| f.to_string()).collect(),
            default_files: true,
            setup: Vec::new(),
            teardown: Vec::new(),
            ports: DEFAULT_PORTS,
            by_default: ByDefault::Busy,
            read_from: Vec::new(),
            setup_from: None,
            teardown_from: None,
        }
    }
}

/// A file that could not be read, in a sentence.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", tr!("Le réglage {0} est illisible : {1}", .file, .reason))]
pub struct SettingsError {
    /// `~/…`, as the sentences name files.
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Default, Deserialize)]
struct Layer {
    #[serde(default)]
    copies: CopiesLayer,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct CopiesLayer {
    files: Option<Vec<String>>,
    setup: Option<Commands>,
    teardown: Option<Commands>,
    ports: Option<u16>,
    by_default: Option<ByDefault>,
}

/// One command, or several.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Commands {
    One(String),
    Many(Vec<String>),
}

impl Commands {
    fn into_list(self) -> Vec<String> {
        let list = match self {
            Self::One(command) => vec![command],
            Self::Many(commands) => commands,
        };
        list.into_iter()
            .map(|command| command.trim().to_string())
            .filter(|command| !command.is_empty())
            .collect()
    }
}

/// The three files of `repository`, in the order read. `personal_folder`: the project's
/// folder of copies, `None` while it has none.
pub fn files(repository: &Path, personal_folder: Option<&Path>) -> Vec<PathBuf> {
    let mut files = vec![repository.join(PROJECT_FILE), repository.join(LOCAL_FILE)];
    files.extend(personal_folder.map(|folder| folder.join(PERSONAL_FILE)));
    files
}

/// What the files of `repository` ask; Mirador's defaults where none says.
pub fn read(
    repository: &Path,
    personal_folder: Option<&Path>,
) -> Result<CopySettings, SettingsError> {
    let mut settings = CopySettings::default();
    for file in files(repository, personal_folder) {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let failed = |reason: String| SettingsError {
            file: crate::present::tilde(&file.to_string_lossy()),
            reason,
        };
        let layer: Layer = toml::from_str(&text).map_err(|e| failed(first_sentence(&e)))?;
        let layer = layer.copies;
        if let Some(files) = layer.files {
            if let Some(wrong) = files.iter().find(|f| !is_inside(f)) {
                return Err(failed(tr!(
                    "« {0} » sort du dépôt : un fichier recopié se nomme depuis le dossier du dépôt.",
                    wrong
                )));
            }
            settings.files = files;
            settings.default_files = false;
        }
        if let Some(setup) = layer.setup {
            settings.setup = setup.into_list();
            settings.setup_from = Some(file.clone());
        }
        if let Some(teardown) = layer.teardown {
            settings.teardown = teardown.into_list();
            settings.teardown_from = Some(file.clone());
        }
        if let Some(ports) = layer.ports {
            if ports > MAX_PORTS {
                return Err(failed(tr!(
                    "{0} ports, c'est plus que les {1} qu'une copie peut avoir.",
                    ports,
                    MAX_PORTS
                )));
            }
            settings.ports = ports;
        }
        if let Some(by_default) = layer.by_default {
            settings.by_default = by_default;
        }
        settings.read_from.push(file);
    }
    Ok(settings)
}

/// What toml says first, on one line.
fn first_sentence(error: &toml::de::Error) -> String {
    let message = error.message().trim();
    match error.span() {
        Some(span) => tr!("{0} (caractère {1})", message, span.start + 1),
        None => message.to_string(),
    }
}

/// A path from the repository's top folder that stays in it: not absolute, no `..`, not empty.
pub fn is_inside(path: &str) -> bool {
    let path = Path::new(path.trim());
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

/// The file a new project or personal file starts from: every key explained, left as a comment
/// at its default; `setup` written when the project's lock file tells its install command.
pub fn template(repository: &Path, personal: bool) -> String {
    let comment = |text: String| format!("# {text}\n");
    let mut out = String::new();
    out.push_str(&comment(
        tr!("Préparation des copies isolées de Mirador.").to_string(),
    ));
    out.push_str(&comment(if personal {
        tr!("Ce fichier est le vôtre, hors du dépôt : il passe devant .mirador/config.toml et .mirador/config.local.toml.").to_string()
    } else {
        tr!("Ce fichier se commite avec le projet ; .mirador/config.local.toml, non commité, passe devant lui.").to_string()
    }));
    out.push_str(&comment(
        tr!("Chaque clé est facultative : sans elle, Mirador fait comme indiqué ici.").to_string(),
    ));
    out.push_str("\n[copies]\n");
    out.push_str(&comment(
        tr!("Fichiers ignorés par git que chaque copie neuve reprend du projet, depuis le dossier du dépôt (* pour n'importe quels caractères).").to_string(),
    ));
    let files: Vec<String> = DEFAULT_FILES.iter().map(|f| format!("\"{f}\"")).collect();
    out.push_str(&format!("# files = [{}]\n\n", files.join(", ")));
    out.push_str(&comment(
        tr!("Commandes lancées dans la copie neuve, dans l'ordre, avant que la demande parte à l'agent.").to_string(),
    ));
    out.push_str(&comment(
        tr!("Elles reçoivent MIRADOR_PROJECT_PATH, MIRADOR_COPY_PATH, MIRADOR_TASK, MIRADOR_BRANCH, MIRADOR_BASE_BRANCH, MIRADOR_PORT, MIRADOR_PORT_COUNT et PORT.").to_string(),
    ));
    match install_command(repository) {
        Some(command) => out.push_str(&format!("setup = [\"{command}\"]\n\n")),
        None => out.push_str("# setup = [\"npm install\"]\n\n"),
    }
    out.push_str(&comment(
        tr!("Commandes lancées à la suppression de la copie, avant que son dossier parte.")
            .to_string(),
    ));
    out.push_str("# teardown = [\"docker compose down\"]\n\n");
    out.push_str(&comment(
        tr!("Ports réservés à chaque copie : le premier est dans PORT et MIRADOR_PORT, pour les scripts et la session. 0 : aucun.").to_string(),
    ));
    out.push_str(&format!("# ports = {DEFAULT_PORTS}\n\n"));
    out.push_str(&comment(
        tr!("Quand une nouvelle tâche part d'office dans une copie : \"busy\" si une autre session travaille ou attend dans le projet, \"always\" ou \"never\".").to_string(),
    ));
    out.push_str("# by_default = \"busy\"\n");
    out
}

/// The install command a lock file at the repository's top folder tells.
fn install_command(repository: &Path) -> Option<&'static str> {
    [
        ("pnpm-lock.yaml", "pnpm install"),
        ("bun.lock", "bun install"),
        ("bun.lockb", "bun install"),
        ("yarn.lock", "yarn install"),
        ("package-lock.json", "npm install"),
        ("uv.lock", "uv sync"),
        ("poetry.lock", "poetry install"),
        ("Gemfile.lock", "bundle install"),
        ("composer.lock", "composer install"),
    ]
    .into_iter()
    .find(|(lock, _)| repository.join(lock).is_file())
    .map(|(_, command)| command)
}

/// The project's files matching `pattern` (from `base`, the repository's top folder): each
/// name of the path is matched on its own, `*` and `?` standing for any characters of it.
/// Relative paths, sorted; nothing for a pattern that leaves the repository.
pub fn matching(base: &Path, pattern: &str) -> Vec<PathBuf> {
    if !is_inside(pattern) {
        return Vec::new();
    }
    let names: Vec<String> = Path::new(pattern.trim())
        .components()
        .filter_map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let mut found = vec![PathBuf::new()];
    for (index, name) in names.iter().enumerate() {
        let last = index + 1 == names.len();
        let mut next = Vec::new();
        for at in &found {
            let folder = base.join(at);
            if !name.contains(['*', '?']) {
                let path = at.join(name);
                if base.join(&path).symlink_metadata().is_ok()
                    && (last || folder.join(name).is_dir())
                {
                    next.push(path);
                }
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let entry_name = entry.file_name().to_string_lossy().into_owned();
                // Never what git keeps for itself.
                if entry_name == ".git" || !wildcard(name, &entry_name) {
                    continue;
                }
                if last || entry.path().is_dir() {
                    next.push(at.join(&entry_name));
                }
            }
        }
        found = next;
    }
    found.retain(|path| !path.as_os_str().is_empty() && !path.starts_with(".git"));
    found.sort();
    found.dedup();
    found
}

/// `*` for any characters, `?` for one, the rest as it is.
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if let Some((star_p, star_n)) = star {
            p = star_p + 1;
            n = star_n + 1;
            star = Some((star_p, star_n + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn wildcards_match_one_name() {
        assert!(wildcard(".env.*", ".env.local"));
        assert!(!wildcard(".env.*", ".env"));
        assert!(wildcard(".env*", ".env"));
        assert!(wildcard("*.key", "master.key"));
        assert!(wildcard("a?c", "abc"));
        assert!(!wildcard("a?c", "ac"));
        assert!(wildcard("*", ""));
        assert!(!wildcard("x*", "y"));
    }

    #[test]
    fn only_paths_inside_the_repository_are_taken() {
        assert!(is_inside(".env"));
        assert!(is_inside("apps/*/.env"));
        assert!(is_inside("./config/master.key"));
        assert!(!is_inside("../secrets/.env"));
        assert!(!is_inside("/etc/hosts"));
        assert!(!is_inside("a/../../b"));
        assert!(!is_inside("  "));
    }

    #[test]
    fn files_are_found_name_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        for file in [
            ".env",
            ".env.local",
            ".env.example",
            "apps/web/.env",
            "apps/api/.env",
            "apps/api/notes.md",
            "config/master.key",
            ".git/config",
        ] {
            let path = base.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        let found = |pattern| -> Vec<String> {
            matching(base, pattern)
                .iter()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .collect()
        };
        assert_eq!(found(".env"), [".env"]);
        assert_eq!(found(".env.*"), [".env.example", ".env.local"]);
        assert_eq!(found("apps/*/.env"), ["apps/api/.env", "apps/web/.env"]);
        assert_eq!(found("config"), ["config"]);
        assert_eq!(found("config/*.key"), ["config/master.key"]);
        assert_eq!(found(".git*"), Vec::<String>::new());
        assert_eq!(found(".git/config"), Vec::<String>::new());
        assert_eq!(found("missing/.env"), Vec::<String>::new());
        assert_eq!(found("../outside"), Vec::<String>::new());
    }

    #[test]
    fn later_files_replace_the_keys_they_name() {
        let dir = tempfile::tempdir().unwrap();
        let repository = dir.path().join("atelier");
        let personal = dir.path().join("copies/atelier");
        fs::create_dir_all(repository.join(".mirador")).unwrap();
        fs::create_dir_all(&personal).unwrap();

        let none = read(&repository, Some(&personal)).unwrap();
        assert_eq!(none, CopySettings::default());

        fs::write(
            repository.join(PROJECT_FILE),
            "[copies]\nfiles = [\".env\"]\nsetup = \"pnpm install\"\nteardown = [\"docker compose down\"]\nports = 3\n",
        )
        .unwrap();
        fs::write(
            repository.join(LOCAL_FILE),
            "[copies]\nsetup = [\"pnpm install\", \"pnpm db:migrate\"]\n",
        )
        .unwrap();
        fs::write(
            personal.join(PERSONAL_FILE),
            "[copies]\nports = 0\nby_default = \"always\"\n",
        )
        .unwrap();
        let settings = read(&repository, Some(&personal)).unwrap();
        assert_eq!(settings.files, [".env"]);
        assert!(!settings.default_files);
        assert_eq!(settings.setup, ["pnpm install", "pnpm db:migrate"]);
        assert_eq!(settings.teardown, ["docker compose down"]);
        assert_eq!(settings.ports, 0);
        assert_eq!(settings.by_default, ByDefault::Always);
        assert_eq!(settings.read_from.len(), 3);
        // Without its personal folder, the project's own files only.
        assert_eq!(read(&repository, None).unwrap().ports, 3);

        // The repository's commands are to confirm; the local file named the last `setup`.
        let (commands, file) = settings.repository_commands(&repository).unwrap();
        assert_eq!(commands.setup, ["pnpm install", "pnpm db:migrate"]);
        assert_eq!(commands.teardown, ["docker compose down"]);
        assert_eq!(file, repository.join(LOCAL_FILE));
        // Those of the personal file are the user's own.
        fs::write(
            personal.join(PERSONAL_FILE),
            "[copies]\nsetup = [\"make\"]\nteardown = []\n",
        )
        .unwrap();
        let own = read(&repository, Some(&personal)).unwrap();
        assert_eq!(own.repository_commands(&repository), None);
        assert_eq!(none.repository_commands(&repository), None);
    }

    #[test]
    fn a_file_that_cannot_be_read_says_where() {
        let dir = tempfile::tempdir().unwrap();
        let repository = dir.path();
        fs::create_dir_all(repository.join(".mirador")).unwrap();
        fs::write(repository.join(PROJECT_FILE), "[copies]\nports = \"dix\"\n").unwrap();
        let error = read(repository, None).unwrap_err();
        assert!(error.file.ends_with(".mirador/config.toml"), "{error}");
        fs::write(
            repository.join(PROJECT_FILE),
            "[copies]\nfiles = [\"../.env\"]\n",
        )
        .unwrap();
        assert!(
            read(repository, None)
                .unwrap_err()
                .reason
                .contains("../.env")
        );
        fs::write(repository.join(PROJECT_FILE), "[copies]\nports = 500\n").unwrap();
        assert!(read(repository, None).is_err());
    }

    #[test]
    fn the_template_reads_as_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let repository = dir.path().join("atelier");
        fs::create_dir_all(repository.join(".mirador")).unwrap();
        fs::write(repository.join("pnpm-lock.yaml"), "").unwrap();
        let text = template(&repository, false);
        assert!(text.contains("setup = [\"pnpm install\"]"), "{text}");
        fs::write(repository.join(PROJECT_FILE), &text).unwrap();
        let settings = read(&repository, None).unwrap();
        assert_eq!(
            settings,
            CopySettings {
                setup: vec!["pnpm install".into()],
                read_from: vec![repository.join(PROJECT_FILE)],
                setup_from: Some(repository.join(PROJECT_FILE)),
                ..CopySettings::default()
            }
        );
        assert!(template(dir.path(), true).contains("# setup = [\"npm install\"]"));
    }
}
