//! A chat message as Claude Code receives it, and what each way of sending can carry.
//!
//! Mirador has two ways in (docs/decisions.md, « Chat ⌘K ») and neither talks to a model:
//!
//! - a new session: the extension's link (`<editor>://anthropic.claude-code/open?prompt=…`)
//!   pre-fills the request, the user sends it from the editor. The link takes `prompt` and
//!   `session` only (https://code.claude.com/docs/en/vs-code, « URI handler »);
//! - a follow-up: the message is pasted into the conversation open in the editor, then sent
//!   (`follow_up`).
//!
//! What goes through both:
//!
//! - the text, and a `/` command at its start ([`super::commands`]);
//! - files, as `@path` mentions: Claude Code includes a mentioned file's content (an image's
//!   too, read like its `Read` tool does), and Claude reads it with its tools otherwise
//!   (https://code.claude.com/docs/en/common-workflows, « Reference files and directories »,
//!   « Work with images »: an image can be given by its path). A file of the project is
//!   mentioned where it is. A file from elsewhere, or an image pasted into Mirador, is first
//!   copied into the project, under `.mirador/attachments/`, ignored by git: Claude Code reads
//!   the session's folder without asking, not the rest of the disk
//!   (https://code.claude.com/docs/en/permissions, « Working directories »).
//!
//! The model and the effort ([`SessionChoice`]):
//!
//! - in a conversation open in the editor, `/model opus` and `/effort high` sent as messages:
//!   with their argument they open no picker, and Claude Code applies them « for this session
//!   only », leaving the user's defaults alone (checked with the `claude` of the extension
//!   2.1.347, in stream-json as the extension runs it);
//! - a session started in Mirador's terminal takes them at launch (`claude --model --effort`),
//!   for that session only. Once it runs, they change on the screen of `/model`, for this session
//!   only (`hosted::live`): `/model opus` typed in a terminal would become everyone's default;
//! - the extension's link has no parameter for them: a new conversation opens in the editor
//!   with the user's defaults, then they change in the conversation.

use super::links::ATTACHMENTS_FOLDER;
use super::{Route, relative_to, resolved};
use crate::model::PermissionMode;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Largest file Mirador copies into a project.
pub const MAX_ATTACHMENT_BYTES: u64 = 20 * 1024 * 1024;
/// Mirador's copies are removed after this long.
const KEEP_ATTACHMENTS: Duration = Duration::from_secs(7 * 24 * 3600);

/// A model of the picker: Claude Code's alias and how it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOption {
    /// `opus`, as `/model` and `--model` take it.
    pub alias: String,
    /// « Opus 5.5 ».
    pub label: String,
    /// « par défaut », « plus rapide ».
    pub detail: String,
}

/// An effort level of the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffortOption {
    /// `xhigh`, as Claude Code writes it.
    pub level: String,
    /// « Très élevé ».
    pub label: String,
    /// 1 to 5, for its bars.
    pub rank: u8,
}

/// The models of Claude Code's aliases (https://code.claude.com/docs/en/model-config), as of its
/// version 2.1.354: an older one still answers « opus » and « sonnet » with the 5.5 models.
pub fn models() -> Vec<ModelOption> {
    [
        ("opus", "Opus 5.6", tr!("par défaut")),
        ("fable", "Fable 5.2", tr!("le plus capable")),
        ("sonnet", "Sonnet 5.6", tr!("plus rapide")),
        ("haiku", "Haiku 5.5", tr!("le plus léger")),
    ]
    .into_iter()
    .map(|(alias, label, detail)| ModelOption {
        alias: alias.into(),
        label: label.into(),
        detail: detail.into(),
    })
    .collect()
}

/// The effort levels, lowest first.
pub fn efforts() -> Vec<EffortOption> {
    [
        ("low", tr!("Faible")),
        ("medium", tr!("Moyen")),
        ("high", tr!("Élevé")),
        ("xhigh", tr!("Très élevé")),
        ("max", "Max"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (level, label))| EffortOption {
        level: level.into(),
        label: label.into(),
        rank: i as u8 + 1,
    })
    .collect()
}

/// The model, the effort and Ultracode the user picked in Mirador; `None`: left as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionChoice {
    /// An alias of [`models`], or a model of `account`.
    pub model: Option<String>,
    /// Who pays a session started here ([`crate::session_accounts`]): a provider's id, or
    /// `subscription`; `None`: the default account of the settings.
    pub account: Option<String>,
    /// A level of [`efforts`].
    pub effort: Option<String>,
    /// « Ultracode » : dynamic workflows on every task of the session.
    pub ultracode: Option<bool>,
    /// How freely a session started here works; `None`: Claude Code's own setting.
    pub permission_mode: Option<PermissionMode>,
}

impl SessionChoice {
    fn known_model(&self) -> Option<&str> {
        let alias = self.model.as_deref()?;
        models().iter().any(|m| m.alias == alias).then_some(alias)
    }

    fn known_effort(&self) -> Option<&str> {
        let level = self.effort.as_deref()?;
        efforts().iter().any(|e| e.level == level).then_some(level)
    }

    /// The commands to send in the conversation, in order, before the user's message.
    pub fn commands(&self) -> Vec<String> {
        let mut commands = Vec::new();
        if let Some(model) = self.known_model() {
            commands.push(format!("/model {model}"));
        }
        if let Some(effort) = self.known_effort() {
            commands.push(format!("/effort {effort}"));
        }
        if let Some(on) = self.ultracode {
            commands.push(format!(
                "/effort ultracode {}",
                if on { "on" } else { "off" }
            ));
        }
        commands
    }

    /// The options of `claude` for a session started in Mirador's terminal. `--effort` takes
    /// one value: Ultracode goes before the level.
    pub fn launch_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(model) = self.known_model() {
            args.extend(["--model".to_string(), model.to_string()]);
        }
        let effort = if self.ultracode == Some(true) {
            Some("ultracode")
        } else {
            self.known_effort()
        };
        if let Some(effort) = effort {
            args.extend(["--effort".to_string(), effort.to_string()]);
        }
        if let Some(mode) = self.permission_mode {
            args.extend(["--permission-mode".to_string(), mode.as_str().to_string()]);
        }
        args
    }
}

/// Whether `text` is one of [`SessionChoice::commands`]: `/model` and `/effort` with a value
/// Mirador knows. Without one, they open the extension's picker.
pub fn sets_model_or_effort(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.as_slice() {
        ["/model", alias] => models().iter().any(|m| m.alias == *alias),
        ["/effort", level] => efforts().iter().any(|e| e.level == *level),
        ["/effort", "ultracode", "on" | "off"] => true,
        _ => false,
    }
}

/// The alias of [`models`] for a model as a transcript names it: its id (`claude-opus-5-5`) or
/// its label (« Opus 5.5 », as `/model` answers).
pub fn model_alias(model: &str) -> Option<String> {
    let label = crate::conversation::model_label(model).to_lowercase();
    models()
        .into_iter()
        .map(|m| m.alias)
        .find(|alias| label.split_whitespace().next() == Some(alias))
}

/// What the composer can carry for a way of sending, with a line for what it cannot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    /// The model and the effort can be chosen from Mirador.
    pub model_and_effort: bool,
    /// Why not, or how the choice goes, in a line.
    pub model_and_effort_help: String,
    /// `@` mentions, files and images.
    pub attachments: bool,
    pub attachments_help: String,
    /// What `/` offers.
    pub commands_help: String,
}

pub fn capabilities(route: Route) -> Capabilities {
    let (model_help, commands_help) = match route {
        Route::NewSession => (
            tr!(
                "L'extension ouvre une nouvelle conversation avec le modèle et l'effort par défaut. Ils se changent ici dès que la conversation est ouverte."
            ),
            tr!("La commande part pré-remplie avec la demande, envoyée depuis l'éditeur."),
        ),
        Route::FollowUp => (
            tr!(
                "Pour cette conversation seulement, à partir du prochain message. Le réglage par défaut ne change pas."
            ),
            tr!("Les commandes qui ouvrent une fenêtre de l'extension se lancent dans l'éditeur."),
        ),
    };
    Capabilities {
        model_and_effort: route == Route::FollowUp,
        model_and_effort_help: model_help.to_string(),
        attachments: true,
        attachments_help: tr!("Les fichiers hors du projet sont copiés dans .mirador/attachments, ignoré par git, puis cités avec @.").to_string(),
        commands_help: commands_help.to_string(),
    }
}

/// How they go to a session running in Mirador's terminal.
pub fn hosted_model_help() -> String {
    tr!("Pour cette conversation seulement, tout de suite, même pendant que Claude travaille.")
        .to_string()
}

/// Why a session paid with another provider's key keeps its model and its effort.
pub fn fixed_model_help(provider: &str) -> String {
    tr!(
        "Se choisissent au lancement pour une session payée avec une clé {0}.",
        provider
    )
}

/// « Accès complet » picked while Claude works.
pub fn full_access_after_turn() -> String {
    tr!("Une fois le tour de Claude fini : Claude Code redémarre pour l’accès complet.").to_string()
}

/// How they go to a session started in Mirador's terminal.
pub fn hosted_launch_model_help() -> String {
    tr!("Pour cette conversation seulement. Le réglage par défaut ne change pas.").to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ComposeError {
    #[error("{}", tr!("Le message est vide."))]
    Empty,
    #[error("{}", tr!("Fichier introuvable : {0}", .0))]
    Missing(String),
    #[error("{}", tr!("{0} dépasse 20 Mo : il n'est pas joint.", .0))]
    TooLarge(String),
    #[error("{}", tr!("Copie impossible dans le projet : {0}", .0))]
    Copy(String),
}

/// How the files of a message are mentioned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cited {
    /// From the folder: for a session that starts there.
    FromFolder,
    /// By their full path: for a session that already works. Claude Code reads a mention from the
    /// folder it is in now, which changes as it goes (`cd api`): it would find nothing there, and
    /// say nothing of it.
    ByFullPath,
}

/// The message as Claude Code gets it: the text, then a line of `@` mentions for the files
/// of the project (`mentions`, relative to `folder`) and the joined files (`attachments`,
/// absolute paths; those outside `folder` are copied into the project first). `folder`: the
/// session's folder, or the one a new session starts in.
pub fn compose(
    folder: &Path,
    text: &str,
    mentions: &[String],
    attachments: &[PathBuf],
    cited: Cited,
) -> Result<String, ComposeError> {
    let text = text.trim();
    let mut paths: Vec<String> = Vec::new();
    for mention in mentions {
        let mention = mention.trim().trim_start_matches('@');
        if !mention.is_empty() && !paths.iter().any(|p| p == mention) {
            paths.push(mention.to_string());
        }
    }
    for attachment in attachments {
        let path = stage(folder, attachment)?;
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let root = resolved(folder);
    let line = paths
        .iter()
        .map(|path| match cited {
            Cited::FromFolder => mention(path),
            Cited::ByFullPath => mention(&root.join(path).to_string_lossy()),
        })
        .collect::<Vec<_>>()
        .join(" ");
    match (text.is_empty(), line.is_empty()) {
        (true, true) => Err(ComposeError::Empty),
        (false, true) => Ok(text.to_string()),
        (true, false) => Ok(line),
        // After a command, the mentions are its arguments: on the same line.
        (false, false) if text.starts_with('/') && !text.contains('\n') => {
            Ok(format!("{text} {line}"))
        }
        (false, false) => Ok(format!("{text}\n\n{line}")),
    }
}

/// `@src/a.ts`; `@"dossier avec espaces/a.md"` when the path has spaces.
pub fn mention(path: &str) -> String {
    if path.chars().any(char::is_whitespace) {
        format!("@\"{path}\"")
    } else {
        format!("@{path}")
    }
}

/// The path to mention for a joined file: where it is when inside the project, else its copy
/// under `.mirador/attachments/` (created with a `.gitignore` that hides the whole folder
/// from git; copies older than a week are removed).
pub fn stage(folder: &Path, file: &Path) -> Result<String, ComposeError> {
    let shown = file.display().to_string();
    let meta = fs::metadata(file).map_err(|_| ComposeError::Missing(shown.clone()))?;
    if !meta.is_file() {
        return Err(ComposeError::Missing(shown));
    }
    let root = resolved(folder);
    if let Some(inside) = relative_to(&resolved(file), &root) {
        return Ok(inside);
    }
    if meta.len() > MAX_ATTACHMENT_BYTES {
        return Err(ComposeError::TooLarge(file_name(file)));
    }
    let copy_error = |e: std::io::Error| ComposeError::Copy(e.to_string());
    let attachments = root.join(ATTACHMENTS_FOLDER);
    fs::create_dir_all(&attachments).map_err(copy_error)?;
    let ignore = root.join(".mirador/.gitignore");
    if !ignore.exists() {
        fs::write(
            &ignore,
            "# Copies of files joined to Claude Code from Mirador.\n*\n",
        )
        .map_err(copy_error)?;
    }
    remove_old(&attachments);
    let name = format!("{}-{}", stamp(), safe_name(&file_name(file)));
    fs::copy(file, attachments.join(&name)).map_err(copy_error)?;
    Ok(format!("{ATTACHMENTS_FOLDER}/{name}"))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "fichier".to_string())
}

/// A name a mention reads without quotes: letters, digits, `.`, `-`, `_`; the rest becomes
/// `-`.
fn safe_name(name: &str) -> String {
    let mut safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    while safe.contains("--") {
        safe = safe.replace("--", "-");
    }
    let safe = safe.replace("-.", ".");
    let safe = safe.trim_matches('-').to_string();
    if safe.is_empty() || safe.starts_with('.') {
        format!("fichier{safe}")
    } else {
        safe
    }
}

/// `20261207-174101`, local time.
fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn remove_old(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > KEEP_ATTACHMENTS);
        if old && entry.path().is_file() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// What the word under the caret asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// `@que`: a file of the project to mention.
    Mention,
    /// `/com` at the very start of the message: a command.
    Command,
}

/// The word the caret is in, when it opens a list: its kind, what follows its `@` or `/`,
/// and where it sits in the text, in UTF-16 units (the editors' offsets: NSString, JS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub query: String,
    /// First unit of the word (its `@` or `/`).
    pub start: usize,
    /// One past its last unit, caret or not.
    pub end: usize,
}

/// The `@…` or leading `/…` word the caret (a UTF-16 offset) is in, if any. A `/` counts
/// only as the message's first character (Claude Code reads a command there only); a word
/// with a second `/` after it is a path, not a command.
pub fn token_at(text: &str, caret: usize) -> Option<Token> {
    // (UTF-16 offset, char) of each character, then the end.
    let mut units = Vec::with_capacity(text.len());
    let mut offset = 0;
    for c in text.chars() {
        units.push((offset, c));
        offset += c.len_utf16();
    }
    let total = offset;
    if caret > total {
        return None;
    }
    // The characters before and after the caret.
    let split = units.partition_point(|(at, _)| *at < caret);
    if split < units.len() && units[split].0 != caret {
        // Inside a surrogate pair: not a place a caret stands.
        return None;
    }
    let mut first = split;
    while first > 0 && !units[first - 1].1.is_whitespace() {
        first -= 1;
    }
    let mut last = split;
    while last < units.len() && !units[last].1.is_whitespace() {
        last += 1;
    }
    if first == split {
        // Nothing typed before the caret in this word.
        return None;
    }
    let start = units[first].0;
    let end = units.get(last).map_or(total, |(at, _)| *at);
    let typed: String = units[first..split].iter().map(|(_, c)| *c).collect();
    let (kind, query) = match typed.strip_prefix('@') {
        Some(query) => (TokenKind::Mention, query),
        None => {
            let query = typed.strip_prefix('/')?;
            if start != 0 || query.contains('/') {
                return None;
            }
            (TokenKind::Command, query)
        }
    };
    Some(Token {
        kind,
        query: query.to_string(),
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_word_under_the_caret() {
        let mention = token_at("voir @src/ma", 12).unwrap();
        assert_eq!(mention.kind, TokenKind::Mention);
        assert_eq!(mention.query, "src/ma");
        assert_eq!((mention.start, mention.end), (5, 12));
        // The caret in the middle: the query stops there, the word goes on.
        let middle = token_at("voir @src/main.rs ensuite", 9).unwrap();
        assert_eq!(middle.query, "src");
        assert_eq!((middle.start, middle.end), (5, 17));
        // A bare `@` opens the list too.
        assert_eq!(token_at("@", 1).unwrap().query, "");

        let command = token_at("/rev", 4).unwrap();
        assert_eq!(command.kind, TokenKind::Command);
        assert_eq!(command.query, "rev");
        assert_eq!(
            token_at("/frontend:deploy", 16).unwrap().query,
            "frontend:deploy"
        );

        // Not at the start, a path, an address, nothing typed yet.
        assert_eq!(token_at("lance /review", 13), None);
        assert_eq!(token_at("/usr/bin", 8), None);
        assert_eq!(token_at("ecrire a moi@exemple.fr", 23), None);
        assert_eq!(token_at("voir @src ", 10), None);
        assert_eq!(token_at("", 0), None);
        assert_eq!(token_at("abc", 9), None);
    }

    #[test]
    fn counts_in_utf16_units() {
        // « é » is one unit, « 🙂 » two.
        let text = "été 🙂 @réu";
        let token = token_at(text, 11).unwrap();
        assert_eq!(token.query, "réu");
        assert_eq!((token.start, token.end), (7, 11));
        // Inside the surrogate pair.
        assert_eq!(token_at(text, 5), None);
    }

    #[test]
    fn composes_text_and_mentions() {
        let project = tempfile::tempdir().unwrap();
        let folder = project.path();
        assert_eq!(
            compose(folder, "  Lance les tests. ", &[], &[], Cited::FromFolder).unwrap(),
            "Lance les tests."
        );
        assert_eq!(
            compose(
                folder,
                "Comme dans la capture.",
                &["src/planning/rules.ts".into(), "@docs/mes notes.md".into()],
                &[],
                Cited::FromFolder
            )
            .unwrap(),
            "Comme dans la capture.\n\n@src/planning/rules.ts @\"docs/mes notes.md\""
        );
        assert_eq!(
            compose(
                folder,
                "/compact",
                &["src/a.ts".into()],
                &[],
                Cited::FromFolder
            )
            .unwrap(),
            "/compact @src/a.ts"
        );
        assert_eq!(
            compose(folder, " ", &[], &[], Cited::FromFolder),
            Err(ComposeError::Empty)
        );
    }

    #[test]
    fn a_session_at_work_gets_full_paths() {
        let project = tempfile::tempdir().unwrap();
        let folder = resolved(project.path());
        fs::write(folder.join("a.ts"), "x").unwrap();
        let full = |path: &str| folder.join(path).to_string_lossy().into_owned();
        assert_eq!(
            compose(
                project.path(),
                "Va",
                &["src/b.ts".into()],
                &[folder.join("a.ts")],
                Cited::ByFullPath
            )
            .unwrap(),
            format!("Va\n\n@{} @{}", full("src/b.ts"), full("a.ts"))
        );
    }

    #[test]
    fn copies_outside_files_into_the_project() {
        let project = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let folder = project.path();
        // Inside the project: mentioned where it is.
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::write(folder.join("src/a.ts"), "x").unwrap();
        assert_eq!(stage(folder, &folder.join("src/a.ts")).unwrap(), "src/a.ts");
        // Outside: copied, the folder hidden from git.
        let capture = elsewhere.path().join("capture planning (1).png");
        fs::write(&capture, [137, 80, 78, 71]).unwrap();
        let message = compose(
            folder,
            "Le dimanche, comme sur la capture.",
            &[],
            &[capture],
            Cited::FromFolder,
        )
        .unwrap();
        let mention = message.rsplit("\n\n").next().unwrap();
        assert!(mention.starts_with("@.mirador/attachments/"), "{mention}");
        assert!(mention.ends_with("-capture-planning-1.png"), "{mention}");
        let copied = resolved(folder).join(mention.trim_start_matches('@'));
        assert_eq!(fs::read(copied).unwrap(), [137, 80, 78, 71]);
        assert_eq!(
            fs::read_to_string(resolved(folder).join(".mirador/.gitignore"))
                .unwrap()
                .lines()
                .last(),
            Some("*")
        );
        assert!(matches!(
            stage(folder, &elsewhere.path().join("absent.png")),
            Err(ComposeError::Missing(_))
        ));
    }

    #[test]
    fn names_and_levels() {
        assert_eq!(safe_name("capture d’écran 1.png"), "capture-d-écran-1.png");
        assert_eq!(safe_name(".env"), "fichier.env");
        assert_eq!(models()[0].alias, "opus");
        assert_eq!(efforts().last().unwrap().rank, 5);
        assert!(capabilities(Route::FollowUp).model_and_effort);
        assert!(!capabilities(Route::NewSession).model_and_effort);
    }

    #[test]
    fn the_model_and_the_effort_as_commands_and_options() {
        let choice = SessionChoice {
            model: Some("fable".into()),
            effort: Some("xhigh".into()),
            ultracode: Some(true),
            permission_mode: Some(PermissionMode::FullAccess),
            account: None,
        };
        assert_eq!(
            choice.commands(),
            ["/model fable", "/effort xhigh", "/effort ultracode on"]
        );
        assert_eq!(
            choice.launch_args(),
            [
                "--model",
                "fable",
                "--effort",
                "ultracode",
                "--permission-mode",
                "bypassPermissions"
            ]
        );
        assert!(choice.commands().iter().all(|c| sets_model_or_effort(c)));
        assert!(SessionChoice::default().commands().is_empty());
        // Nothing but what the lists offer ever reaches a command line.
        let unknown = SessionChoice {
            model: Some("opus; rm".into()),
            effort: Some("énorme".into()),
            ..SessionChoice::default()
        };
        assert!(unknown.commands().is_empty() && unknown.launch_args().is_empty());
        assert!(!sets_model_or_effort("/model"));
        assert!(!sets_model_or_effort("/model opus et réponds"));
    }

    #[test]
    fn the_alias_of_an_id_or_a_label() {
        assert_eq!(model_alias("claude-opus-5-5").as_deref(), Some("opus"));
        assert_eq!(model_alias("claude-opus-5-5[1m]").as_deref(), Some("opus"));
        assert_eq!(model_alias("Fable 5.2").as_deref(), Some("fable"));
        assert_eq!(model_alias("autre-modele"), None);
    }
}
