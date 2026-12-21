//! The issue Mirador proposes to write from what a session left: an item « À valider », the
//! comments of a review, an alert. A title and a description, for the user to read again:
//! nothing is created without them.

use crate::review_sheet::{self, ReviewComment};

/// Past this, a title is cut: at the end of its first sentence, else after a whole word.
const MAX_TITLE_CHARS: usize = 90;
/// Shorter, the first sentence says too little to be a title.
const MIN_TITLE_CHARS: usize = 12;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IssueDraft {
    pub title: String,
    /// Markdown.
    pub description: String,
}

impl IssueDraft {
    /// An item « À valider » of a project's STATUS.md.
    pub fn from_validation(item: &str, project: &str) -> Self {
        Self {
            title: title_of(item),
            description: format!(
                "{}\n\n{}",
                item.trim(),
                tr!("« À valider » du STATUS.md de {0}.", project)
            ),
        }
    }

    /// The comments of « À relire ». `request`: what the work was about.
    pub fn from_review(comments: &[ReviewComment], session: &str, request: Option<&str>) -> Self {
        let written: Vec<&ReviewComment> = comments
            .iter()
            .filter(|c| !c.text.trim().is_empty())
            .collect();
        let title = match written.as_slice() {
            [] => String::new(),
            [only] => title_of(&only.text),
            _ => cut(&tr!("Retours de relecture : {0}", session)),
        };
        Self {
            title,
            description: review_sheet::comments_message(comments, request),
        }
    }

    /// An alert on a session: what was seen, and where.
    pub fn from_alert(sentence: &str, session: &str) -> Self {
        Self {
            title: cut(&plain(session)),
            description: format!(
                "{}\n\n{}",
                sentence.trim(),
                tr!("Session « {0} ».", session)
            ),
        }
    }
}

/// The first line without its Markdown marks, or its first sentence when it is long.
fn title_of(text: &str) -> String {
    let line = plain(text.trim().lines().next().unwrap_or_default());
    if line.chars().count() <= MAX_TITLE_CHARS {
        return line.trim_end_matches(['.', ':', ' ']).to_string();
    }
    let sentence = [" : ", ". ", " ; ", "\u{a0}: "]
        .iter()
        .filter_map(|end| line.find(end))
        .filter(|at| {
            let length = line[..*at].chars().count();
            (MIN_TITLE_CHARS..=MAX_TITLE_CHARS).contains(&length)
        })
        .min();
    match sentence {
        Some(at) => line[..at].trim().to_string(),
        None => cut(&line),
    }
}

/// Without `**`, backticks, nor the mark of a list.
fn plain(line: &str) -> String {
    let line = line.trim();
    let line = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .unwrap_or(line);
    line.replace("**", "").replace('`', "").trim().to_string()
}

/// Cut after a whole word, « … » at its end.
fn cut(line: &str) -> String {
    if line.chars().count() <= MAX_TITLE_CHARS {
        return line.to_string();
    }
    let kept: String = line.chars().take(MAX_TITLE_CHARS).collect();
    let kept = kept
        .rsplit_once(' ')
        .map_or(kept.as_str(), |(words, _)| words);
    format!("{}…", kept.trim_end_matches([',', ';', ':', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(text: &str) -> ReviewComment {
        ReviewComment {
            file: "src/app.rs".into(),
            line: Some(12),
            code: Some("let x = 1;".into()),
            text: text.into(),
        }
    }

    #[test]
    fn an_item_to_validate_becomes_an_issue() {
        let long = "**Copies prêtes (Mirador Dev)** : dans un projet avec `pnpm-lock.yaml`, menu « Réglage » de la ligne de la copie, puis lancer une tâche.";
        let draft = IssueDraft::from_validation(long, "mirador");
        assert_eq!(draft.title, "Copies prêtes (Mirador Dev)");
        assert!(draft.description.starts_with(long));
        assert!(
            draft
                .description
                .ends_with("« À valider » du STATUS.md de mirador.")
        );
        assert_eq!(
            IssueDraft::from_validation("- Vérifier `echo $PORT`.", "x").title,
            "Vérifier echo $PORT"
        );
        // No sentence to stop at: whole words.
        let title = IssueDraft::from_validation(&"mot ".repeat(60), "x").title;
        assert!(title.ends_with("mot…"), "{title}");
        assert!(title.chars().count() <= MAX_TITLE_CHARS);
    }

    #[test]
    fn a_review_becomes_one_issue() {
        let one = IssueDraft::from_review(&[comment("Renommer cette variable")], "Export", None);
        assert_eq!(one.title, "Renommer cette variable");
        assert!(one.description.contains("`src/app.rs`, ligne 12"));
        let several = IssueDraft::from_review(
            &[comment("Renommer"), comment(" "), comment("Tester")],
            "Export PDF",
            Some("Exporte les tournées"),
        );
        assert_eq!(several.title, "Retours de relecture : Export PDF");
        assert!(several.description.contains("Exporte les tournées"));
    }

    #[test]
    fn an_alert_names_its_session() {
        let draft = IssueDraft::from_alert("Même commande lancée 6 fois.", "Export PDF");
        assert_eq!(draft.title, "Export PDF");
        assert!(draft.description.contains("Même commande lancée 6 fois."));
        assert!(draft.description.contains("« Export PDF »"));
    }
}
