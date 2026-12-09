//! « Suivi des tâches dans STATUS.md » (Réglages › Intégrations, first launch): the rule in the
//! user's `~/.claude/CLAUDE.md` that has Claude keep a `STATUS.md` in each repository, with an
//! « ## En cours : <tâche> » section of checkboxes during a task. Mirador reads that file
//! (`project_status`): without the rule, no « État du projet » and no gauge.
//!
//! Mirador's rule sits in a block between two HTML comments, the start one with its version,
//! so it can be found again to update or remove it; the rest of the file is never touched. A
//! rule the user wrote on their own (`STATUS.md` and an « En cours » section named outside the
//! block) counts as in place: nothing is offered then. Writing is only done when the user asks
//! for it, always after a dated copy (`CLAUDE.md.bak.<date>`).
//!
//! Every function takes the file's path: the app passes [`crate::paths::claude_user_memory`],
//! tests a temporary file.

use std::io;
use std::path::{Path, PathBuf};

/// The version of the rule's text: a block of an older one is offered an update.
pub const RULE_VERSION: u32 = 1;

const START_PREFIX: &str = "<!-- mirador:status-rule:start";
const END_MARKER: &str = "<!-- mirador:status-rule:end -->";

/// The rule, in the product's language: what Claude reads.
pub const RULE_TEXT: &str = "\
Suivi des tâches dans STATUS.md (lu par Mirador) :
- À la fin de chaque tâche, mettre à jour STATUS.md à la racine du repo : Fait récemment, À valider, Prochaine étape, Bloquants, 15 lignes au plus. Le créer s'il n'existe pas. Dans un workspace à plusieurs repos, mettre à jour le STATUS.md de chaque repo modifié.
- Pour une tâche en plusieurs étapes, écrire d'abord ses étapes dans STATUS.md sous « ## En cours : <la tâche en quelques mots> », une ligne `- [ ] étape` par étape (8 au plus), puis les cocher (`- [x]`) au fur et à mesure. À la fin, retirer la section : ce qui est fait passe dans « Fait récemment ». Cette section ne compte pas dans les 15 lignes.
- Si STATUS.md a déjà une section « En cours » d'une autre tâche (une autre session), ajouter celle de la tâche en dessous sans toucher à l'autre, et ne retirer que celle de la tâche.
- Dans un workspace à plusieurs repos, la section « En cours » va dans le repo principal de la tâche.";

/// The whole block Mirador writes: its markers around the rule.
pub fn block() -> String {
    format!("{START_PREFIX} v{RULE_VERSION} -->\n{RULE_TEXT}\n{END_MARKER}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleState {
    /// Neither Mirador's block nor a rule of the user's: « Ajouter à CLAUDE.md ».
    Missing,
    /// Mirador's block, as this version writes it (or a newer one's).
    UpToDate,
    /// Mirador's block, from an older version: « Mettre à jour ».
    Outdated,
    /// Mirador's block, of this version, changed by hand: « Mettre à jour » puts the text back.
    Modified,
    /// No block, but a rule of the user's about `STATUS.md` and its « En cours » section.
    Personal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleStatus {
    pub state: RuleState,
    /// The file exists.
    pub exists: bool,
}

impl RuleStatus {
    /// « Déjà en place », « Règle personnelle détectée »… : two or three words.
    pub fn state_label(&self) -> &'static str {
        match self.state {
            RuleState::Missing => tr!("Pas encore ajoutée"),
            RuleState::UpToDate => tr!("Déjà en place"),
            RuleState::Outdated => tr!("Ancienne version en place"),
            RuleState::Modified => tr!("Modifiée à la main"),
            RuleState::Personal => tr!("Règle personnelle détectée"),
        }
    }

    /// One sentence for the row.
    pub fn detail(&self) -> &'static str {
        match self.state {
            RuleState::Missing => {
                tr!(
                    "Sans cette règle, Claude ne tient pas de STATUS.md : pas d'état du projet ni de jauge des tâches en cours."
                )
            }
            RuleState::UpToDate => {
                tr!(
                    "Claude tient le STATUS.md de chaque repo et y coche les étapes de la tâche en cours."
                )
            }
            RuleState::Outdated => {
                tr!("Une version plus récente du texte de Mirador est disponible.")
            }
            RuleState::Modified => {
                tr!("Le bloc de Mirador a été modifié : « Mettre à jour » remet son texte.")
            }
            RuleState::Personal => {
                tr!(
                    "CLAUDE.md demande déjà un STATUS.md avec une section « En cours » : rien à ajouter."
                )
            }
        }
    }

    /// « Ajouter à CLAUDE.md » or « Mettre à jour » can write the file.
    pub fn can_install(&self) -> bool {
        matches!(
            self.state,
            RuleState::Missing | RuleState::Outdated | RuleState::Modified
        )
    }

    /// « Retirer » : Mirador's block is there.
    pub fn can_remove(&self) -> bool {
        matches!(
            self.state,
            RuleState::UpToDate | RuleState::Outdated | RuleState::Modified
        )
    }

    /// « Ajouter à CLAUDE.md », « Mettre à jour »; `None` when there is nothing to write.
    pub fn install_label(&self) -> Option<&'static str> {
        match self.state {
            RuleState::Missing => Some(tr!("Ajouter à CLAUDE.md")),
            RuleState::Outdated | RuleState::Modified => Some(tr!("Mettre à jour")),
            RuleState::UpToDate | RuleState::Personal => None,
        }
    }
}

/// Where Mirador's block lies in a file: its bytes (end marker included) and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    start: usize,
    end: usize,
    version: u32,
    body: String,
}

fn find_block(text: &str) -> Option<Found> {
    let start = text.find(START_PREFIX)?;
    let start_line_end = text[start..].find('\n').map(|i| start + i)?;
    let marker = &text[start..start_line_end];
    let version = marker
        .trim_start_matches(START_PREFIX)
        .trim()
        .trim_end_matches("-->")
        .trim()
        .trim_start_matches('v')
        .parse()
        .unwrap_or(0);
    let end_at = text[start_line_end..].find(END_MARKER)? + start_line_end;
    let body = text[start_line_end + 1..end_at]
        .trim_end_matches(['\n', '\r'])
        .to_string();
    Some(Found {
        start,
        end: end_at + END_MARKER.len(),
        version,
        body,
    })
}

/// What `text` (the file's content) holds.
pub fn state_of(text: &str) -> RuleState {
    if let Some(found) = find_block(text) {
        return if found.version > RULE_VERSION
            || (found.version == RULE_VERSION && found.body == RULE_TEXT)
        {
            RuleState::UpToDate
        } else if found.version < RULE_VERSION {
            RuleState::Outdated
        } else {
            RuleState::Modified
        };
    }
    if is_personal_rule(text) {
        RuleState::Personal
    } else {
        RuleState::Missing
    }
}

/// The user's own rule: `STATUS.md` and an « En cours » section named in the same file.
fn is_personal_rule(text: &str) -> bool {
    let plain: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    plain.contains("status.md") && (plain.contains("en cours") || plain.contains("in progress"))
}

/// The state of the file at `path`; a missing file has no rule.
pub fn read_status(path: &Path) -> io::Result<RuleStatus> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(RuleStatus {
            state: state_of(&text),
            exists: true,
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(RuleStatus {
            state: RuleState::Missing,
            exists: false,
        }),
        Err(error) => Err(error),
    }
}

/// What a change did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuleChange {
    /// False when the file already was as asked: nothing written, no copy.
    pub written: bool,
    /// The dated copy made before writing; `None` for a file that did not exist.
    pub backup: Option<PathBuf>,
}

/// `text` with Mirador's block added at its end (after a blank line), or put in place of an
/// older one; the rest stays byte for byte.
pub fn with_rule(text: &str) -> String {
    let block = block();
    if let Some(found) = find_block(text) {
        return format!("{}{block}{}", &text[..found.start], &text[found.end..]);
    }
    if text.trim().is_empty() {
        return format!("{block}\n");
    }
    let separator = if text.ends_with("\n\n") {
        ""
    } else if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{text}{separator}{block}\n")
}

/// `text` without Mirador's block, and without the blank line [`with_rule`] put before it.
pub fn without_rule(text: &str) -> String {
    let Some(found) = find_block(text) else {
        return text.to_string();
    };
    let before = &text[..found.start];
    let mut after = &text[found.end..];
    // The block's own line end.
    after = after.strip_prefix('\n').unwrap_or(after);
    if after.is_empty() {
        // At the end of the file: the blank line put before it goes too.
        return match before.strip_suffix("\n\n") {
            Some(rest) => format!("{rest}\n"),
            None => before.to_string(),
        };
    }
    format!("{before}{after}")
}

/// « Ajouter à CLAUDE.md » or « Mettre à jour » : writes Mirador's block (the file is created
/// when missing, its folder too), after a dated copy of the file. A personal rule or a block
/// already up to date is left alone. `now`: milliseconds, for the copy's name.
pub fn install(path: &Path, now: i64) -> io::Result<RuleChange> {
    let before = read_optional(path)?;
    let text = before.as_deref().unwrap_or("");
    if !matches!(
        state_of(text),
        RuleState::Missing | RuleState::Outdated | RuleState::Modified
    ) {
        return Ok(RuleChange::default());
    }
    write_with_backup(path, before.as_deref(), &with_rule(text), now)
}

/// « Retirer » : takes Mirador's block out, after a dated copy of the file. Nothing else goes.
pub fn remove(path: &Path, now: i64) -> io::Result<RuleChange> {
    let Some(text) = read_optional(path)? else {
        return Ok(RuleChange::default());
    };
    if find_block(&text).is_none() {
        return Ok(RuleChange::default());
    }
    write_with_backup(path, Some(&text), &without_rule(&text), now)
}

fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn write_with_backup(
    path: &Path,
    before: Option<&str>,
    after: &str,
    now: i64,
) -> io::Result<RuleChange> {
    if before == Some(after) {
        return Ok(RuleChange::default());
    }
    let backup = match before {
        Some(_) => {
            let backup = backup_path(path, now);
            std::fs::copy(path, &backup)?;
            Some(backup)
        }
        None => {
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)?;
            }
            None
        }
    };
    // Written beside it, then moved over it: never a half-written CLAUDE.md.
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
    let mut temp = tempfile::NamedTempFile::new_in(dir.unwrap_or(Path::new(".")))?;
    io::Write::write_all(&mut temp, after.as_bytes())?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(RuleChange {
        written: true,
        backup,
    })
}

/// `CLAUDE.md.bak.2026-12-08-153012`, in local time; `-2`, `-3`… when taken.
pub fn backup_path(path: &Path, now: i64) -> PathBuf {
    let stamp = chrono::DateTime::from_timestamp_millis(now)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%Y-%m-%d-%H%M%S")
                .to_string()
        })
        .unwrap_or_else(|| now.to_string());
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "CLAUDE.md".to_string());
    let first = path.with_file_name(format!("{name}.bak.{stamp}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| path.with_file_name(format!("{name}.bak.{stamp}-{n}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_796_745_600_000;

    fn backups(dir: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().contains("CLAUDE.md.bak."))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn the_text_names_no_one_and_says_what_mirador_reads() {
        assert!(!RULE_TEXT.contains("Elouan"));
        assert!(RULE_TEXT.contains("STATUS.md"));
        assert!(RULE_TEXT.contains("« ## En cours : <la tâche en quelques mots> »"));
        assert!(RULE_TEXT.contains("Fait récemment, À valider, Prochaine étape, Bloquants"));
        let block = block();
        assert!(block.starts_with("<!-- mirador:status-rule:start v1 -->\n"));
        assert!(block.ends_with("\n<!-- mirador:status-rule:end -->"));
        assert_eq!(state_of(&block), RuleState::UpToDate);
    }

    #[test]
    fn adds_the_rule_after_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let mine = "# Mes règles\n\nRépondre en français.\n";
        std::fs::write(&path, mine).unwrap();
        assert_eq!(read_status(&path).unwrap().state, RuleState::Missing);

        let change = install(&path, NOW).unwrap();
        assert!(change.written);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, format!("{mine}\n{}\n", block()));
        assert_eq!(read_status(&path).unwrap().state, RuleState::UpToDate);
        // The copy, dated, holds the file as it was.
        let backup = change.backup.unwrap();
        assert!(
            backup
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("CLAUDE.md.bak.")
        );
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), mine);
        // Once more: nothing to write, no new copy.
        assert_eq!(install(&path, NOW + 1000).unwrap(), RuleChange::default());
        assert_eq!(backups(dir.path()).len(), 1);
    }

    #[test]
    fn creates_the_file_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude").join("CLAUDE.md");
        let status = read_status(&path).unwrap();
        assert_eq!(status.state, RuleState::Missing);
        assert!(!status.exists);
        let change = install(&path, NOW).unwrap();
        assert!(change.written);
        // Nothing to copy.
        assert_eq!(change.backup, None);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{}\n", block())
        );
        assert!(read_status(&path).unwrap().exists);
        // Removing it leaves an empty file, never another one's text.
        assert!(remove(&path, NOW + 1000).unwrap().written);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
    }

    #[test]
    fn updates_an_older_version_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let older = "<!-- mirador:status-rule:start v0 -->\nAncien texte.\n<!-- mirador:status-rule:end -->";
        let text = format!("Avant.\n\n{older}\n\nAprès.\n");
        std::fs::write(&path, &text).unwrap();
        let status = read_status(&path).unwrap();
        assert_eq!(status.state, RuleState::Outdated);
        assert_eq!(status.install_label(), Some("Mettre à jour"));
        assert!(status.can_remove());

        let change = install(&path, NOW).unwrap();
        assert!(change.written);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("Avant.\n\n{}\n\nAprès.\n", block())
        );
        assert_eq!(
            std::fs::read_to_string(change.backup.unwrap()).unwrap(),
            text
        );

        // Changed by hand, same version: « Mettre à jour » puts the text back.
        let edited = std::fs::read_to_string(&path)
            .unwrap()
            .replace("15 lignes au plus", "20 lignes au plus");
        std::fs::write(&path, &edited).unwrap();
        assert_eq!(read_status(&path).unwrap().state, RuleState::Modified);
        install(&path, NOW + 1000).unwrap();
        assert_eq!(read_status(&path).unwrap().state, RuleState::UpToDate);
        // A newer Mirador's block is left alone.
        let newer = format!(
            "<!-- mirador:status-rule:start v{} -->\nPlus tard.\n{END_MARKER}\n",
            RULE_VERSION + 1
        );
        assert_eq!(state_of(&newer), RuleState::UpToDate);
    }

    #[test]
    fn removes_only_the_block() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        // At the end of the file: back to the file as it was.
        let mine = "# Mes règles\n\nRépondre en français.\n";
        std::fs::write(&path, mine).unwrap();
        install(&path, NOW).unwrap();
        let change = remove(&path, NOW + 1000).unwrap();
        assert!(change.written);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), mine);
        assert!(change.backup.is_some());
        assert_eq!(read_status(&path).unwrap().state, RuleState::Missing);
        // Nothing to remove: nothing written.
        assert_eq!(remove(&path, NOW + 2000).unwrap(), RuleChange::default());

        // In the middle: the text around stays.
        let middle = format!("Avant.\n\n{}\nAprès.\n", block());
        assert_eq!(without_rule(&middle), "Avant.\n\nAprès.\n");
        // A file without a final line end keeps its text.
        assert_eq!(without_rule(&with_rule("Une ligne")), "Une ligne\n");
        assert_eq!(backups(dir.path()).len(), 2);
    }

    #[test]
    fn a_rule_of_the_users_own_counts_as_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let own = "À la fin de chaque tâche, mets à jour STATUS.md à la racine du repo.\n\
                   Pour une tâche en plusieurs étapes, écris ses étapes sous « ## En cours : <tâche> ».\n";
        std::fs::write(&path, own).unwrap();
        let status = read_status(&path).unwrap();
        assert_eq!(status.state, RuleState::Personal);
        assert_eq!(status.state_label(), "Règle personnelle détectée");
        assert!(!status.can_install());
        assert!(!status.can_remove());
        assert_eq!(status.install_label(), None);
        // Nothing is written over it.
        assert_eq!(install(&path, NOW).unwrap(), RuleChange::default());
        assert_eq!(remove(&path, NOW).unwrap(), RuleChange::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), own);
        assert!(backups(dir.path()).is_empty());
        // STATUS.md alone, without « En cours »: not the same rule.
        assert_eq!(
            state_of("Mettre à jour STATUS.md à la fin.\n"),
            RuleState::Missing
        );
    }

    #[test]
    fn two_copies_the_same_second_get_their_own_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        std::fs::write(&path, "Texte.\n").unwrap();
        install(&path, NOW).unwrap();
        remove(&path, NOW).unwrap();
        let found = backups(dir.path());
        assert_eq!(found.len(), 2);
        assert!(found[1].to_string_lossy().ends_with("-2"));
    }
}
