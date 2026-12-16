//! The `/` commands of the chat's composer, as the extension's own menu offers them: its
//! built-in commands, then the user's and the project's commands (`.claude/commands/*.md`,
//! a subfolder adds a namespace: `frontend/component.md` is `/frontend:component`) and skills
//! (`.claude/skills/<name>/SKILL.md`, unless `user-invocable: false`).
//!
//! A command is only recognized at the start of a message, the rest being its arguments
//! (https://code.claude.com/docs/en/commands). Through Mirador:
//!
//! - a new session's request is pre-filled in the editor and sent by the user from there:
//!   every command of the menu can go;
//! - a follow-up is pasted into the conversation and sent: only the commands that work as a
//!   message do (a command or a skill, `/compact`, `/plan`…). Those that open a dialog of the
//!   extension (`/usage`, `/mcp`…) are run in the editor; `/clear` is never sent. `/model` and
//!   `/effort` go with their value only (`compose::sets_model_or_effort`): alone, the menu opens
//!   Mirador's own list.

use super::Route;
use crate::util::truncate;
use std::path::{Path, PathBuf};

const DETAIL_CHARS: usize = 100;
/// Subfolders followed in a commands folder.
const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSource {
    /// Built into Claude Code.
    BuiltIn,
    /// `~/.claude/commands` or `~/.claude/skills`.
    User,
    /// `<projet>/.claude/commands` or `<projet>/.claude/skills`.
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCommand {
    /// `/compact`, `/frontend:component`.
    pub name: String,
    /// What it does, in a line: « Résumer la conversation pour libérer du contexte ».
    pub detail: String,
    /// `[focus-area]`, from the command's `argument-hint`.
    pub argument_hint: Option<String>,
    pub source: CommandSource,
    pub is_skill: bool,
    /// It can go as a follow-up (it works as a message, without a dialog of the extension).
    pub sendable: bool,
    /// Why it cannot go this way, in a line; `None` when it can.
    pub unavailable: Option<String>,
}

/// The extension's built-in commands (its `/` menu: https://code.claude.com/docs/en/vs-code),
/// with whether they work as a message. The descriptions are translated when listed.
const BUILT_IN: &[(&str, &str, bool)] = &[
    (
        "/compact",
        tr_key!("Résumer la conversation pour libérer du contexte"),
        true,
    ),
    (
        "/plan",
        tr_key!("Passer en mode plan, la tâche en argument"),
        true,
    ),
    ("/review", tr_key!("Relire les changements en cours"), true),
    (
        "/security-review",
        tr_key!("Chercher les failles dans les changements en cours"),
        true,
    ),
    ("/init", tr_key!("Écrire le CLAUDE.md du projet"), true),
    ("/model", tr_key!("Changer de modèle et d'effort"), true),
    (
        "/btw",
        tr_key!("Poser une question à part, hors de la conversation"),
        false,
    ),
    (
        "/fork",
        tr_key!("Repartir du dernier message dans une autre session"),
        false,
    ),
    ("/usage", tr_key!("Usage du forfait et du compte"), false),
    ("/status", tr_key!("État de la session"), false),
    ("/mcp", tr_key!("Serveurs MCP"), false),
    ("/plugins", tr_key!("Plugins"), false),
    ("/skills", tr_key!("Skills et leur visibilité"), false),
    ("/tasks", tr_key!("Tâches de fond"), false),
    ("/export", tr_key!("Exporter la conversation"), false),
    ("/copy", tr_key!("Copier la dernière réponse"), false),
];

/// Why a dialog command does not go as a follow-up.
pub const OPENS_A_DIALOG: &str =
    tr_key!("Ouvre une fenêtre de l'extension : à lancer dans l'éditeur.");

/// The commands of the menu for `folder` (the session's or the new request's folder), those
/// matching `query` (what follows `/`), best first. `route`: how the message goes; a command
/// that cannot go that way is kept, with why.
pub fn commands(folder: Option<&Path>, route: Route, query: &str) -> Vec<SlashCommand> {
    commands_in(&crate::paths::home(), folder, route, query)
}

/// [`commands`] with the user's commands and skills under `home`.
pub fn commands_in(
    home: &Path,
    folder: Option<&Path>,
    route: Route,
    query: &str,
) -> Vec<SlashCommand> {
    let mut all: Vec<SlashCommand> = BUILT_IN
        .iter()
        .map(|(name, detail, sendable)| SlashCommand {
            name: name.to_string(),
            detail: crate::i18n::translate(detail),
            argument_hint: None,
            source: CommandSource::BuiltIn,
            is_skill: false,
            sendable: *sendable,
            unavailable: None,
        })
        .collect();
    let mut custom = Vec::new();
    if let Some(folder) = folder {
        let claude = folder.join(".claude");
        custom.extend(markdown_commands(
            &claude.join("commands"),
            CommandSource::Project,
        ));
        custom.extend(skills(&claude.join("skills"), CommandSource::Project));
    }
    let user = home.join(".claude");
    custom.extend(markdown_commands(
        &user.join("commands"),
        CommandSource::User,
    ));
    custom.extend(skills(&user.join("skills"), CommandSource::User));
    custom.sort_by(|a, b| a.name.cmp(&b.name));
    for command in custom {
        // The project's wins over the user's of the same name, the built-in over both.
        if !all.iter().any(|c| c.name == command.name) {
            all.push(command);
        }
    }
    for command in &mut all {
        if route == Route::FollowUp && !command.sendable {
            command.unavailable = Some(crate::i18n::translate(OPENS_A_DIALOG));
        }
    }
    filter(all, query)
}

/// Whether a follow-up starting with `/name` may be pasted and sent: a command the menu
/// offers as sendable. Anything else (`/clear`, a dialog, an unknown name) is refused.
pub fn sendable(text: &str, folder: Option<&Path>) -> bool {
    sendable_in(&crate::paths::home(), text, folder)
}

/// [`sendable`] with the user's commands and skills under `home`.
pub fn sendable_in(home: &Path, text: &str, folder: Option<&Path>) -> bool {
    let name = text.split_whitespace().next().unwrap_or_default();
    if matches!(name, "/model" | "/effort") {
        return super::compose::sets_model_or_effort(text);
    }
    commands_in(home, folder, Route::FollowUp, "")
        .iter()
        .any(|c| c.name == name && c.unavailable.is_none())
}

/// The commands matching `query`: the name's start first, then the name containing it, then
/// the detail; all of them, in order, when the query is empty.
fn filter(all: Vec<SlashCommand>, query: &str) -> Vec<SlashCommand> {
    let query = query.trim().trim_start_matches('/').to_lowercase();
    if query.is_empty() {
        return all;
    }
    let mut ranked: Vec<(u8, usize, SlashCommand)> = all
        .into_iter()
        .enumerate()
        .filter_map(|(order, command)| {
            let name = command.name.trim_start_matches('/').to_lowercase();
            let rank = if name.starts_with(&query) {
                0
            } else if name
                .split([':', '-', '_'])
                .any(|word| word.starts_with(&query))
            {
                1
            } else if name.contains(&query) {
                2
            } else if command.detail.to_lowercase().contains(&query) {
                3
            } else {
                return None;
            };
            Some((rank, order, command))
        })
        .collect();
    ranked.sort_by_key(|(rank, order, _)| (*rank, *order));
    ranked.into_iter().map(|(_, _, c)| c).collect()
}

/// `.claude/commands/**/*.md`: the file's name, its folders as a namespace.
fn markdown_commands(folder: &Path, source: CommandSource) -> Vec<SlashCommand> {
    let mut found = Vec::new();
    walk_markdown(folder, &mut Vec::new(), 0, &mut |namespace, path| {
        let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            return;
        };
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let front = frontmatter(&text);
        let mut name = namespace.join(":");
        if !name.is_empty() {
            name.push(':');
        }
        name.push_str(&stem);
        found.push(SlashCommand {
            name: format!("/{name}"),
            detail: describe(&text, &front, source, false),
            argument_hint: field(&front, "argument-hint").cloned(),
            source,
            is_skill: false,
            sendable: true,
            unavailable: None,
        });
    });
    found
}

fn walk_markdown(
    folder: &Path,
    namespace: &mut Vec<String>,
    depth: usize,
    each: &mut dyn FnMut(&[String], &Path),
) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if depth < MAX_DEPTH {
                namespace.push(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
                walk_markdown(&path, namespace, depth + 1, each);
                namespace.pop();
            }
        } else if path.extension().is_some_and(|e| e == "md") {
            each(namespace, &path);
        }
    }
}

/// `.claude/skills/<name>/SKILL.md`: the folder's name, or the `name` of its frontmatter.
fn skills(folder: &Path, source: CommandSource) -> Vec<SlashCommand> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .filter_map(|dir| {
            let text = std::fs::read_to_string(dir.join("SKILL.md")).ok()?;
            let front = frontmatter(&text);
            if field(&front, "user-invocable").map(String::as_str) == Some("false") {
                return None;
            }
            let name = field(&front, "name")
                .cloned()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| {
                    dir.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
            Some(SlashCommand {
                name: format!("/{name}"),
                detail: describe(&text, &front, source, true),
                argument_hint: field(&front, "argument-hint").cloned(),
                source,
                is_skill: true,
                sendable: true,
                unavailable: None,
            })
        })
        .collect()
}

/// The command's `description`, else its first line of text, else where it comes from.
fn describe(
    text: &str,
    front: &[(String, String)],
    source: CommandSource,
    is_skill: bool,
) -> String {
    if let Some(description) = field(front, "description").filter(|d| !d.is_empty()) {
        return truncate(description, DETAIL_CHARS);
    }
    let body = body(text);
    if let Some(line) = body
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
    {
        return truncate(line, DETAIL_CHARS);
    }
    match (source, is_skill) {
        (CommandSource::Project, false) => tr!("Commande du projet"),
        (CommandSource::Project, true) => tr!("Skill du projet"),
        (_, false) => tr!("Commande perso"),
        (_, true) => tr!("Skill perso"),
    }
    .to_string()
}

/// A frontmatter's value.
fn field<'a>(front: &'a [(String, String)], key: &str) -> Option<&'a String> {
    front.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The `key: value` lines of a `---` frontmatter (one-line values, quotes removed).
fn frontmatter(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Vec::new();
    }
    lines
        .take_while(|l| l.trim() != "---")
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key.starts_with([' ', '\t']) {
                return None;
            }
            let value = value.trim().trim_matches(['"', '\'']).trim();
            Some((key.trim().to_string(), value.to_string()))
        })
        .collect()
}

/// The text after the frontmatter.
fn body(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---") else {
        return text;
    };
    match rest.find("\n---") {
        Some(end) => rest[end + 4..].trim_start_matches(['-']).trim_start(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A home with one command of the user's, shadowed by the project's.
    fn home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let commands = home.path().join(".claude/commands");
        fs::create_dir_all(&commands).unwrap();
        fs::write(commands.join("release.md"), "Ma version perso.").unwrap();
        fs::write(commands.join("standup.md"), "").unwrap();
        home
    }

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let claude = dir.path().join(".claude");
        fs::create_dir_all(claude.join("commands/frontend")).unwrap();
        fs::write(
            claude.join("commands/deploiement-preprod.md"),
            "---\ndescription: Déployer la branche en préproduction\nargument-hint: [branche]\n---\nDéploie $ARGUMENTS.",
        )
        .unwrap();
        fs::write(
            claude.join("commands/frontend/component.md"),
            "# Créer un composant\n\nCrée…",
        )
        .unwrap();
        fs::write(
            claude.join("commands/compact.md"),
            "Ne remplace pas la commande intégrée.",
        )
        .unwrap();
        fs::create_dir_all(claude.join("skills/release")).unwrap();
        fs::write(
            claude.join("skills/release/SKILL.md"),
            "---\nname: release\ndescription: \"Publier une version\"\n---\n",
        )
        .unwrap();
        fs::create_dir_all(claude.join("skills/hidden")).unwrap();
        fs::write(
            claude.join("skills/hidden/SKILL.md"),
            "---\nuser-invocable: false\n---\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn lists_built_in_project_commands_and_skills() {
        let (dir, home) = (project(), home());
        let all = commands_in(home.path(), Some(dir.path()), Route::NewSession, "");
        let names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names[0], "/compact");
        assert!(names.contains(&"/deploiement-preprod"));
        assert!(names.contains(&"/frontend:component"));
        assert!(names.contains(&"/release"));
        assert!(!names.contains(&"/hidden"));
        assert_eq!(names.iter().filter(|n| **n == "/compact").count(), 1);
        let deploy = all
            .iter()
            .find(|c| c.name == "/deploiement-preprod")
            .unwrap();
        assert_eq!(deploy.detail, "Déployer la branche en préproduction");
        assert_eq!(deploy.argument_hint.as_deref(), Some("[branche]"));
        assert_eq!(deploy.source, CommandSource::Project);
        let component = all
            .iter()
            .find(|c| c.name == "/frontend:component")
            .unwrap();
        assert_eq!(component.detail, "Créer un composant");
        let release = all.iter().find(|c| c.name == "/release").unwrap();
        assert!(
            release.is_skill,
            "the project's skill wins over the user's command"
        );
        assert_eq!(release.detail, "Publier une version");
        let standup = all.iter().find(|c| c.name == "/standup").unwrap();
        assert_eq!(
            (standup.source, standup.detail.as_str()),
            (CommandSource::User, "Commande perso")
        );
        // Pre-filled in the editor, everything can go.
        assert!(all.iter().all(|c| c.unavailable.is_none()));
    }

    #[test]
    fn a_follow_up_takes_only_what_works_as_a_message() {
        let (dir, home) = (project(), home());
        let all = commands_in(home.path(), Some(dir.path()), Route::FollowUp, "");
        let usage = all.iter().find(|c| c.name == "/usage").unwrap();
        assert_eq!(usage.unavailable.as_deref(), Some(OPENS_A_DIALOG));
        let can = |text: &str| sendable_in(home.path(), text, Some(dir.path()));
        assert!(can("/compact garde les décisions"));
        assert!(can("/deploiement-preprod main"));
        assert!(can("/standup"));
        assert!(can("/model sonnet"));
        assert!(can("/effort high"));
        // Alone, they open the extension's picker.
        assert!(!can("/model"));
        assert!(!can("/effort"));
        assert!(!can("/clear"));
        assert!(!can("/inconnue"));
    }

    #[test]
    fn filters_by_name_then_detail() {
        let (dir, home) = (project(), home());
        let names = |query: &str| -> Vec<String> {
            commands_in(home.path(), Some(dir.path()), Route::NewSession, query)
                .into_iter()
                .map(|c| c.name)
                .collect()
        };
        assert_eq!(names("comp")[0], "/compact");
        assert!(names("comp").contains(&"/frontend:component".to_string()));
        assert_eq!(names("/dep")[0], "/deploiement-preprod");
        assert_eq!(names("préproduction"), vec!["/deploiement-preprod"]);
        assert!(names("zzz").is_empty());
    }
}
