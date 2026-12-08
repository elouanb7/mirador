//! What a folder says about itself: `mirador.json`, package manifests, README, and the folder
//! list of a `.code-workspace` file.

use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

const MAX_DESCRIPTION_CHARS: usize = 160;

/// Files that make a folder a project rather than a plain container of projects.
const PROJECT_MARKERS: &[&str] = &[
    ".git",
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "go.mod",
    "composer.json",
    "pubspec.yaml",
    "Gemfile",
    "pom.xml",
    "build.gradle",
    "Package.swift",
    "mirador.json",
    "CLAUDE.md",
    "README.md",
    ".claude",
];

/// Optional `mirador.json` at the root of a folder.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct MiradorJson {
    pub name: Option<String>,
    pub client: Option<String>,
    pub keywords: Vec<String>,
    pub description: Option<String>,
    pub linear: Option<LinearRef>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LinearRef {
    pub team: Option<String>,
    pub label: Option<String>,
}

pub fn mirador_json(dir: &Path) -> Option<MiradorJson> {
    let text = std::fs::read_to_string(dir.join("mirador.json")).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn has_project_marker(dir: &Path) -> bool {
    PROJECT_MARKERS.iter().any(|m| dir.join(m).exists())
}

#[derive(Debug, Default, PartialEq)]
pub struct Description {
    pub description: Option<String>,
    pub keywords: Vec<String>,
}

/// Description and keywords from package.json, Cargo.toml, pyproject.toml or composer.json,
/// else the README's first paragraph.
pub fn describe(dir: &Path) -> Description {
    let mut found = Description::default();
    for file in ["package.json", "composer.json"] {
        if let Some(json) = read_json(&dir.join(file)) {
            found.description = found
                .description
                .or_else(|| text_field(&json, "description"));
            found.keywords.extend(string_list(json.get("keywords")));
        }
    }
    for (file, table) in [("Cargo.toml", "package"), ("pyproject.toml", "project")] {
        if let Some(toml) = read_toml(&dir.join(file)) {
            let section = toml.get(table);
            found.description = found.description.or_else(|| {
                section
                    .and_then(|s| s.get("description"))
                    .and_then(toml::Value::as_str)
                    .map(str::to_string)
                    .filter(|d| !d.trim().is_empty())
            });
            if let Some(list) = section
                .and_then(|s| s.get("keywords"))
                .and_then(toml::Value::as_array)
            {
                found
                    .keywords
                    .extend(list.iter().filter_map(|k| k.as_str().map(str::to_string)));
            }
        }
    }
    found.description = found
        .description
        .or_else(|| readme_paragraph(dir))
        .map(|d| plain_text(&d))
        .filter(|d| !d.is_empty())
        .map(|d| crate::util::truncate(&d, MAX_DESCRIPTION_CHARS));
    found
}

/// Markdown and HTML down to plain words: `[text](url)` → text, no `**`, `` ` `` or tags.
pub fn plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['[', '<']) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        if tail.starts_with('<') {
            match tail.find('>') {
                Some(end) => {
                    out.push(' ');
                    rest = &tail[end + 1..];
                }
                None => {
                    out.push_str(tail);
                    rest = "";
                }
            }
            continue;
        }
        let link = tail
            .find("](")
            .and_then(|mid| tail[mid..].find(')').map(|close| (mid, mid + close)));
        match link {
            Some((mid, close)) => {
                out.push_str(&tail[1..mid]);
                rest = &tail[close + 1..];
            }
            None => {
                out.push('[');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn read_toml(path: &Path) -> Option<toml::Table> {
    std::fs::read_to_string(path).ok()?.parse().ok()
}

fn text_field(json: &Value, key: &str) -> Option<String> {
    json.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// First prose paragraph of the README: no title, badge, image or HTML.
fn readme_paragraph(dir: &Path) -> Option<String> {
    let text = ["README.md", "readme.md", "Readme.md", "README"]
        .iter()
        .find_map(|name| std::fs::read_to_string(dir.join(name)).ok())?;
    let mut paragraph = Vec::new();
    for line in text.lines().map(str::trim) {
        let is_prose = !line.is_empty()
            && !line.starts_with('#')
            && !line.starts_with('!')
            && !line.starts_with("[!")
            && !line.starts_with('<')
            && !line.starts_with("```")
            && !line.starts_with('|')
            && !line.starts_with("---");
        if is_prose {
            paragraph.push(line);
        } else if !paragraph.is_empty() {
            break;
        }
    }
    (!paragraph.is_empty()).then(|| paragraph.join(" "))
}

/// Local folders listed by a `.code-workspace` (JSON with comments), resolved against the
/// file's folder. Remote folders (`uri`) are skipped.
pub fn code_workspace_folders(file: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<Value>(&strip_jsonc(&text)) else {
        return Vec::new();
    };
    let base = file.parent().unwrap_or(Path::new("."));
    json.get("folders")
        .and_then(Value::as_array)
        .map(|folders| {
            folders
                .iter()
                .filter_map(|f| f.get("path").and_then(Value::as_str))
                .map(|p| base.join(p))
                .collect()
        })
        .unwrap_or_default()
}

/// Removes `//` and `/* */` comments and trailing commas, leaving strings untouched.
pub fn strip_jsonc(text: &str) -> String {
    remove_trailing_commas(&remove_comments(text))
}

/// Calls `on_code` for each character outside strings, and copies strings as they are.
/// `on_code` returns how many characters it consumed (at least one).
fn scan_outside_strings(
    text: &str,
    mut on_code: impl FnMut(&[char], usize, &mut String) -> usize,
) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '"' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i = (i + 1).min(chars.len());
            out.extend(&chars[start..i]);
        } else {
            i += on_code(&chars, i, &mut out).max(1);
        }
    }
    out
}

fn remove_comments(text: &str) -> String {
    scan_outside_strings(text, |chars, i, out| match (chars[i], chars.get(i + 1)) {
        ('/', Some('/')) => chars[i..].iter().take_while(|c| **c != '\n').count(),
        ('/', Some('*')) => {
            let end = (i + 2..chars.len().saturating_sub(1))
                .find(|&j| chars[j] == '*' && chars[j + 1] == '/')
                .map_or(chars.len(), |j| j + 2);
            end - i
        }
        (c, _) => {
            out.push(c);
            1
        }
    })
}

fn remove_trailing_commas(text: &str) -> String {
    scan_outside_strings(text, |chars, i, out| {
        let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
        if chars[i] != ',' || !matches!(next, Some('}' | ']')) {
            out.push(chars[i]);
        }
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn strips_comments_and_trailing_commas() {
        let text = "{\n // folders\n \"folders\": [ {\"path\": \"a//b\"}, /* x */ ],\n \"s\": \"a, ]\",\n}";
        let json: Value = serde_json::from_str(&strip_jsonc(text)).unwrap();
        assert_eq!(json["folders"][0]["path"], "a//b");
        assert_eq!(json["s"], "a, ]");
    }

    #[test]
    fn markdown_becomes_plain_text() {
        assert_eq!(
            plain_text("Made with [Nuxt 3](https://nuxt.com) et **Rust**<br> `vite`"),
            "Made with Nuxt 3 et Rust vite"
        );
        assert_eq!(plain_text("**Interfaces**<br>"), "Interfaces");
        assert_eq!(plain_text("a [b c"), "a [b c");
    }

    #[test]
    fn reads_folders_relative_to_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("w.code-workspace");
        fs::write(
            &file,
            r#"{"folders": [{"path": "."}, {"path": "../other"}, {"uri": "vscode-remote://x"}]}"#,
        )
        .unwrap();
        assert_eq!(
            code_workspace_folders(&file),
            vec![dir.path().join("."), dir.path().join("../other")]
        );
    }

    #[test]
    fn describes_from_manifests_then_readme() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"x\"\ndescription = \"Un outil Rust\"\nkeywords = [\"cli\"]\n",
        )
        .unwrap();
        assert_eq!(
            describe(dir.path()),
            Description {
                description: Some("Un outil Rust".into()),
                keywords: vec!["cli".into()]
            }
        );

        let other = tempfile::tempdir().unwrap();
        fs::write(
            other.path().join("README.md"),
            "# Titre\n\n[![badge](x)](y)\n\nLa tour de contrôle\nde tes sessions.\n\nSuite.",
        )
        .unwrap();
        assert_eq!(
            describe(other.path()).description.as_deref(),
            Some("La tour de contrôle de tes sessions.")
        );
    }
}
