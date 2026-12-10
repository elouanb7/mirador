//! The user's tags for the web interface: the tags in use with their workspaces, tagging a
//! workspace, renaming and deleting a tag everywhere, and the tag picker's list. The core does
//! the work and words it (`mirador_ffi::TagView`, `mirador_ffi::tag_query`); this module only
//! lays it out for TypeScript. Each write follows a click or a key press.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use serde::Serialize;
use tauri::State;

/// A tag in use (the Mac's `TagView`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagView {
    pub name: String,
    /// Workspaces carrying it.
    pub count: u32,
    /// « 1 workspace », « 3 workspaces ».
    pub count_label: String,
    /// The workspaces carrying it (hidden ones aside), by name.
    pub workspaces: Vec<TagWorkspaceView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagWorkspaceView {
    pub id: i64,
    pub name: String,
    /// « COO·TOURNÉES ».
    pub callsign: String,
}

/// The tag picker's list for what is typed in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagQueryView {
    pub items: Vec<TagChoiceView>,
    /// The tag « Créer » would add, when no tag is the same.
    pub create: Option<String>,
    /// « Créer « Chez moi » ».
    pub create_label: Option<String>,
    /// The workspace has the most tags it can have.
    pub full: bool,
    /// « 8 tags au plus par workspace ».
    pub full_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagChoiceView {
    pub name: String,
    pub chosen: bool,
}

pub fn tag_view(view: ffi::TagView) -> TagView {
    TagView {
        name: view.name,
        count: view.count,
        count_label: view.count_label,
        workspaces: view
            .workspaces
            .into_iter()
            .map(|w| TagWorkspaceView {
                id: w.id,
                name: w.name,
                callsign: w.callsign,
            })
            .collect(),
    }
}

pub fn query_view(view: ffi::TagQueryView) -> TagQueryView {
    TagQueryView {
        items: view
            .items
            .into_iter()
            .map(|item| TagChoiceView {
                name: item.name,
                chosen: item.chosen,
            })
            .collect(),
        create: view.create,
        create_label: view.create_label,
        full: view.full,
        full_label: view.full_label,
    }
}

/// Every tag on a workspace not hidden, by name, with its workspaces.
#[tauri::command]
pub async fn workspace_tags(mirador: State<'_, Mirador>) -> CommandResult<Vec<TagView>> {
    off_main(&mirador, |core| core.workspace_tags())
        .await
        .map(|list| list.into_iter().map(tag_view).collect())
}

/// Replaces a workspace's tags (cleaned by the core, 8 at most); tagging a hidden workspace
/// shows it again.
#[tauri::command]
pub async fn set_workspace_tags(
    mirador: State<'_, Mirador>,
    id: i64,
    tags: Vec<String>,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.set_workspace_tags(id, tags)).await
}

/// « Renommer » a tag on every workspace carrying it; an empty name is refused with a sentence.
#[tauri::command]
pub async fn rename_tag(
    mirador: State<'_, Mirador>,
    from: String,
    to: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.rename_tag(from, to)).await
}

/// « Supprimer » a tag: off every workspace, which stay.
#[tauri::command]
pub async fn delete_tag(mirador: State<'_, Mirador>, name: String) -> CommandResult<()> {
    off_main(&mirador, move |core| core.delete_tag(name)).await
}

/// The tag picker's list: `all` the tags known (`workspace_tags` names), `chosen` the
/// workspace's own, filtered by `query`. Quick: call it at each key.
#[tauri::command]
pub fn tag_query(query: String, all: Vec<String>, chosen: Vec<String>) -> TagQueryView {
    query_view(ffi::tag_query(query, all, chosen))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_the_tags_out_for_typescript() {
        let json = serde_json::to_value(tag_view(ffi::TagView {
            name: "Perso".into(),
            count: 2,
            count_label: "2 workspaces".into(),
            workspaces: vec![ffi::TagWorkspaceView {
                id: 3,
                name: "atelier".into(),
                callsign: "ATELIER".into(),
            }],
        }))
        .unwrap();
        assert_eq!(json["countLabel"], "2 workspaces");
        assert_eq!(json["workspaces"][0]["id"], 3);
        assert_eq!(json["workspaces"][0]["callsign"], "ATELIER");
    }

    #[test]
    fn lays_the_picker_out_for_typescript() {
        let all = vec!["Freelance".to_string(), "Perso".to_string()];
        let json = serde_json::to_value(tag_query(
            "fr".into(),
            all.clone(),
            vec!["Freelance".into()],
        ))
        .unwrap();
        assert_eq!(json["items"][0]["name"], "Freelance");
        assert_eq!(json["items"][0]["chosen"], true);
        assert_eq!(json["create"], "fr");
        assert_eq!(json["createLabel"], "Créer « fr »");
        assert_eq!(json["full"], false);
        assert!(json["fullLabel"].is_null());

        let json = serde_json::to_value(tag_query("perso".into(), all, Vec::new())).unwrap();
        assert!(json["create"].is_null());
        assert!(json["createLabel"].is_null());
    }
}
