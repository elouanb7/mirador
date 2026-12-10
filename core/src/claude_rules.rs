//! The rules Mirador offers to add to the user's `~/.claude/CLAUDE.md` (Réglages › Intégrations,
//! first launch), each in a block of its own:
//! - « Suivi des tâches dans STATUS.md » ([`Rule::StatusFile`]): Claude keeps a `STATUS.md` in
//!   each repository, with an « ## En cours : <tâche> » section of checkboxes during a task.
//!   Mirador reads that file (`project_status`): without the rule, no « État du projet » and no
//!   gauge.
//! - « Lignes de fin des réponses » ([`Rule::ClosingLines`], an option): Claude ends a reply that
//!   wraps up some work with « Fait — », « À valider — » and « Suite — ». Mirador shows them under
//!   the session (`summary`) and « Réponse proposée » starts from them (`reply_suggestion`).
//!
//! Each block sits between two HTML comments, the start one with its version, so it can be found
//! again to update or remove it; the rest of the file is never touched. A rule the user wrote on
//! their own counts as in place: nothing is offered then. Writing is only done when the user asks
//! for it, always after a dated copy (`CLAUDE.md.bak.<date>`).
//!
//! A rule is written in Mirador's language (« Réglages › Général › Langue »), so that Claude
//! writes what Mirador reads in that language; Mirador reads it in every language. A block of
//! this version in another language is offered a rewrite (« Mettre à jour »).
//!
//! Every function takes the file's path: the app passes [`crate::paths::claude_user_memory`],
//! tests a temporary file.

use crate::i18n::{self, Language};
use std::io;
use std::path::{Path, PathBuf};

/// The version of the STATUS.md rule's text: a block of an older one is offered an update.
pub const RULE_VERSION: u32 = 1;
/// The version of the closing lines' text.
pub const CLOSING_LINES_VERSION: u32 = 1;

/// The STATUS.md rule in French, the catalog's key: each language's text is its translation
/// (`core/locales/<code>.json`). See [`Rule::text`].
pub const RULE_TEXT: &str = tr_key!("\
Suivi des tâches dans STATUS.md (lu par Mirador) :
- À la fin de chaque tâche, mettre à jour STATUS.md à la racine du repo : Fait récemment, À valider, Prochaine étape, Bloquants, 15 lignes au plus. Le créer s'il n'existe pas. Dans un workspace à plusieurs repos, mettre à jour le STATUS.md de chaque repo modifié.
- Pour une tâche en plusieurs étapes, écrire d'abord ses étapes dans STATUS.md sous « ## En cours : <la tâche en quelques mots> », une ligne `- [ ] étape` par étape (8 au plus), puis les cocher (`- [x]`) au fur et à mesure. À la fin, retirer la section : ce qui est fait passe dans « Fait récemment ». Cette section ne compte pas dans les 15 lignes.
- Si STATUS.md a déjà une section « En cours » d'une autre tâche (une autre session), ajouter celle de la tâche en dessous sans toucher à l'autre, et ne retirer que celle de la tâche.
- Dans un workspace à plusieurs repos, la section « En cours » va dans le repo principal de la tâche.");

/// The closing lines' rule in French, the catalog's key. Its three words are the ones
/// `reply_suggestion` and `summary` read, in every language.
pub const CLOSING_LINES_TEXT: &str = tr_key!("\
Lignes de fin des réponses (lues par Mirador) :
- Terminer chaque réponse qui conclut un travail (une tâche, une étape, une recherche) par trois lignes au plus, dans cet ordre, chacune sur sa ligne et commençant par son mot :
  Fait — ce qui a été fait
  À valider — ce que l'utilisateur doit vérifier ou décider (« rien » s'il n'y a rien)
  Suite — la prochaine étape proposée
- Pas de ligne de fin pour une simple réponse à une question.");

/// A rule Mirador can add to CLAUDE.md, each in its own block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rule {
    /// « Suivi des tâches dans STATUS.md ».
    StatusFile,
    /// « Lignes de fin des réponses » : « Fait — À valider — Suite ».
    ClosingLines,
}

impl Rule {
    /// In the order they are written in the file and shown.
    pub const ALL: [Rule; 2] = [Rule::StatusFile, Rule::ClosingLines];

    /// The version of the rule's text: a block of an older one is offered an update.
    pub fn version(self) -> u32 {
        match self {
            Rule::StatusFile => RULE_VERSION,
            Rule::ClosingLines => CLOSING_LINES_VERSION,
        }
    }

    /// The rule as Mirador writes it in `language`: what Claude reads.
    pub fn text(self, language: Language) -> &'static str {
        let key = match self {
            Rule::StatusFile => RULE_TEXT,
            Rule::ClosingLines => CLOSING_LINES_TEXT,
        };
        i18n::text_in(language, key)
    }

    /// The whole block Mirador writes, in Mirador's language: its markers around the rule.
    pub fn block(self) -> String {
        format!(
            "{} v{} -->\n{}\n{}",
            self.start_prefix(),
            self.version(),
            self.text(i18n::current()),
            self.end_marker()
        )
    }

    /// The markers' name: `status-rule`, `closing-lines`.
    fn name(self) -> &'static str {
        match self {
            Rule::StatusFile => "status-rule",
            Rule::ClosingLines => "closing-lines",
        }
    }

    fn start_prefix(self) -> String {
        format!("<!-- mirador:{}:start", self.name())
    }

    fn end_marker(self) -> String {
        format!("<!-- mirador:{}:end -->", self.name())
    }

    /// A rule of the user's own asking for the same thing, in `text` (Mirador's blocks out).
    fn is_personal(self, text: &str) -> bool {
        match self {
            // `STATUS.md` and an « En cours » section named in the same file.
            Rule::StatusFile => {
                let plain: String = text
                    .to_lowercase()
                    .chars()
                    .map(|c| if c.is_whitespace() { ' ' } else { c })
                    .collect();
                plain.contains("status.md")
                    && (plain.contains("en cours") || plain.contains("in progress"))
            }
            // « Fait — À valider — Suite » on one line.
            Rule::ClosingLines => text.lines().any(names_closing_lines),
        }
    }
}

/// « Fait — À valider — Suite », « Done / To check / Next »: the three words in that order,
/// with only dashes, slashes, bars, stars or spaces between them.
fn names_closing_lines(line: &str) -> bool {
    let line = line.to_lowercase();
    let labels = crate::reply_suggestion::closing_label_words();
    line.char_indices()
        .any(|(at, _)| labels_follow(&line[at..], &labels))
}

fn labels_follow(rest: &str, labels: &[&[&str]]) -> bool {
    let Some((words, others)) = labels.split_first() else {
        return true;
    };
    words.iter().any(|word| {
        rest.strip_prefix(word).is_some_and(|after| {
            if others.is_empty() {
                return true;
            }
            let next =
                after.trim_start_matches(|c: char| c.is_whitespace() || "—–-/|*_".contains(c));
            next.len() < after.len() && labels_follow(next, others)
        })
    })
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
    /// Mirador's block, of this version, in another language than Mirador's: « Mettre à jour »
    /// writes it again in Mirador's.
    OtherLanguage,
    /// No block, but a rule of the user's asking for the same thing.
    Personal,
}

impl RuleState {
    /// « Ajouter à CLAUDE.md » or « Mettre à jour » would write the file.
    pub fn can_install(self) -> bool {
        matches!(
            self,
            RuleState::Missing
                | RuleState::Outdated
                | RuleState::Modified
                | RuleState::OtherLanguage
        )
    }

    /// Mirador's block is there: « Retirer ».
    pub fn can_remove(self) -> bool {
        matches!(
            self,
            RuleState::UpToDate
                | RuleState::Outdated
                | RuleState::Modified
                | RuleState::OtherLanguage
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleStatus {
    pub rule: Rule,
    pub state: RuleState,
    /// The file exists.
    pub exists: bool,
}

impl RuleStatus {
    /// « Déjà en place », « Règle personnelle détectée »… : two or three words.
    pub fn state_label(&self) -> &'static str {
        match (self.rule, self.state) {
            (Rule::StatusFile, RuleState::Missing) => tr!("Pas encore ajoutée"),
            (Rule::ClosingLines, RuleState::Missing) => tr!("Pas encore ajoutées"),
            (Rule::StatusFile, RuleState::Modified) => tr!("Modifiée à la main"),
            (Rule::ClosingLines, RuleState::Modified) => tr!("Modifiées à la main"),
            (_, RuleState::UpToDate) => tr!("Déjà en place"),
            (_, RuleState::Outdated) => tr!("Ancienne version en place"),
            (_, RuleState::Personal) => tr!("Règle personnelle détectée"),
            (_, RuleState::OtherLanguage) => tr!("En place, dans une autre langue"),
        }
    }

    /// One sentence for the row.
    pub fn detail(&self) -> &'static str {
        match (self.rule, self.state) {
            (_, RuleState::Outdated) => {
                tr!("Une version plus récente du texte de Mirador est disponible.")
            }
            (_, RuleState::Modified) => {
                tr!("Le bloc de Mirador a été modifié : « Mettre à jour » remet son texte.")
            }
            (Rule::StatusFile, RuleState::Missing) => tr!(
                "Sans cette règle, Claude ne tient pas de STATUS.md : pas d'état du projet ni de jauge des tâches en cours."
            ),
            (Rule::StatusFile, RuleState::UpToDate) => tr!(
                "Claude tient le STATUS.md de chaque repo et y coche les étapes de la tâche en cours."
            ),
            (Rule::StatusFile, RuleState::Personal) => tr!(
                "CLAUDE.md demande déjà un STATUS.md avec une section « En cours » : rien à ajouter."
            ),
            (Rule::StatusFile, RuleState::OtherLanguage) => tr!(
                "« Mettre à jour » l’écrit dans la langue de Mirador : Claude tiendra STATUS.md dans cette langue."
            ),
            (Rule::ClosingLines, RuleState::Missing) => tr!(
                "En option. Sans ces lignes, « Réponse proposée » ne propose rien, et le résumé sous une session reprend le début de la réponse de Claude."
            ),
            (Rule::ClosingLines, RuleState::UpToDate) => tr!(
                "Claude finit ses réponses par « Fait — À valider — Suite » : le résumé sous la session et « Réponse proposée » en viennent."
            ),
            (Rule::ClosingLines, RuleState::Personal) => tr!(
                "CLAUDE.md demande déjà « Fait — À valider — Suite » à la fin des réponses : rien à ajouter."
            ),
            (Rule::ClosingLines, RuleState::OtherLanguage) => tr!(
                "« Mettre à jour » l’écrit dans la langue de Mirador : Claude écrira ces lignes dans cette langue."
            ),
        }
    }

    /// « Ajouter à CLAUDE.md » or « Mettre à jour » can write the file.
    pub fn can_install(&self) -> bool {
        self.state.can_install()
    }

    /// « Retirer » : Mirador's block is there.
    pub fn can_remove(&self) -> bool {
        self.state.can_remove()
    }

    /// « Ajouter à CLAUDE.md », « Mettre à jour »; `None` when there is nothing to write.
    pub fn install_label(&self) -> Option<&'static str> {
        match self.state {
            RuleState::Missing => Some(tr!("Ajouter à CLAUDE.md")),
            RuleState::Outdated | RuleState::Modified | RuleState::OtherLanguage => {
                Some(tr!("Mettre à jour"))
            }
            RuleState::UpToDate | RuleState::Personal => None,
        }
    }
}

/// Where a block of Mirador's lies in a file: its bytes (end marker included) and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    start: usize,
    end: usize,
    version: u32,
    body: String,
}

fn find_block(text: &str, rule: Rule) -> Option<Found> {
    let prefix = rule.start_prefix();
    let end_marker = rule.end_marker();
    let start = text.find(&prefix)?;
    let start_line_end = text[start..].find('\n').map(|i| start + i)?;
    let marker = &text[start..start_line_end];
    let version = marker
        .trim_start_matches(prefix.as_str())
        .trim()
        .trim_end_matches("-->")
        .trim()
        .trim_start_matches('v')
        .parse()
        .unwrap_or(0);
    let end_at = text[start_line_end..].find(&end_marker)? + start_line_end;
    let body = text[start_line_end + 1..end_at]
        .trim_end_matches(['\n', '\r'])
        .to_string();
    Some(Found {
        start,
        end: end_at + end_marker.len(),
        version,
        body,
    })
}

/// What `text` (the file's content) holds of `rule`.
pub fn state_of(text: &str, rule: Rule) -> RuleState {
    if let Some(found) = find_block(text, rule) {
        let version = rule.version();
        return if found.version > version
            || (found.version == version && found.body == rule.text(i18n::current()))
        {
            RuleState::UpToDate
        } else if found.version < version {
            RuleState::Outdated
        } else if Language::ALL
            .iter()
            .any(|&language| found.body == rule.text(language))
        {
            RuleState::OtherLanguage
        } else {
            RuleState::Modified
        };
    }
    // Mirador's own blocks are not the user's rule (the English STATUS.md rule names « Recently
    // done, To validate, Next step »).
    let theirs = Rule::ALL
        .iter()
        .fold(text.to_string(), |text, &other| without_rule(&text, other));
    if rule.is_personal(&theirs) {
        RuleState::Personal
    } else {
        RuleState::Missing
    }
}

/// The state of `rule` in the file at `path`; a missing file has no rule.
pub fn read_status(path: &Path, rule: Rule) -> io::Result<RuleStatus> {
    Ok(match read_optional(path)? {
        Some(text) => RuleStatus {
            rule,
            state: state_of(&text, rule),
            exists: true,
        },
        None => RuleStatus {
            rule,
            state: RuleState::Missing,
            exists: false,
        },
    })
}

/// What a change did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuleChange {
    /// False when the file already was as asked: nothing written, no copy.
    pub written: bool,
    /// The dated copy made before writing; `None` for a file that did not exist.
    pub backup: Option<PathBuf>,
}

/// `text` with the block of `rule` added at its end (after a blank line), or put in place of an
/// older one; the rest stays byte for byte.
pub fn with_rule(text: &str, rule: Rule) -> String {
    let block = rule.block();
    if let Some(found) = find_block(text, rule) {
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

/// `text` without the block of `rule`, and without the blank line [`with_rule`] put before it.
pub fn without_rule(text: &str, rule: Rule) -> String {
    let Some(found) = find_block(text, rule) else {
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
    // A blank line on both sides (another block of Mirador's after it): one is enough.
    if before.is_empty() || before.ends_with("\n\n") {
        after = after.strip_prefix('\n').unwrap_or(after);
    }
    format!("{before}{after}")
}

/// « Ajouter à CLAUDE.md » or « Mettre à jour » : writes the blocks of `rules` that are missing,
/// older, changed or in another language (the file is created when missing, its folder too), in
/// one write after a dated copy of the file. A personal rule or a block already up to date is
/// left alone. `now`: milliseconds, for the copy's name.
pub fn install(path: &Path, rules: &[Rule], now: i64) -> io::Result<RuleChange> {
    let before = read_optional(path)?;
    let text = before.as_deref().unwrap_or("");
    let after = rules.iter().fold(text.to_string(), |text, &rule| {
        if state_of(&text, rule).can_install() {
            with_rule(&text, rule)
        } else {
            text
        }
    });
    if after == text {
        return Ok(RuleChange::default());
    }
    write_with_backup(path, before.as_deref(), &after, now)
}

/// « Retirer » : takes the blocks of `rules` out, in one write after a dated copy of the file.
/// Nothing else goes.
pub fn remove(path: &Path, rules: &[Rule], now: i64) -> io::Result<RuleChange> {
    let Some(text) = read_optional(path)? else {
        return Ok(RuleChange::default());
    };
    let after = rules
        .iter()
        .fold(text.clone(), |text, &rule| without_rule(&text, rule));
    write_with_backup(path, Some(&text), &after, now)
}

/// The rules whose block of Mirador's is in the file at `path`: what « Désinstaller » takes out.
pub fn installed(path: &Path) -> io::Result<Vec<Rule>> {
    let text = read_optional(path)?.unwrap_or_default();
    Ok(Rule::ALL
        .into_iter()
        .filter(|&rule| find_block(&text, rule).is_some())
        .collect())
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

    const S: Rule = Rule::StatusFile;
    const C: Rule = Rule::ClosingLines;

    fn block() -> String {
        S.block()
    }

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
        assert_eq!(state_of(&block, S), RuleState::UpToDate);
    }

    #[test]
    fn the_rule_is_written_in_miradors_language_and_rewritten_when_it_changes() {
        let english = S.text(Language::En);
        assert!(english.contains("“## In progress: <the task in a few words>”"));
        assert!(english.contains("Recently done, To validate, Next step, Blockers"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        // Written in French, then Mirador switched to English: a rewrite is offered.
        install(&path, &[S], NOW).unwrap();
        i18n::with_language(Language::En, || {
            let status = read_status(&path, S).unwrap();
            assert_eq!(status.state, RuleState::OtherLanguage);
            assert_eq!(status.install_label(), Some("Update"));
            assert!(status.can_remove());
            assert!(install(&path, &[S], NOW + 1000).unwrap().written);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(english));
            assert!(!text.contains(RULE_TEXT));
            assert_eq!(read_status(&path, S).unwrap().state, RuleState::UpToDate);
        });
        // Back in French, the English block is the other language.
        assert_eq!(
            read_status(&path, S).unwrap().state,
            RuleState::OtherLanguage
        );
        // What it asks for, Mirador reads in either language.
        let status = crate::project_status::parse_project_status(
            "## In progress: Export\n- [x] Query\n- [ ] Tests\n## Recently done\n- Icon.\n## To validate\n- The export.\n",
        );
        assert_eq!(status.tasks.len(), 1);
        assert_eq!(status.tasks[0].title, "Export");
        assert_eq!(status.to_validate, ["The export."]);
    }

    #[test]
    fn adds_the_rule_after_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let mine = "# Mes règles\n\nRépondre en français.\n";
        std::fs::write(&path, mine).unwrap();
        assert_eq!(read_status(&path, S).unwrap().state, RuleState::Missing);

        let change = install(&path, &[S], NOW).unwrap();
        assert!(change.written);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, format!("{mine}\n{}\n", block()));
        assert_eq!(read_status(&path, S).unwrap().state, RuleState::UpToDate);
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
        assert_eq!(
            install(&path, &[S], NOW + 1000).unwrap(),
            RuleChange::default()
        );
        assert_eq!(backups(dir.path()).len(), 1);
    }

    #[test]
    fn creates_the_file_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude").join("CLAUDE.md");
        let status = read_status(&path, S).unwrap();
        assert_eq!(status.state, RuleState::Missing);
        assert!(!status.exists);
        let change = install(&path, &[S], NOW).unwrap();
        assert!(change.written);
        // Nothing to copy.
        assert_eq!(change.backup, None);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{}\n", block())
        );
        assert!(read_status(&path, S).unwrap().exists);
        // Removing it leaves an empty file, never another one's text.
        assert!(remove(&path, &[S], NOW + 1000).unwrap().written);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
    }

    #[test]
    fn updates_an_older_version_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let older = "<!-- mirador:status-rule:start v0 -->\nAncien texte.\n<!-- mirador:status-rule:end -->";
        let text = format!("Avant.\n\n{older}\n\nAprès.\n");
        std::fs::write(&path, &text).unwrap();
        let status = read_status(&path, S).unwrap();
        assert_eq!(status.state, RuleState::Outdated);
        assert_eq!(status.install_label(), Some("Mettre à jour"));
        assert!(status.can_remove());

        let change = install(&path, &[S], NOW).unwrap();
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
        assert_eq!(read_status(&path, S).unwrap().state, RuleState::Modified);
        install(&path, &[S], NOW + 1000).unwrap();
        assert_eq!(read_status(&path, S).unwrap().state, RuleState::UpToDate);
        // A newer Mirador's block is left alone.
        let newer = format!(
            "<!-- mirador:status-rule:start v{} -->\nPlus tard.\n{}\n",
            RULE_VERSION + 1,
            S.end_marker()
        );
        assert_eq!(state_of(&newer, S), RuleState::UpToDate);
    }

    #[test]
    fn removes_only_the_block() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        // At the end of the file: back to the file as it was.
        let mine = "# Mes règles\n\nRépondre en français.\n";
        std::fs::write(&path, mine).unwrap();
        install(&path, &[S], NOW).unwrap();
        let change = remove(&path, &[S], NOW + 1000).unwrap();
        assert!(change.written);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), mine);
        assert!(change.backup.is_some());
        assert_eq!(read_status(&path, S).unwrap().state, RuleState::Missing);
        // Nothing to remove: nothing written.
        assert_eq!(
            remove(&path, &[S], NOW + 2000).unwrap(),
            RuleChange::default()
        );

        // In the middle: the text around stays.
        let middle = format!("Avant.\n\n{}\nAprès.\n", block());
        assert_eq!(without_rule(&middle, S), "Avant.\n\nAprès.\n");
        // A file without a final line end keeps its text.
        assert_eq!(without_rule(&with_rule("Une ligne", S), S), "Une ligne\n");
        assert_eq!(backups(dir.path()).len(), 2);
    }

    #[test]
    fn a_rule_of_the_users_own_counts_as_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let own = "À la fin de chaque tâche, mets à jour STATUS.md à la racine du repo.\n\
                   Pour une tâche en plusieurs étapes, écris ses étapes sous « ## En cours : <tâche> ».\n";
        std::fs::write(&path, own).unwrap();
        let status = read_status(&path, S).unwrap();
        assert_eq!(status.state, RuleState::Personal);
        assert_eq!(status.state_label(), "Règle personnelle détectée");
        assert!(!status.can_install());
        assert!(!status.can_remove());
        assert_eq!(status.install_label(), None);
        // Nothing is written over it.
        assert_eq!(install(&path, &[S], NOW).unwrap(), RuleChange::default());
        assert_eq!(remove(&path, &[S], NOW).unwrap(), RuleChange::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), own);
        assert!(backups(dir.path()).is_empty());
        // STATUS.md alone, without « En cours »: not the same rule.
        assert_eq!(
            state_of("Mettre à jour STATUS.md à la fin.\n", S),
            RuleState::Missing
        );
    }

    #[test]
    fn the_closing_lines_sit_in_a_block_of_their_own() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        let mine = "# Mes règles\n\nRépondre en français.\n";
        std::fs::write(&path, mine).unwrap();
        // Both at once: one write, one copy, the STATUS.md rule first.
        let change = install(&path, &[S, C], NOW).unwrap();
        assert!(change.written);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{mine}\n{}\n\n{}\n", S.block(), C.block())
        );
        assert_eq!(backups(dir.path()).len(), 1);
        assert_eq!(installed(&path).unwrap(), [S, C]);
        for rule in Rule::ALL {
            assert_eq!(read_status(&path, rule).unwrap().state, RuleState::UpToDate);
        }
        // One taken out, the other stays, without a second blank line.
        remove(&path, &[S], NOW + 1000).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{mine}\n{}\n", C.block())
        );
        assert_eq!(read_status(&path, S).unwrap().state, RuleState::Missing);
        assert_eq!(read_status(&path, C).unwrap().state, RuleState::UpToDate);
        let status = read_status(&path, C).unwrap();
        assert_eq!(status.state_label(), "Déjà en place");
        assert!(status.can_remove());
        // Back, then both out: the file as it was.
        install(&path, &[S], NOW + 2000).unwrap();
        remove(&path, &Rule::ALL, NOW + 3000).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), mine);
        assert!(installed(&path).unwrap().is_empty());
        let status = read_status(&path, C).unwrap();
        assert_eq!(status.state_label(), "Pas encore ajoutées");
        assert_eq!(status.install_label(), Some("Ajouter à CLAUDE.md"));
    }

    #[test]
    fn the_closing_lines_asked_for_are_the_ones_mirador_reads() {
        for language in Language::ALL {
            let text = C.text(language);
            // The three example lines, as Claude would end a reply with them.
            let lines: Vec<&str> = text
                .lines()
                .map(str::trim)
                .filter(|line| line.contains(" — "))
                .collect();
            assert_eq!(lines.len(), 3, "{text}");
            let found = crate::reply_suggestion::closing_lines(&lines.join("\n"))
                .unwrap_or_else(|| panic!("{language:?}: {text}"));
            assert!(found.done.is_some() && found.to_check.is_some() && found.next.is_some());
            assert!(
                crate::summary::summarize(&format!("Un message.\n\n{}", lines.join("\n")))
                    .is_some_and(|summary| summary.starts_with(lines[0]))
            );
        }
        assert!(C.text(Language::En).contains("Done — "));
        assert!(C.text(Language::En).contains("To check — "));
        assert!(C.text(Language::En).contains("Next — "));
    }

    #[test]
    fn closing_lines_of_the_users_own_count_as_in_place() {
        for own in [
            "Termine ta réponse par 3 lignes max : Fait — À valider — Suite.\n",
            "End every answer with: Done / To check / Next\n",
            "- **Fait** – **À valider** – **Suite**\n",
        ] {
            assert_eq!(state_of(own, C), RuleState::Personal, "{own}");
            // Not the STATUS.md rule for all that.
            assert_eq!(state_of(own, S), RuleState::Missing, "{own}");
        }
        // Prose that names the words, and the English STATUS.md rule, do not ask for them.
        for not_it in [
            "C'est fait, à valider demain, la suite au prochain épisode.\n",
            "Recently done, To validate, Next step, Blockers\n",
        ] {
            assert_eq!(state_of(not_it, C), RuleState::Missing, "{not_it}");
        }
        i18n::with_language(Language::En, || {
            assert_eq!(state_of(&format!("{}\n", S.block()), C), RuleState::Missing);
        });
        // Both rules of the user's own in one file: nothing offered.
        let own = "À la fin de chaque tâche, mets à jour STATUS.md. Écris ses étapes sous « ## En cours : <tâche> ».\nTermine ta réponse par 3 lignes max : Fait — À valider — Suite.\n";
        assert_eq!(state_of(own, S), RuleState::Personal);
        assert_eq!(state_of(own, C), RuleState::Personal);
    }

    #[test]
    fn two_copies_the_same_second_get_their_own_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CLAUDE.md");
        std::fs::write(&path, "Texte.\n").unwrap();
        install(&path, &[S], NOW).unwrap();
        remove(&path, &[S], NOW).unwrap();
        let found = backups(dir.path());
        assert_eq!(found.len(), 2);
        assert!(found[1].to_string_lossy().ends_with("-2"));
    }
}
