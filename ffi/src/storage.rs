//! « Stockage » (Réglages), as Swift and the Tauri shell see it: each row's words, size and
//! what empties it. The measuring and the words are in `mirador_core::storage`.

use super::{CoreError, MiradorCore, failed};
use mirador_core::storage::{self, StorageItem};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StorageKind {
    History,
    ChatImages,
    Cache,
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
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

#[uniffi::export]
impl MiradorCore {
    /// Every row, measured now. Walks folders (Claude Code's conversations weigh gigabytes):
    /// call it off the main thread. `cache_dir`: the interface's cache folder, when it has one.
    pub fn storage_report(&self, cache_dir: Option<String>) -> StorageReport {
        let history_days = self
            .handle
            .app_settings()
            .map_or(mirador_core::settings::DEFAULT_HISTORY_DAYS, |s| {
                s.history_days
            });
        let items = storage::report(history_days, cache_dir.map(PathBuf::from).as_deref());
        let mirador_total = storage::size_label(
            items
                .iter()
                .filter(|i| i.is_mirador())
                .map(|i| i.bytes)
                .sum(),
        );
        StorageReport {
            items: items.iter().map(view).collect(),
            mirador_total,
        }
    }

    /// « Vider » on the pasted images. The cache is the interface's to empty (its web view owns
    /// those files).
    pub fn clear_chat_images(&self) -> Result<(), CoreError> {
        storage::clear_chat_images().map_err(|e| failed(e.to_string()))
    }
}
