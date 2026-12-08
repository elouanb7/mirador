//! A project's own status, read from the `STATUS.md` at the root of its folder.
//!
//! The file is short and written by hand (or by Claude at the end of a task), with sections such
//! as « ## Fait récemment », « ## À valider par … », « ## Prochaine étape », « ## Bloquants ».
//! Reading is tolerant: any heading level, case and accents ignored, extra words after the
//! section name, unknown sections skipped, bullets or plain lines.

use crate::util::mtime_ms;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const STATUS_FILE: &str = "STATUS.md";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectStatus {
    /// « Fait récemment ».
    pub done: Vec<String>,
    /// « À valider » : what the user has to check.
    pub to_validate: Vec<String>,
    /// « Prochaine étape », « Suite ».
    pub next: Vec<String>,
    /// « Bloquants ».
    pub blockers: Vec<String>,
    /// Last modification of the file, in milliseconds since the Unix epoch.
    pub updated_at: Option<i64>,
}

impl ProjectStatus {
    pub fn is_empty(&self) -> bool {
        self.done.is_empty()
            && self.to_validate.is_empty()
            && self.next.is_empty()
            && self.blockers.is_empty()
    }
}

/// Reads `<folder>/STATUS.md`. `None` when the file is missing or unreadable.
pub fn read_project_status(folder: &Path) -> Option<ProjectStatus> {
    let path = folder.join(STATUS_FILE);
    let text = std::fs::read_to_string(&path).ok()?;
    Some(ProjectStatus {
        updated_at: mtime_ms(&path),
        ..parse_project_status(&text)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Done,
    ToValidate,
    Next,
    Blockers,
}

/// Normalized section names (see [`normalize`]), matched as the first words of a heading.
const SECTION_NAMES: [(Section, &[&str]); 4] = [
    (
        Section::Done,
        &["fait recemment", "fait", "termine", "recently done", "done"],
    ),
    (
        Section::ToValidate,
        &[
            "a valider",
            "a verifier",
            "a relire",
            "to validate",
            "to review",
            "to check",
        ],
    ),
    (
        Section::Next,
        &[
            "prochaine etape",
            "prochaines etapes",
            "etape suivante",
            "suite",
            "a suivre",
            "a faire",
            "next steps",
            "next step",
            "next",
            "todo",
        ],
    ),
    (
        Section::Blockers,
        &[
            "bloquants",
            "bloquant",
            "blocages",
            "blocage",
            "blockers",
            "blocker",
            "blocked",
        ],
    ),
];

/// Items that only say there is nothing (« Aucun », « RAS ») are left out.
const NOTHING: [&str; 19] = [
    "aucun",
    "aucune",
    "aucun bloquant",
    "aucun blocage",
    "pas de bloquant",
    "pas de blocage",
    "rien",
    "rien a signaler",
    "rien pour l instant",
    "rien pour le moment",
    "ras",
    "neant",
    "vide",
    "n a",
    "na",
    "none",
    "none yet",
    "nothing",
    "no blockers",
];

/// Reads the sections of a `STATUS.md`. `updated_at` is left empty.
pub fn parse_project_status(text: &str) -> ProjectStatus {
    let mut status = ProjectStatus::default();
    let mut section: Option<Section> = None;
    let mut in_fence = false;
    // Whether the previous line was an item a wrapped line can continue.
    let mut can_continue = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
            can_continue = false;
            continue;
        }
        if in_fence || line.is_empty() || line.starts_with("<!--") {
            can_continue = false;
            continue;
        }
        if let Some(title) = heading(line) {
            section = section_of(title, true);
            can_continue = false;
            continue;
        }
        let bullet = strip_bullet(line);
        // A plain line in bold that names a section (« **Bloquants :** ») acts as a heading.
        if let Some(found) = bullet.is_none().then(|| bold_section(line)).flatten() {
            section = Some(found);
            can_continue = false;
            continue;
        }
        let Some(current) = section else {
            continue;
        };
        let items = match current {
            Section::Done => &mut status.done,
            Section::ToValidate => &mut status.to_validate,
            Section::Next => &mut status.next,
            Section::Blockers => &mut status.blockers,
        };
        let indented = raw.starts_with([' ', '\t']);
        match bullet {
            // A wrapped line of the previous item.
            None if indented && can_continue => {
                if let Some(last) = items.last_mut() {
                    last.push(' ');
                    last.push_str(line);
                }
            }
            _ => {
                let item = bullet.unwrap_or(line);
                if is_nothing(item) {
                    can_continue = false;
                } else {
                    items.push(item.to_string());
                    can_continue = true;
                }
            }
        }
    }
    status
}

/// The title of a Markdown heading (`#` to `######`, then a space), without its marks.
fn heading(line: &str) -> Option<&str> {
    let level = line.chars().take_while(|&c| c == '#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &line[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some(rest.trim().trim_end_matches('#').trim())
}

/// The section a title names. A heading may say more after the name (« À valider par Elouan »,
/// « Bloquants (2) »); a bold line only « par … », as it could be an item in bold.
fn section_of(title: &str, heading: bool) -> Option<Section> {
    let title = normalize(title);
    // « 1. Fait », « 2 - Suite » : leading numbers are not part of the name.
    let title = title.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
    SECTION_NAMES.iter().find_map(|(section, names)| {
        names
            .iter()
            .any(|name| match title.strip_prefix(*name) {
                Some("") => true,
                Some(rest) => rest.starts_with(' ') && (heading || rest.starts_with(" par ")),
                None => false,
            })
            .then_some(*section)
    })
}

/// « **Fait récemment** », « __À valider :__ » : a whole line in bold naming a section.
fn bold_section(line: &str) -> Option<Section> {
    let inner = ["**", "__"].iter().find_map(|mark| {
        let rest = line.strip_prefix(mark)?;
        // The colon may sit inside or outside the bold marks.
        let rest = rest.strip_suffix(':').unwrap_or(rest).trim_end();
        rest.strip_suffix(mark)
    })?;
    section_of(inner.trim().trim_end_matches(':'), false)
}

/// The text of a list item without its marker and checkbox: `- [x] Fait` → `Fait`.
fn strip_bullet(line: &str) -> Option<&str> {
    let rest = if let Some(rest) = line
        .strip_prefix(['-', '*', '+', '•'])
        .filter(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
    {
        rest
    } else {
        // « 1. Item », « 2) Item ».
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        line[digits..]
            .strip_prefix(['.', ')'])
            .filter(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))?
    };
    let rest = rest.trim_start();
    let rest = ["[ ]", "[x]", "[X]"]
        .iter()
        .find_map(|checkbox| rest.strip_prefix(checkbox))
        .unwrap_or(rest);
    Some(rest.trim())
}

fn is_nothing(item: &str) -> bool {
    let item = normalize(item);
    item.is_empty() || NOTHING.contains(&item.as_str())
}

/// Lower case, without accents, punctuation turned into single spaces: « À valider par
/// Elouan : » → `a valider par elouan`.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => "a",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'î' | 'ï' | 'í' | 'ì' => "i",
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
            'ù' | 'û' | 'ü' | 'ú' => "u",
            'ç' => "c",
            'ÿ' => "y",
            'ñ' => "n",
            'œ' => "oe",
            'æ' => "ae",
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => " ",
        };
        if plain == " " && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        out.push_str(plain);
    }
    out.truncate(out.trim_end().len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_the_usual_format() {
        let text = "# État du projet — étape 1, Vérifications
## Fait récemment
- Dépôt monté depuis le zip (`git init`, rien de commité).
- Testés sur ce Mac : décision `PermissionRequest`.
## À valider par Elouan
- Tests à la main dans Cursor.
## Prochaine étape
- Étape 2 : cœur Rust et pont.
## Bloquants
- Xcode 26 à installer avant l'étape 3.
";
        let status = parse_project_status(text);
        assert_eq!(
            status.done,
            strings(&[
                "Dépôt monté depuis le zip (`git init`, rien de commité).",
                "Testés sur ce Mac : décision `PermissionRequest`.",
            ])
        );
        assert_eq!(
            status.to_validate,
            strings(&["Tests à la main dans Cursor."])
        );
        assert_eq!(status.next, strings(&["Étape 2 : cœur Rust et pont."]));
        assert_eq!(
            status.blockers,
            strings(&["Xcode 26 à installer avant l'étape 3."])
        );
        assert_eq!(status.updated_at, None);
    }

    #[test]
    fn tolerates_heading_variants() {
        let text = "### FAIT RECEMMENT :
* Export CSV
# a valider
- [ ] Relire la PR #12
- [x] Tester l'import
## ✅ Suite
1. Brancher Linear
2) Écrire la doc
## Bloquants (2)
+ Accès au serveur de recette
";
        let status = parse_project_status(text);
        assert_eq!(status.done, strings(&["Export CSV"]));
        assert_eq!(
            status.to_validate,
            strings(&["Relire la PR #12", "Tester l'import"])
        );
        assert_eq!(status.next, strings(&["Brancher Linear", "Écrire la doc"]));
        assert_eq!(status.blockers, strings(&["Accès au serveur de recette"]));
    }

    #[test]
    fn plain_lines_unknown_sections_and_nothing() {
        let text = "Préambule hors section.
## Notes
- Ignoré : section inconnue.
## Prochaine étape
Étape 4 : fenêtre principale.
## Bloquants
- Aucun.
- RAS
- —
";
        let status = parse_project_status(text);
        assert!(status.done.is_empty());
        assert!(status.to_validate.is_empty());
        assert_eq!(status.next, strings(&["Étape 4 : fenêtre principale."]));
        assert!(status.blockers.is_empty());
    }

    #[test]
    fn joins_wrapped_lines_and_keeps_nested_items() {
        let text = "## Fait
- Une ligne longue
  qui continue ici.
  - Un sous-point.
- [ ]
- Dernier point.
";
        let status = parse_project_status(text);
        assert_eq!(
            status.done,
            strings(&[
                "Une ligne longue qui continue ici.",
                "Un sous-point.",
                "Dernier point.",
            ])
        );
    }

    #[test]
    fn bold_lines_and_code_fences() {
        let text = "**Fait récemment :**
- Import des sessions
```sh
# pas un titre
cargo test
```
__À valider__
- La fenêtre
**Fait le tri des imports**
## Next steps
- Ship it
";
        let status = parse_project_status(text);
        assert_eq!(status.done, strings(&["Import des sessions"]));
        // A bold item that starts like a section name stays an item.
        assert_eq!(
            status.to_validate,
            strings(&["La fenêtre", "**Fait le tri des imports**"])
        );
        assert_eq!(status.next, strings(&["Ship it"]));
    }

    #[test]
    fn does_not_mistake_words_for_sections() {
        // « Faites » is not « Fait », « #tag » is not a heading.
        let text = "## Faites vos jeux
- rien ici
#Suite
- toujours rien
";
        assert!(parse_project_status(text).is_empty());
    }

    #[test]
    fn reads_the_file_and_its_date() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_project_status(dir.path()), None);
        std::fs::write(dir.path().join(STATUS_FILE), "## Suite\n- Étape 5\n").unwrap();
        let status = read_project_status(dir.path()).unwrap();
        assert_eq!(status.next, strings(&["Étape 5"]));
        assert!(status.updated_at.is_some_and(|at| at > 0));
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize("À valider par Elouan :"), "a valider par elouan");
        assert_eq!(normalize("  ✅ Fait — récemment! "), "fait recemment");
        assert_eq!(section_of("1. Fait", true), Some(Section::Done));
        assert_eq!(section_of("Étape suivante", true), Some(Section::Next));
        assert_eq!(section_of("Bloquants (2)", true), Some(Section::Blockers));
        assert_eq!(section_of("Bloquants (2)", false), None);
        assert_eq!(
            section_of("À valider par Elouan", false),
            Some(Section::ToValidate)
        );
        assert_eq!(section_of("Contexte", true), None);
    }
}
