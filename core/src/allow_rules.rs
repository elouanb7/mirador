//! « Toujours autorisé » (Réglages): the `permissions.allow` rules of the user's Claude Code
//! settings (every project) and of each workspace's `.claude/settings.local.json` (that project,
//! where Claude Code writes what « Toujours » adds: docs/verifications.md, question 2).
//!
//! Functions take paths: the app passes the real files, tests temporary ones. Removing or adding
//! rules writes through [`claude_settings::write_with_backup`] (`<file>.bak` first).
//!
//! « Ajouter des règles » takes a text as it was typed or pasted: one rule per line, a command
//! alone, or the JSON of a settings file. [`draft`] says what each becomes, the interface shows
//! it, and only then does [`add`] write the new ones, all at once. The checks follow
//! <https://code.claude.com/docs/en/permissions>: what Claude Code would skip or never match is
//! refused here, with the reason.

use crate::claude_settings;
use serde_json::Value;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleScope {
    /// `~/.claude/settings.json`.
    AllProjects,
    /// `<project>/.claude/settings.local.json`.
    Project,
}

impl RuleScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::AllProjects => tr!("tous les projets"),
            Self::Project => tr!("ce projet"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowRule {
    /// As Claude Code writes it: `Bash(npm test:*)`.
    pub rule: String,
    pub scope: RuleScope,
    /// The workspace's name, for a project rule.
    pub project: Option<String>,
    /// The file that holds it.
    pub file: PathBuf,
}

/// Where Claude Code keeps a project's own rules.
pub fn project_settings_file(folder: &Path) -> PathBuf {
    folder.join(".claude").join("settings.local.json")
}

/// The strings of `permissions.allow`; a missing file has none.
pub fn read_allow(path: &Path) -> io::Result<Vec<String>> {
    Ok(allow_list(&claude_settings::read(path)?))
}

fn allow_list(settings: &Value) -> Vec<String> {
    settings
        .pointer("/permissions/allow")
        .and_then(Value::as_array)
        .map(|rules| {
            rules
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The rules of the user's settings, then those of each project (workspace name, first
/// folder), in that order. A file read twice is listed once; an unreadable one is skipped.
pub fn list(user_settings: &Path, projects: &[(String, PathBuf)]) -> Vec<AllowRule> {
    let mut files: Vec<(PathBuf, RuleScope, Option<String>)> =
        vec![(user_settings.to_path_buf(), RuleScope::AllProjects, None)];
    for (name, folder) in projects {
        let file = project_settings_file(folder);
        if !files.iter().any(|(known, _, _)| *known == file) {
            files.push((file, RuleScope::Project, Some(name.clone())));
        }
    }
    let mut rules = Vec::new();
    for (file, scope, project) in files {
        match read_allow(&file) {
            Ok(list) => rules.extend(list.into_iter().map(|rule| AllowRule {
                rule,
                scope,
                project: project.clone(),
                file: file.clone(),
            })),
            Err(error) => eprintln!("mirador: cannot read {}: {error}", file.display()),
        }
    }
    rules
}

/// What a line of « Ajouter des règles » becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftState {
    /// To be written.
    New,
    /// Already allowed, here or for every project: nothing to write.
    Present,
    /// Claude Code would ignore it: `DraftRule::note` says why.
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRule {
    /// The rule as it will be written; the line as it was typed when it is invalid.
    pub rule: String,
    pub state: DraftState,
    /// Why it is invalid, where it is already, or how wide it opens.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    /// In the text's order, each rule once.
    pub rules: Vec<DraftRule>,
    /// About the whole text: the lists of a settings file that are left out.
    pub note: Option<String>,
}

impl Draft {
    /// The rules to write.
    pub fn new_rules(&self) -> Vec<String> {
        self.in_state(DraftState::New)
    }

    /// The lines Claude Code would ignore, to correct.
    pub fn invalid_lines(&self) -> Vec<String> {
        self.in_state(DraftState::Invalid)
    }

    fn in_state(&self, state: DraftState) -> Vec<String> {
        self.rules
            .iter()
            .filter(|r| r.state == state)
            .map(|r| r.rule.clone())
            .collect()
    }
}

/// The tools a rule can name (<https://code.claude.com/docs/en/tools-reference>). Only used to
/// tell a rule from a command: another capitalized name is taken as a tool too.
const TOOLS: [&str; 24] = [
    "Agent",
    "AskUserQuestion",
    "Bash",
    "Cd",
    "CronCreate",
    "Edit",
    "EnterWorktree",
    "ExitPlanMode",
    "Glob",
    "Grep",
    "LSP",
    "Monitor",
    "MultiEdit",
    "NotebookEdit",
    "PowerShell",
    "Read",
    "ScheduleWakeup",
    "Skill",
    "Task",
    "TodoWrite",
    "WebFetch",
    "WebSearch",
    "Workflow",
    "Write",
];

/// Reads what was typed or pasted. `here`: the rules of the file they would go to; `everywhere`:
/// those of every project.
pub fn draft(text: &str, here: &[String], everywhere: &[String]) -> Draft {
    let (entries, note) = match json_rules(text) {
        Some(Ok((rules, note))) => (rules, note),
        Some(Err(())) => {
            return Draft {
                rules: vec![DraftRule {
                    rule: text.trim().to_string(),
                    state: DraftState::Invalid,
                    note: Some(
                        tr!("JSON illisible : coller le fichier entier, ou une règle par ligne.")
                            .to_string(),
                    ),
                }],
                note: None,
            };
        }
        None => (text.lines().flat_map(split_line).collect(), None),
    };
    let mut draft = Draft {
        rules: Vec::new(),
        note,
    };
    let mut seen: Vec<String> = Vec::new();
    for entry in entries {
        let read = read_rule(&entry);
        let key = same_key(read.as_ref().map_or(entry.as_str(), |(rule, _)| rule));
        if seen.contains(&key) {
            continue;
        }
        let known = |rules: &[String]| rules.iter().any(|r| same_key(r) == key);
        draft.rules.push(match read {
            Err(reason) => DraftRule {
                rule: entry,
                state: DraftState::Invalid,
                note: Some(reason),
            },
            Ok((rule, _)) if known(here) => DraftRule {
                rule,
                state: DraftState::Present,
                note: Some(tr!("Déjà là").to_string()),
            },
            Ok((rule, _)) if known(everywhere) => DraftRule {
                rule,
                state: DraftState::Present,
                note: Some(tr!("Déjà autorisée pour tous les projets").to_string()),
            },
            Ok((rule, note)) => DraftRule {
                rule,
                state: DraftState::New,
                note,
            },
        });
        seen.push(key);
    }
    draft
}

/// The `allow` rules of a pasted JSON: an array, a settings file, or a piece of one. `None`: not
/// JSON, read line by line. An error: it names the lists of a settings file but cannot be read;
/// line by line, its `deny` rules would come out allowed.
#[allow(clippy::type_complexity)]
fn json_rules(text: &str) -> Option<Result<(Vec<String>, Option<String>), ()>> {
    let text = text.trim().trim_end_matches(',');
    let names_lists = ["permissions", "allow", "deny", "ask"]
        .iter()
        .any(|name| has_key(text, name));
    let parsed = [text.to_string(), format!("{{{text}}}")]
        .iter()
        .find_map(|t| serde_json::from_str::<Value>(t).ok());
    let strings = |list: &Value| -> Vec<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|rule| rule.trim().to_string())
            .filter(|rule| !rule.is_empty())
            .collect()
    };
    match parsed {
        Some(list @ Value::Array(_)) => Some(Ok((strings(&list), None))),
        Some(Value::Object(object)) if names_lists => {
            let lists = match object.get("permissions") {
                Some(Value::Object(permissions)) => permissions,
                _ => &object,
            };
            let left_out = ["deny", "ask"]
                .iter()
                .any(|key| lists.get(*key).is_some_and(|l| !strings(l).is_empty()));
            let note = left_out.then(|| {
                tr!("Seule la liste « allow » est reprise, pas « deny » ni « ask ».").to_string()
            });
            Some(Ok((
                lists.get("allow").map(strings).unwrap_or_default(),
                note,
            )))
        }
        _ if names_lists => Some(Err(())),
        _ => None,
    }
}

/// Whether `text` holds the JSON key `name`: `"allow":`, not a command that says "allow".
fn has_key(text: &str, name: &str) -> bool {
    let key = format!("\"{name}\"");
    text.match_indices(&key)
        .any(|(at, _)| text[at + key.len()..].trim_start().starts_with(':'))
}

/// The rules of one line, without what a list, a JSON array or a terminal puts around them:
/// « - `Bash(ls)` », « "Bash(ls)", », « $ npm test ». Blank lines and comments give none.
fn split_line(line: &str) -> Vec<String> {
    let mut line = line.trim();
    for bullet in ["- ", "• ", "* ", "$ "] {
        line = line.strip_prefix(bullet).unwrap_or(line).trim_start();
    }
    let line = line.trim_end_matches(',').trim_end();
    if line.starts_with('#') || line.starts_with("//") || matches!(line, "[" | "]" | "{" | "}") {
        return Vec::new();
    }
    let mut rules = Vec::new();
    let mut start = 0;
    // « Bash(ls), Bash(pwd) »: cut where a rule ends and another tool follows.
    for (at, _) in line.match_indices("),").chain(line.match_indices(")\",")) {
        let end = at + 1;
        let next = line[end..].trim_start_matches(['"', ',', ' ']);
        if end > start && (next.starts_with("mcp__") || tool_of(next).is_some()) {
            rules.push(&line[start..end]);
            start = line.len() - next.len();
        }
    }
    rules.push(&line[start..]);
    rules
        .into_iter()
        .map(unquote)
        .filter(|rule| !rule.is_empty())
        .map(str::to_string)
        .collect()
}

/// Without the quotes or the backquotes around the whole text.
fn unquote(text: &str) -> &str {
    let text = text.trim().trim_end_matches(',');
    for quote in ['"', '`', '\''] {
        if let Some(inner) = text.strip_prefix(quote).and_then(|t| t.strip_suffix(quote)) {
            return inner.trim();
        }
    }
    // Left by the cut of a JSON line: `"Bash(ls)` then `Bash(pwd)"`.
    text.strip_prefix('"')
        .or_else(|| text.strip_suffix(")\"").map(|_| &text[..text.len() - 1]))
        .unwrap_or(text)
        .trim()
}

/// The tool a text names as a rule does, `Bash` or `Bash(…`, with Claude Code's own case.
fn tool_of(text: &str) -> Option<String> {
    let name: &str = &text[..text
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(text.len())];
    let rest = &text[name.len()..];
    if name.is_empty() || !(rest.is_empty() || rest.starts_with('(')) {
        return None;
    }
    let known = TOOLS.iter().find(|tool| tool.eq_ignore_ascii_case(name));
    match known {
        // « read », « edit »… alone are commands or words; `Read` is the tool.
        Some(tool) if rest.starts_with('(') || *tool == name => Some(tool.to_string()),
        None if name.starts_with(|c: char| c.is_ascii_uppercase()) => Some(name.to_string()),
        _ => None,
    }
}

/// The rule as Claude Code reads it, with a word on what it opens; or why it would be ignored.
fn read_rule(entry: &str) -> Result<(String, Option<String>), String> {
    if let Some(name) = entry.strip_prefix("mcp__") {
        return read_mcp_rule(entry, name);
    }
    if let Some(url) = entry
        .strip_prefix("https://")
        .or_else(|| entry.strip_prefix("http://"))
    {
        let host = url.split(['/', ':', '?', '#']).next().unwrap_or_default();
        if !host.is_empty() && !host.contains(' ') {
            return Ok((format!("WebFetch(domain:{host})"), None));
        }
    }
    let Some(tool) = tool_of(entry) else {
        if entry.trim_matches('*').is_empty() {
            return Err(tr!("Claude Code ignore un « * » à la place de l'outil").to_string());
        }
        return Ok(command_rule("Bash", entry));
    };
    let rest = &entry[entry.find('(').unwrap_or(entry.len())..];
    if rest.is_empty() {
        let note = opens_every_command(&tool);
        return Ok((tool, note));
    }
    let Some(inside) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) else {
        return Err(tr!("Il manque la parenthèse fermante").to_string());
    };
    let inside = inside.trim();
    match tool.as_str() {
        _ if inside.is_empty() => Err(tr!("Rien entre les parenthèses").to_string()),
        "Bash" | "PowerShell" => Ok(command_rule(&tool, inside)),
        "Write" | "NotebookEdit" | "MultiEdit" if inside != "*" => Err(tr!(
            "Sans effet dans Claude Code : écrire Edit({0})",
            inside
        )),
        "Glob" | "Grep" if inside != "*" => Err(tr!(
            "Sans effet dans Claude Code : écrire Read({0})",
            inside
        )),
        "WebFetch" if !inside.starts_with("domain:") => Err(tr!(
            "Sans effet dans Claude Code : écrire WebFetch(domain:{0})",
            "docs.rs"
        )),
        _ => Ok((format!("{tool}({inside})"), None)),
    }
}

/// `mcp__<server>`, `mcp__<server>__<tool>`, `mcp__<server>__*`: never parentheses, nor a `*` in
/// the server's name.
fn read_mcp_rule(entry: &str, name: &str) -> Result<(String, Option<String>), String> {
    let server = name.split("__").next().unwrap_or_default();
    if entry.contains('(') {
        Err(tr!("Claude Code ignore les parenthèses sur un outil MCP").to_string())
    } else if server.is_empty() || server.contains('*') {
        Err(tr!("Il faut le nom du serveur MCP : mcp__serveur__*").to_string())
    } else if entry.contains(char::is_whitespace) {
        Err(tr!("Un nom d'outil MCP n'a pas d'espace").to_string())
    } else {
        Ok((entry.to_string(), None))
    }
}

/// `Bash(<command>)`, with how far it goes: one exact command without a `*`, any program when it
/// starts with one.
fn command_rule(tool: &str, command: &str) -> (String, Option<String>) {
    let note = if command.trim_matches('*').is_empty() || command == ":*" {
        opens_every_command(tool)
    } else if command.starts_with('*') {
        Some(tr!("Large : n'importe quel programme").to_string())
    } else if !command.contains('*') {
        Some(tr!("Cette commande exacte, sans autre option").to_string())
    } else {
        None
    };
    (format!("{tool}({command})"), note)
}

fn opens_every_command(tool: &str) -> Option<String> {
    matches!(tool, "Bash" | "PowerShell")
        .then(|| tr!("Très large : toutes les commandes, sans jamais demander").to_string())
}

/// Two ways to write the same rule: `Bash(ls:*)` and `Bash(ls *)`, `Bash(*)` and `Bash`.
fn same_key(rule: &str) -> String {
    for tool in ["Bash", "PowerShell"] {
        let inside = rule
            .strip_prefix(tool)
            .and_then(|r| r.strip_prefix('('))
            .and_then(|r| r.strip_suffix(')'));
        if let Some(inside) = inside {
            return match inside.strip_suffix(":*") {
                _ if inside == "*" => tool.to_string(),
                Some(prefix) => format!("{tool}({prefix} *)"),
                None => rule.to_string(),
            };
        }
    }
    rule.to_string()
}

/// Adds the rules the file's `permissions.allow` does not have yet, at its end, in one write.
/// Returns how many; nothing is written when there is none.
pub fn add(path: &Path, rules: &[String]) -> io::Result<usize> {
    let mut settings = claude_settings::read(path)?;
    let mut known: Vec<String> = allow_list(&settings).iter().map(|r| same_key(r)).collect();
    let mut added = Vec::new();
    for rule in rules {
        let key = same_key(rule);
        if !known.contains(&key) {
            known.push(key);
            added.push(Value::String(rule.clone()));
        }
    }
    if added.is_empty() {
        return Ok(0);
    }
    let count = added.len();
    settings
        .as_object_mut()
        .map(|root| {
            root.entry("permissions")
                .or_insert_with(|| Value::Object(Default::default()))
        })
        .and_then(Value::as_object_mut)
        .map(|permissions| {
            permissions
                .entry("allow")
                .or_insert_with(|| Value::Array(Vec::new()))
        })
        .and_then(Value::as_array_mut)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "`permissions.allow` is not a list",
            )
        })?
        .extend(added);
    claude_settings::write_with_backup(path, &settings)?;
    Ok(count)
}

/// Removes `rule` from the file's `permissions.allow`. Returns false, without writing, when it
/// was not there.
pub fn remove(path: &Path, rule: &str) -> io::Result<bool> {
    let mut settings = claude_settings::read(path)?;
    let Some(rules) = settings
        .pointer_mut("/permissions/allow")
        .and_then(Value::as_array_mut)
    else {
        return Ok(false);
    };
    let before = rules.len();
    rules.retain(|r| r.as_str() != Some(rule));
    if rules.len() == before {
        return Ok(false);
    }
    claude_settings::write_with_backup(path, &settings)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lists_user_then_project_rules() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("home/.claude/settings.json");
        let portail = dir.path().join("code/portail");
        let studio = dir.path().join("code/studio");
        let broken = dir.path().join("code/broken");
        claude_settings::write_with_backup(
            &user,
            &json!({"permissions": {"allow": ["Bash(pnpm *)", 42], "deny": ["Read(.env)"]}}),
        )
        .unwrap();
        claude_settings::write_with_backup(
            &project_settings_file(&portail),
            &json!({"permissions": {"allow": ["Bash(npm test:*)", "WebFetch(domain:docs.rs)"]}}),
        )
        .unwrap();
        std::fs::create_dir_all(broken.join(".claude")).unwrap();
        std::fs::write(project_settings_file(&broken), "{").unwrap();

        let projects = vec![
            ("portail".to_string(), portail.clone()),
            ("portail bis".to_string(), portail.clone()),
            ("studio".to_string(), studio),
            ("broken".to_string(), broken),
        ];
        let rules = list(&user, &projects);
        let words: Vec<(&str, &str, Option<&str>)> = rules
            .iter()
            .map(|r| (r.rule.as_str(), r.scope.label(), r.project.as_deref()))
            .collect();
        assert_eq!(
            words,
            [
                ("Bash(pnpm *)", "tous les projets", None),
                ("Bash(npm test:*)", "ce projet", Some("portail")),
                ("WebFetch(domain:docs.rs)", "ce projet", Some("portail")),
            ]
        );
        assert_eq!(rules[1].file, project_settings_file(&portail));
    }

    #[test]
    fn removes_one_rule_after_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".claude/settings.local.json");
        let original = json!({"permissions": {"allow": ["Bash(ls)", "Bash(npm test:*)"], "ask": []}, "env": {"A": "1"}});
        claude_settings::write_with_backup(&file, &original).unwrap();

        assert!(!remove(&file, "Bash(rm -rf /)").unwrap());
        assert!(!dir.path().join(".claude/settings.local.json.bak").exists());

        assert!(remove(&file, "Bash(ls)").unwrap());
        assert_eq!(
            claude_settings::read(&file).unwrap(),
            json!({"permissions": {"allow": ["Bash(npm test:*)"], "ask": []}, "env": {"A": "1"}})
        );
        assert_eq!(
            claude_settings::read(&dir.path().join(".claude/settings.local.json.bak")).unwrap(),
            original
        );
        assert!(!remove(&dir.path().join("missing.json"), "Bash(ls)").unwrap());
    }

    fn drafted(text: &str) -> Vec<(String, DraftState)> {
        draft(text, &[], &[])
            .rules
            .into_iter()
            .map(|r| (r.rule, r.state))
            .collect()
    }

    fn new_rules(text: &str) -> Vec<String> {
        draft(text, &[], &[]).new_rules()
    }

    #[test]
    fn reads_one_rule_per_line_and_commands_alone() {
        assert_eq!(
            new_rules(
                "pnpm *\n\n# tests\n$ npm test\n- Bash(git commit *)\n  bash(ls:*)  \n`WebSearch`\n\
                 https://docs.rs/serde/latest\nmcp__linear__*\nRead(~/notes/**)"
            ),
            [
                "Bash(pnpm *)",
                "Bash(npm test)",
                "Bash(git commit *)",
                "Bash(ls:*)",
                "WebSearch",
                "WebFetch(domain:docs.rs)",
                "mcp__linear__*",
                "Read(~/notes/**)",
            ]
        );
        // Words that are tools in lower case stay commands; a command keeps its parentheses.
        assert_eq!(
            new_rules("read file\nedit\nnode -e 'f(1), g(2)'"),
            [
                "Bash(read file)",
                "Bash(edit)",
                "Bash(node -e 'f(1), g(2)')"
            ]
        );
        assert!(drafted("  \n\n").is_empty());
    }

    #[test]
    fn reads_pasted_json() {
        let expected = ["Bash(ls *)", "WebFetch(domain:docs.rs)"];
        for text in [
            r#"["Bash(ls *)", "WebFetch(domain:docs.rs)"]"#,
            "\"Bash(ls *)\",\n\"WebFetch(domain:docs.rs)\",",
            r#""Bash(ls *)", "WebFetch(domain:docs.rs)","#,
            "Bash(ls *), WebFetch(domain:docs.rs)",
            r#"{"allow": ["Bash(ls *)", "WebFetch(domain:docs.rs)"]}"#,
            r#""allow": ["Bash(ls *)", "WebFetch(domain:docs.rs)"],"#,
            r#"{"model": "opus", "permissions": {"allow": ["Bash(ls *)", "WebFetch(domain:docs.rs)"]}}"#,
        ] {
            assert_eq!(new_rules(text), expected, "{text}");
        }
    }

    /// A refused command must never come out allowed.
    #[test]
    fn never_allows_the_deny_rules_of_a_pasted_file() {
        let whole = r#"{"permissions": {"allow": ["Bash(ls *)"], "deny": ["Bash(rm *)"], "ask": ["Bash(git push *)"]}}"#;
        let read = draft(whole, &[], &[]);
        assert_eq!(read.new_rules(), ["Bash(ls *)"]);
        assert!(read.note.unwrap().contains("deny"));
        let cut = "\"allow\": [\n\"Bash(ls *)\"\n],\n\"deny\": [\n\"Bash(rm *)\"";
        let read = draft(cut, &[], &[]);
        assert!(read.new_rules().is_empty());
        assert_eq!(read.rules.len(), 1);
        assert!(new_rules(r#"{"deny": ["Bash(rm *)"]}"#).is_empty());
    }

    #[test]
    fn a_command_that_says_allow_is_a_command() {
        let draft = draft(r#"gh api --field "allow" *"#, &[], &[]);
        assert_eq!(draft.rules.len(), 1);
        assert_eq!(draft.rules[0].state, DraftState::New);
    }

    #[test]
    fn refuses_what_claude_code_would_ignore() {
        for line in [
            "*",
            "mcp__*",
            "mcp__linear__list(team:a)",
            "Bash(npm test",
            "Bash()",
            "Write(docs/**)",
            "Grep(docs/**)",
            "WebFetch(https://docs.rs)",
        ] {
            let read = draft(line, &[], &[]);
            assert_eq!(read.rules.len(), 1, "{line}");
            assert_eq!(read.rules[0].state, DraftState::Invalid, "{line}");
            assert_eq!(read.invalid_lines(), [line]);
            assert!(read.rules[0].note.is_some(), "{line}");
        }
        assert_eq!(new_rules("Write\nWrite(*)\nEdit(docs/**)").len(), 3);
    }

    #[test]
    fn says_how_far_a_command_goes() {
        let note = |line: &str| draft(line, &[], &[]).rules[0].note.clone();
        assert!(note("Bash").unwrap().starts_with("Très large"));
        assert!(note("Bash(*)").unwrap().starts_with("Très large"));
        assert!(note("Bash(* --version)").unwrap().starts_with("Large"));
        assert!(note("npm test").unwrap().contains("exacte"));
        assert_eq!(note("npm test *"), None);
        assert_eq!(note("Read"), None);
    }

    #[test]
    fn a_rule_already_there_is_not_written_twice() {
        let here = ["Bash(ls *)".to_string()];
        let everywhere = ["Bash(git status)".to_string()];
        let read = draft(
            "Bash(ls:*)\ngit status\npnpm *\nBash(pnpm:*)",
            &here,
            &everywhere,
        );
        let states: Vec<DraftState> = read.rules.iter().map(|r| r.state).collect();
        assert_eq!(
            states,
            [DraftState::Present, DraftState::Present, DraftState::New]
        );
        assert_eq!(read.new_rules(), ["Bash(pnpm *)"]);
    }

    #[test]
    fn adds_several_rules_in_one_write_after_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".claude/settings.local.json");
        let backup = dir.path().join(".claude/settings.local.json.bak");
        let rules = ["Bash(ls *)", "Bash(pnpm *)"].map(String::from);
        // A project without settings yet: the file is made.
        assert_eq!(add(&file, &rules).unwrap(), 2);
        assert_eq!(read_allow(&file).unwrap(), rules);

        let original = json!({"env": {"A": "1"}, "permissions": {"deny": ["Read(.env)"], "allow": ["Bash(ls:*)"]}});
        claude_settings::write_with_backup(&file, &original).unwrap();
        assert_eq!(add(&file, &rules).unwrap(), 1);
        assert_eq!(
            claude_settings::read(&file).unwrap(),
            json!({"env": {"A": "1"}, "permissions": {"deny": ["Read(.env)"], "allow": ["Bash(ls:*)", "Bash(pnpm *)"]}})
        );
        assert_eq!(claude_settings::read(&backup).unwrap(), original);
        // Nothing new: nothing written.
        std::fs::remove_file(&backup).unwrap();
        assert_eq!(add(&file, &rules).unwrap(), 0);
        assert!(!backup.exists());
    }

    #[test]
    fn leaves_a_file_it_does_not_understand() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        for text in [r#"{"permissions": {"allow": "Bash"}}"#, "{", "[]"] {
            std::fs::write(&file, text).unwrap();
            assert!(add(&file, &["Bash(ls)".to_string()]).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }
}
