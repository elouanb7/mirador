//! Workspace tags: the user's own categories (« Freelance », « Perso », « Maison »), to filter
//! the overview and the sidebar. Nothing is guessed: a workspace has only the tags given to it.

use crate::model::Workspace;

/// Longest tag kept, in characters.
pub const MAX_TAG_CHARS: usize = 32;
/// Most tags on one workspace.
pub const MAX_TAGS: usize = 8;

/// One tag as typed: spaces trimmed and collapsed, cut at [`MAX_TAG_CHARS`]; `None` when empty.
pub fn clean(tag: &str) -> Option<String> {
    let tag: String = tag
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TAG_CHARS)
        .collect();
    let tag = tag.trim().to_string();
    (!tag.is_empty()).then_some(tag)
}

/// The tags to store: cleaned, the first spelling kept when two differ only by case or accents,
/// at most [`MAX_TAGS`].
pub fn normalize<S: AsRef<str>>(tags: &[S]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for tag in tags.iter().filter_map(|t| clean(t.as_ref())) {
        if !kept.iter().any(|k| same(k, &tag)) {
            kept.push(tag);
        }
        if kept.len() == MAX_TAGS {
            break;
        }
    }
    kept
}

/// Two tags are the same when they differ only by case or accents.
pub fn same(a: &str, b: &str) -> bool {
    fold(a) == fold(b)
}

fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ÿ' => 'y',
            other => other,
        })
        .collect()
}

/// Every tag in use, with how many workspaces carry it, by name. Two spellings of one tag count
/// as one, under the first met.
pub fn in_use(workspaces: &[Workspace]) -> Vec<(String, usize)> {
    let mut tags: Vec<(String, usize)> = Vec::new();
    for tag in workspaces.iter().flat_map(|w| w.tags.iter()) {
        match tags.iter_mut().find(|(name, _)| same(name, tag)) {
            Some((_, count)) => *count += 1,
            None => tags.push((tag.clone(), 1)),
        }
    }
    tags.sort_by_key(|(name, _)| fold(name));
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_dedupes() {
        assert_eq!(clean("  Free   lance "), Some("Free lance".into()));
        assert_eq!(clean("   "), None);
        assert_eq!(
            clean(&"x".repeat(40)).unwrap().chars().count(),
            MAX_TAG_CHARS
        );
        assert_eq!(
            normalize(&["Perso", "perso", " Freelance", "", "Été", "ete"]),
            vec!["Perso", "Freelance", "Été"]
        );
        let many: Vec<String> = (0..12).map(|n| format!("t{n}")).collect();
        assert_eq!(normalize(&many).len(), MAX_TAGS);
    }

    #[test]
    fn counts_the_tags_in_use() {
        let workspace = |tags: &[&str]| Workspace {
            id: 1,
            key: "k".into(),
            name: "w".into(),
            client: None,
            folders: Vec::new(),
            code_workspace: None,
            keywords: Vec::new(),
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: crate::model::WorkspaceStatus::Validated,
            sources: Vec::new(),
            pinned: false,
            tags: tags.iter().map(|t| t.to_string()).collect(),
        };
        let list = [
            workspace(&["Perso", "Maison"]),
            workspace(&["perso"]),
            workspace(&["Freelance"]),
        ];
        assert_eq!(
            in_use(&list),
            vec![
                ("Freelance".to_string(), 1),
                ("Maison".to_string(), 1),
                ("Perso".to_string(), 2)
            ]
        );
    }
}
