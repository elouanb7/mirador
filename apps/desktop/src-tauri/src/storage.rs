//! « Réglages › Stockage » for the web interface: what each thing Mirador keeps takes on disk,
//! and what empties it, in the core's words (`mirador_core::storage`). The JSON has the shape of
//! the Mac's `StorageReport` (`mirador-ffi`, whose module is private: the rows are laid out here
//! from the core's). The interface empties the images and the cache only after a click and its
//! confirmation; Claude Code's conversations are only read, and `~/.claude/settings.json` is never
//! written.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_core::settings::DEFAULT_HISTORY_DAYS;
use mirador_core::storage::{self, StorageItem};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State, Webview};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageKind {
    /// Mirador's base: requests, sessions, workspaces, settings.
    History,
    /// The images pasted in the chat (`chat-images/`).
    ChatImages,
    /// The web view's data: pages and images already shown.
    Cache,
    /// Claude Code's conversations (`~/.claude/projects`): read, never emptied by Mirador.
    ClaudeConversations,
}

impl From<storage::StorageKind> for StorageKind {
    fn from(kind: storage::StorageKind) -> Self {
        match kind {
            storage::StorageKind::History => Self::History,
            storage::StorageKind::ChatImages => Self::ChatImages,
            storage::StorageKind::Cache => Self::Cache,
            storage::StorageKind::ClaudeConversations => Self::ClaudeConversations,
        }
    }
}

/// One row of « Stockage ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageItemView {
    pub kind: StorageKind,
    /// « Images collées dans le chat ».
    pub name: String,
    /// « 12 images ».
    pub detail: String,
    /// « 1,9 Mo ».
    pub size: String,
    pub bytes: u64,
    /// « Effacées après 7 jours ».
    pub purge: String,
    /// After how many days it empties itself; `None`: never.
    pub keep_days: Option<u32>,
    /// « Vider » is offered (the images, the cache).
    pub can_clear: bool,
    /// Mirador's own files, not Claude Code's conversations.
    pub is_mirador: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    pub items: Vec<StorageItemView>,
    /// What Mirador's own rows take together: « 41 Mo ».
    pub mirador_total: String,
}

fn view(item: &StorageItem) -> StorageItemView {
    StorageItemView {
        kind: item.kind.into(),
        name: item.name(),
        detail: item.detail(),
        size: storage::size_label(item.bytes),
        bytes: item.bytes,
        purge: item.purge(),
        keep_days: item.keep_days,
        can_clear: item.can_clear(),
        is_mirador: item.is_mirador(),
    }
}

/// The rows, and Mirador's own total (Claude Code's conversations left out).
pub fn report_view(items: &[StorageItem]) -> StorageReport {
    let mirador_bytes = items
        .iter()
        .filter(|item| item.is_mirador())
        .map(|item| item.bytes)
        .sum();
    StorageReport {
        items: items.iter().map(view).collect(),
        mirador_total: storage::size_label(mirador_bytes),
    }
}

/// Where the web view keeps its data, its cache among them. On Windows and Linux Tauri gives every
/// web view the app's local data folder (WebView2's profile, WebKitGTK's data and cache); on
/// macOS WebKit caches under the app's cache folder. `None` when the system does not tell.
fn webview_data_dir(app: &AppHandle) -> Option<PathBuf> {
    let path = app.path();
    if cfg!(any(target_os = "windows", target_os = "linux")) {
        path.app_local_data_dir().ok()
    } else {
        path.app_cache_dir().ok()
    }
}

/// Every row, measured now: walks folders (Claude Code's conversations weigh gigabytes), so on a
/// worker thread.
#[tauri::command]
pub async fn storage_report(
    app: AppHandle,
    mirador: State<'_, Mirador>,
) -> CommandResult<StorageReport> {
    let cache = webview_data_dir(&app);
    off_main(&mirador, move |core| {
        let history_days = core
            .settings()
            .map_or(DEFAULT_HISTORY_DAYS, |settings| settings.history_days);
        let items = storage::report(history_days, cache.as_deref());
        Ok(report_view(&items))
    })
    .await
}

/// « Vider » on the pasted images, after the interface's confirmation: the folder's content goes;
/// a conversation that shows one again writes it back.
#[tauri::command]
pub async fn clear_chat_images(mirador: State<'_, Mirador>) -> CommandResult<()> {
    off_main(&mirador, |core| core.clear_chat_images()).await
}

/// « Vider » on the cache, after the interface's confirmation: the web view empties its own data
/// (every window shares it), never a file deleted under it. The web view does it on its own time,
/// after this returns; its local storage goes too, which the interface puts back.
#[tauri::command]
pub fn clear_webview_cache(webview: Webview) -> CommandResult<()> {
    webview
        .clear_all_browsing_data()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: storage::StorageKind, bytes: u64, keep_days: Option<u32>) -> StorageItem {
        StorageItem {
            kind,
            bytes,
            count: 2,
            keep_days,
        }
    }

    #[test]
    fn lays_the_rows_out_for_typescript() {
        let report = report_view(&[
            item(storage::StorageKind::History, 4_000_000, Some(30)),
            item(storage::StorageKind::ChatImages, 1_000_000, Some(7)),
            item(storage::StorageKind::Cache, 0, None),
            item(
                storage::StorageKind::ClaudeConversations,
                3_400_000_000,
                Some(30),
            ),
        ]);
        let json = serde_json::to_value(&report).unwrap();
        // Claude Code's conversations are not Mirador's: out of its total.
        assert_eq!(json["miradorTotal"], "5\u{a0}Mo");
        let kinds: Vec<_> = report
            .items
            .iter()
            .map(|row| serde_json::to_value(row.kind).unwrap())
            .collect();
        assert_eq!(
            kinds,
            ["history", "chatImages", "cache", "claudeConversations"]
        );
        let images = &json["items"][1];
        assert_eq!(images["name"], "Images collées dans le chat");
        assert_eq!(images["detail"], "2 images");
        assert_eq!(images["size"], "1\u{a0}Mo");
        assert_eq!(images["purge"], "Effacées après 7 jours");
        assert_eq!(images["keepDays"], 7);
        assert_eq!(images["canClear"], true);
        assert_eq!(images["isMirador"], true);
        assert_eq!(json["items"][2]["keepDays"], serde_json::Value::Null);
        let claude = &json["items"][3];
        assert_eq!(claude["canClear"], false);
        assert_eq!(claude["isMirador"], false);
        assert_eq!(claude["bytes"], 3_400_000_000u64);
    }
}
