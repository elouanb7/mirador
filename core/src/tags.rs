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
    carriers(workspaces)
        .into_iter()
        .map(|(name, carriers)| (name, carriers.len()))
        .collect()
}

/// Every tag in use with the workspaces carrying it: the tags by name, each under the first
/// spelling met; its workspaces by name (case and accents aside), each once.
pub fn carriers(workspaces: &[Workspace]) -> Vec<(String, Vec<&Workspace>)> {
    let mut tags: Vec<(String, Vec<&Workspace>)> = Vec::new();
    for workspace in workspaces {
        for tag in &workspace.tags {
            match tags.iter_mut().find(|(name, _)| same(name, tag)) {
                Some((_, list)) => {
                    if !list.iter().any(|w| std::ptr::eq(*w, workspace)) {
                        list.push(workspace);
                    }
                }
                None => tags.push((tag.clone(), vec![workspace])),
            }
        }
    }
    tags.sort_by_cached_key(|(name, _)| (fold(name), name.clone()));
    for (_, list) in &mut tags {
        list.sort_by_cached_key(|w| (fold(&w.name), w.name.clone(), w.id));
    }
    tags
}

/// One workspace's tags once the tag `from` is called `to` (both as typed, cleaned here): every
/// spelling of either becomes `to`, kept once, where the first of them was. Unchanged when one
/// of them cleans to nothing.
pub fn rename(tags: &[String], from: &str, to: &str) -> Vec<String> {
    let (Some(from), Some(to)) = (clean(from), clean(to)) else {
        return tags.to_vec();
    };
    let renamed: Vec<&str> = tags
        .iter()
        .map(|tag| {
            if same(tag, &from) || same(tag, &to) {
                to.as_str()
            } else {
                tag.as_str()
            }
        })
        .collect();
    normalize(&renamed)
}

/// One workspace's tags without `name` (as typed, cleaned here), in any spelling.
pub fn remove(tags: &[String], name: &str) -> Vec<String> {
    let Some(name) = clean(name) else {
        return tags.to_vec();
    };
    tags.iter().filter(|t| !same(t, &name)).cloned().collect()
}

/// A tag the picker lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagChoice {
    pub name: String,
    /// The workspace carries it already.
    pub chosen: bool,
}

/// What the tag picker shows for what is typed in it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TagQuery {
    /// The tags matching (case and accents aside): those starting with the text first, then
    /// those containing it, each group by name. Every tag when nothing is typed.
    pub items: Vec<TagChoice>,
    /// The text typed, cleaned, when no tag is the same: the tag « Créer » would add. `None`
    /// when nothing is typed. Given even when [`full`](Self::full): the picker greys it out.
    pub create: Option<String>,
    /// The workspace has [`MAX_TAGS`] tags already: no other can be added.
    pub full: bool,
}

/// The tag picker's list: `all` the tags known (usually [`in_use`]), `chosen` the workspace's
/// own (listed too when no workspace carries them yet), filtered by `query`. One spelling per
/// tag, the first met in `all` then `chosen`.
pub fn query(query: &str, all: &[String], chosen: &[String]) -> TagQuery {
    let typed = clean(query);
    let needle = typed.as_deref().map(fold).unwrap_or_default();
    let mut known: Vec<String> = Vec::new();
    for tag in all.iter().chain(chosen).filter_map(|t| clean(t)) {
        if !known.iter().any(|k| same(k, &tag)) {
            known.push(tag);
        }
    }
    let create = typed.filter(|t| !known.iter().any(|k| same(k, t)));
    let mut matches: Vec<(bool, String, TagChoice)> = known
        .into_iter()
        .filter_map(|name| {
            let folded = fold(&name);
            let prefix = folded.starts_with(&needle);
            (prefix || folded.contains(&needle)).then(|| {
                let chosen = chosen.iter().any(|c| same(c, &name));
                (!prefix, folded, TagChoice { name, chosen })
            })
        })
        .collect();
    matches.sort_by(|a, b| (a.0, &a.1, &a.2.name).cmp(&(b.0, &b.1, &b.2.name)));
    TagQuery {
        items: matches.into_iter().map(|(_, _, item)| item).collect(),
        create,
        full: normalize(chosen).len() >= MAX_TAGS,
    }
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

    fn workspace(id: i64, name: &str, tags: &[&str]) -> Workspace {
        Workspace {
            id,
            key: format!("/w/{id}"),
            name: name.into(),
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
        }
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn counts_the_tags_in_use() {
        let list = [
            workspace(1, "w", &["Perso", "Maison"]),
            workspace(2, "w", &["perso"]),
            workspace(3, "w", &["Freelance"]),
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

    #[test]
    fn lists_the_workspaces_of_each_tag_by_name() {
        let list = [
            workspace(1, "studio", &["Perso", "Maison"]),
            workspace(2, "Atelier", &["perso"]),
            workspace(3, "école", &["Perso"]),
            workspace(4, "zen", &[]),
        ];
        let tags: Vec<(String, Vec<i64>)> = carriers(&list)
            .into_iter()
            .map(|(name, list)| (name, list.iter().map(|w| w.id).collect()))
            .collect();
        assert_eq!(
            tags,
            vec![
                ("Maison".to_string(), vec![1]),
                // « Atelier », « école », « studio »: accents and case aside.
                ("Perso".to_string(), vec![2, 3, 1]),
            ]
        );
    }

    #[test]
    fn renames_a_tag_in_place() {
        let tags = strings(&["Freelance", "Maison", "Client"]);
        assert_eq!(
            rename(&tags, "maison", " Chez  moi "),
            vec!["Freelance", "Chez moi", "Client"]
        );
        // Case and accents alone.
        assert_eq!(rename(&strings(&["ete"]), "Ete", "Été"), vec!["Été"]);
        // Into a tag it carries already: kept once, where the first was, spelled as typed.
        assert_eq!(
            rename(&strings(&["perso", "Maison"]), "Maison", "Perso"),
            vec!["Perso"]
        );
        assert_eq!(
            rename(
                &strings(&["Maison", "Freelance", "perso"]),
                "maison",
                "Perso"
            ),
            vec!["Perso", "Freelance"]
        );
        // Nothing to rename, or an empty name: unchanged.
        assert_eq!(rename(&tags, "Perso", "Autre"), tags);
        assert_eq!(rename(&tags, "Maison", "   "), tags);
        assert_eq!(rename(&tags, "", "Autre"), tags);
    }

    #[test]
    fn removes_a_tag_in_any_spelling() {
        let tags = strings(&["Freelance", "Été", "Client"]);
        assert_eq!(remove(&tags, " ETE "), vec!["Freelance", "Client"]);
        assert_eq!(remove(&tags, "Perso"), tags);
        assert_eq!(remove(&tags, ""), tags);
    }

    fn names(query: &TagQuery) -> Vec<(&str, bool)> {
        query
            .items
            .iter()
            .map(|i| (i.name.as_str(), i.chosen))
            .collect()
    }

    #[test]
    fn the_picker_lists_every_tag_by_name_when_nothing_is_typed() {
        let all = strings(&["Perso", "Freelance", "Été", "maison"]);
        let result = query("  ", &all, &strings(&["perso", "Nouveau"]));
        assert_eq!(
            names(&result),
            vec![
                ("Été", false),
                ("Freelance", false),
                ("maison", false),
                // Chosen but carried by no workspace yet: listed too.
                ("Nouveau", true),
                ("Perso", true),
            ]
        );
        assert_eq!(result.create, None);
        assert!(!result.full);
    }

    #[test]
    fn the_picker_puts_prefixes_first_then_what_contains_the_text() {
        let all = strings(&["Freelance", "Client Free", "Free", "Perso", "Agence"]);
        let result = query("free", &all, &strings(&["Client Free"]));
        assert_eq!(
            names(&result),
            vec![("Free", false), ("Freelance", false), ("Client Free", true)]
        );
        // « Free » exists: nothing to create.
        assert_eq!(result.create, None);
        // Accents and case aside.
        let result = query("ETE", &strings(&["Comète", "Été", "Perso"]), &[]);
        assert_eq!(names(&result), vec![("Été", false), ("Comète", false)]);
        assert_eq!(result.create, None);
    }

    #[test]
    fn the_picker_offers_to_create_a_new_tag() {
        let all = strings(&["Freelance", "Perso"]);
        let result = query("  Chez   moi ", &all, &[]);
        assert!(result.items.is_empty());
        assert_eq!(result.create.as_deref(), Some("Chez moi"));
        let result = query("Fr", &all, &[]);
        assert_eq!(names(&result), vec![("Freelance", false)]);
        assert_eq!(result.create.as_deref(), Some("Fr"));
        // A chosen tag not saved yet counts as existing.
        assert_eq!(query("nouveau", &all, &strings(&["Nouveau"])).create, None);
        // Cut at the longest tag kept.
        let long = "x".repeat(40);
        assert_eq!(
            query(&long, &all, &[]).create.map(|t| t.chars().count()),
            Some(MAX_TAG_CHARS)
        );
    }

    #[test]
    fn the_picker_says_when_the_workspace_is_full() {
        let chosen: Vec<String> = (0..MAX_TAGS).map(|n| format!("t{n}")).collect();
        let result = query("autre", &chosen, &chosen);
        assert!(result.full);
        assert_eq!(result.create.as_deref(), Some("autre"));
        // Two spellings of one tag count once.
        let mut almost: Vec<String> = chosen[..MAX_TAGS - 1].to_vec();
        almost.push("T0".into());
        assert!(!query("", &almost, &almost).full);
    }
}
