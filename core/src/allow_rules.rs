//! « Toujours autorisé » (Réglages): the `permissions.allow` rules of the user's Claude Code
//! settings (every project) and of each workspace's `.claude/settings.local.json` (that project,
//! where Claude Code writes what « Toujours » adds: docs/verifications.md, question 2).
//!
//! Functions take paths: the app passes the real files, tests temporary ones. Removing a rule
//! writes through [`claude_settings::write_with_backup`] (`<file>.bak` first).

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
}
