//! The user's tags as Swift sees them: the tags in use with their workspaces, renaming and
//! deleting one everywhere, and the tag picker's list. The work is in `mirador_core::tags` and
//! the store; this file only words it and crosses the bridge.

use super::{CoreError, MiradorCore, failed};
use mirador_core::model::{Workspace, WorkspaceStatus};
use mirador_core::tags::{self, MAX_TAGS};
use mirador_core::{present, tr, trn};

/// A tag in use, for the filters, the tag menus and « Tags » in Réglages.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TagView {
    pub name: String,
    /// Workspaces carrying it.
    pub count: u32,
    /// « 1 workspace », « 3 workspaces ».
    #[uniffi(default = "")]
    pub count_label: String,
    /// The workspaces carrying it (hidden ones aside), by name.
    #[uniffi(default = [])]
    pub workspaces: Vec<TagWorkspaceView>,
}

/// A workspace carrying a tag.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TagWorkspaceView {
    pub id: i64,
    pub name: String,
    /// « COO·TOURNÉES », as on its card.
    pub callsign: String,
}

/// The tag picker's list for what is typed in it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TagQueryView {
    /// The tags matching, those starting with the text first; every tag when nothing is typed.
    pub items: Vec<TagChoiceView>,
    /// The tag « Créer » would add (the text cleaned), when no tag is the same.
    pub create: Option<String>,
    /// « Créer « Chez moi » », with `create`.
    pub create_label: Option<String>,
    /// The workspace has the most tags it can have: no other can be added (`create` stays,
    /// greyed out).
    pub full: bool,
    /// « 8 tags au plus par workspace », with `full`.
    pub full_label: Option<String>,
}

/// A tag of the picker.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TagChoiceView {
    pub name: String,
    /// The workspace carries it already: ticked.
    pub chosen: bool,
}

/// The tags on the workspaces not hidden, by name, each with its workspaces.
pub(crate) fn tag_views(workspaces: &[Workspace]) -> Vec<TagView> {
    let shown: Vec<Workspace> = workspaces
        .iter()
        .filter(|w| w.status != WorkspaceStatus::Ignored)
        .cloned()
        .collect();
    tags::carriers(&shown)
        .into_iter()
        .map(|(name, carriers)| TagView {
            name,
            count: carriers.len() as u32,
            count_label: trn!(carriers.len(), "{0} workspace", "{0} workspaces"),
            workspaces: carriers
                .into_iter()
                .map(|w| TagWorkspaceView {
                    id: w.id,
                    name: w.name.clone(),
                    callsign: present::callsign(&w.name, w.client.as_deref()),
                })
                .collect(),
        })
        .collect()
}

/// The tag picker: `all` the tags known (`MiradorCore.workspace_tags` names), `chosen` the
/// workspace's own, filtered by `query` (case and accents aside). Quick: call it at each key.
#[uniffi::export]
pub fn tag_query(query: String, all: Vec<String>, chosen: Vec<String>) -> TagQueryView {
    let result = tags::query(&query, &all, &chosen);
    TagQueryView {
        items: result
            .items
            .into_iter()
            .map(|item| TagChoiceView {
                name: item.name,
                chosen: item.chosen,
            })
            .collect(),
        create_label: result
            .create
            .as_ref()
            .map(|name| tr!("Créer « {0} »", name)),
        create: result.create,
        full: result.full,
        full_label: result
            .full
            .then(|| tr!("{0} tags au plus par workspace", MAX_TAGS)),
    }
}

#[uniffi::export]
impl MiradorCore {
    /// Replaces a workspace's tags: spaces trimmed, one spelling per tag (case and accents
    /// aside), at most 8. Tagging a hidden workspace shows it again.
    pub fn set_workspace_tags(&self, id: i64, tags: Vec<String>) -> Result<(), CoreError> {
        self.handle.set_workspace_tags(id, tags).map_err(failed)
    }

    /// Every tag on a workspace not hidden, by name, with the workspaces carrying it.
    pub fn workspace_tags(&self) -> Result<Vec<TagView>, CoreError> {
        Ok(tag_views(&self.handle.all_workspaces().map_err(failed)?))
    }

    /// « Renommer » a tag: on every workspace carrying it (hidden ones too), in its place; into
    /// a tag in use, the two become one, spelled as typed. Only the case or accents may change.
    /// An empty name is refused with a sentence. The listener is told.
    pub fn rename_tag(&self, from: String, to: String) -> Result<(), CoreError> {
        self.handle
            .rename_tag(&from, &to)
            .map(|_| ())
            .map_err(failed)
    }

    /// « Supprimer » a tag: off every workspace (hidden ones too). The workspaces stay. The
    /// listener is told.
    pub fn delete_tag(&self, name: String) -> Result<(), CoreError> {
        self.handle.delete_tag(&name).map(|_| ()).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn workspace(id: i64, name: &str, client: Option<&str>, tags: &[&str]) -> Workspace {
        Workspace {
            id,
            key: format!("/code/{id}"),
            name: name.into(),
            client: client.map(str::to_string),
            folders: vec![PathBuf::from(format!("/code/{id}"))],
            code_workspace: None,
            keywords: vec![],
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: tags.iter().map(|t| t.to_string()).collect(),
        }
    }

    #[test]
    fn lists_each_tag_with_its_workspaces() {
        let mut hidden = workspace(4, "caché", None, &["Perso", "Secret"]);
        hidden.status = WorkspaceStatus::Ignored;
        let views = tag_views(&[
            workspace(1, "tournées", Some("Coop"), &["Freelance", "Perso"]),
            workspace(2, "atelier", None, &["perso"]),
            workspace(3, "Blog", None, &[]),
            hidden,
        ]);
        assert_eq!(
            views,
            vec![
                TagView {
                    name: "Freelance".into(),
                    count: 1,
                    count_label: "1 workspace".into(),
                    workspaces: vec![TagWorkspaceView {
                        id: 1,
                        name: "tournées".into(),
                        callsign: present::callsign("tournées", Some("Coop")),
                    }],
                },
                TagView {
                    name: "Perso".into(),
                    count: 2,
                    count_label: "2 workspaces".into(),
                    workspaces: vec![
                        TagWorkspaceView {
                            id: 2,
                            name: "atelier".into(),
                            callsign: present::callsign("atelier", None),
                        },
                        TagWorkspaceView {
                            id: 1,
                            name: "tournées".into(),
                            callsign: present::callsign("tournées", Some("Coop")),
                        },
                    ],
                },
            ],
            "hidden workspaces and the tags only they carry are left out"
        );
        assert_eq!(views[0].workspaces[0].callsign, "COO·TOURNÉES");
    }

    #[test]
    fn the_picker_words_create_and_full() {
        let all: Vec<String> = vec!["Freelance".into(), "Perso".into()];
        let view = tag_query(" chez  moi ".into(), all.clone(), vec!["Perso".into()]);
        assert!(view.items.is_empty());
        assert_eq!(view.create.as_deref(), Some("chez moi"));
        assert_eq!(view.create_label.as_deref(), Some("Créer « chez moi »"));
        assert!(!view.full);
        assert_eq!(view.full_label, None);

        let view = tag_query(String::new(), all.clone(), vec!["perso".into()]);
        assert_eq!(
            view.items,
            vec![
                TagChoiceView {
                    name: "Freelance".into(),
                    chosen: false,
                },
                TagChoiceView {
                    name: "Perso".into(),
                    chosen: true,
                },
            ]
        );
        assert_eq!((view.create, view.create_label), (None, None));

        let chosen: Vec<String> = (0..MAX_TAGS).map(|n| format!("t{n}")).collect();
        let view = tag_query("PERSO".into(), all, chosen);
        assert_eq!(view.items.len(), 1);
        assert!(view.full);
        assert_eq!(
            view.full_label.as_deref(),
            Some("8 tags au plus par workspace")
        );
    }
}
