//! « Stockage » (Réglages) : what Mirador keeps on disk, and the conversations of Claude Code it
//! reads; how much room each takes and what empties it. Both interfaces show the same rows, so
//! their words are made here; the interface measures its own cache and empties it itself (the web
//! view owns those files).

use crate::paths;
use serde_json::Value;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Claude Code's default for `cleanupPeriodDays`: when it starts, it deletes the conversations
/// left alone longer than that.
pub const CLAUDE_CLEANUP_DAYS: u32 = 30;

/// How long pasted images stay (see `chat_tools::images`).
pub const CHAT_IMAGES_DAYS: u32 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageKind {
    /// Mirador's base: requests, sessions, workspaces, settings.
    History,
    /// Images pasted in the chat (`chat-images/`).
    ChatImages,
    /// The interface's cache (WebKit on macOS): pages and images already shown.
    Cache,
    /// Claude Code's conversations (`~/.claude/projects`): Mirador reads them, Claude Code keeps
    /// and deletes them.
    ClaudeConversations,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageItem {
    pub kind: StorageKind,
    pub bytes: u64,
    /// Images for `ChatImages`, conversations for `ClaudeConversations`, files otherwise.
    pub count: u64,
    /// After how many days its content goes on its own; `None`: never.
    pub keep_days: Option<u32>,
}

impl StorageItem {
    pub fn name(&self) -> String {
        match self.kind {
            StorageKind::History => tr!("Historique de Mirador"),
            StorageKind::ChatImages => tr!("Images collées dans le chat"),
            StorageKind::Cache => tr!("Cache de l'app"),
            StorageKind::ClaudeConversations => tr!("Conversations de Claude Code"),
        }
        .to_string()
    }

    /// What it holds.
    pub fn detail(&self) -> String {
        match self.kind {
            StorageKind::History => tr!("Demandes, sessions, workspaces et réglages").to_string(),
            StorageKind::ChatImages => trn!(self.count, "{0} image", "{0} images"),
            StorageKind::Cache => {
                tr!("Pages et images déjà affichées ; il se reconstruit tout seul").to_string()
            }
            StorageKind::ClaudeConversations => trn!(
                self.count,
                "{0} conversation, lue par Mirador, gardée par Claude Code",
                "{0} conversations, lues par Mirador, gardées par Claude Code"
            ),
        }
    }

    /// What empties it, and when.
    pub fn purge(&self) -> String {
        match (self.kind, self.keep_days) {
            (StorageKind::History, Some(days)) => trn!(
                days,
                "Demandes réglées effacées après {0} jour",
                "Demandes réglées effacées après {0} jours"
            ),
            (StorageKind::ClaudeConversations, Some(0)) => {
                tr!("Claude Code ne garde pas ses conversations (cleanupPeriodDays : 0)")
                    .to_string()
            }
            (StorageKind::ClaudeConversations, Some(days)) => trn!(
                days,
                "Effacées par Claude Code après {0} jour sans activité (cleanupPeriodDays)",
                "Effacées par Claude Code après {0} jours sans activité (cleanupPeriodDays)"
            ),
            (_, Some(days)) => trn!(days, "Effacées après {0} jour", "Effacées après {0} jours"),
            (_, None) => tr!("Pas de vidage automatique").to_string(),
        }
    }

    /// Mirador may empty it now: the images and the cache. The history goes by its days, and
    /// Claude Code's conversations are Claude Code's.
    pub fn can_clear(&self) -> bool {
        matches!(self.kind, StorageKind::ChatImages | StorageKind::Cache)
    }

    /// Mirador's own files (Claude Code's conversations aside).
    pub fn is_mirador(&self) -> bool {
        self.kind != StorageKind::ClaudeConversations
    }
}

/// Every row, measured now: walks folders, so off the main thread. `cache_dir`: the interface's
/// cache folder, when it has one.
pub fn report(history_days: u32, cache_dir: Option<&Path>) -> Vec<StorageItem> {
    let claude_settings = fs::read_to_string(paths::claude_user_settings()).ok();
    report_in(&Places {
        database: paths::db_path(),
        chat_images: crate::chat_tools::images::cache_dir(),
        cache: cache_dir.map(Path::to_path_buf),
        claude_projects: paths::claude_home().join("projects"),
        claude_settings,
        history_days,
    })
}

/// Where each row lives (the real ones in [`report`]; folders of their own in the tests).
pub struct Places {
    pub database: PathBuf,
    pub chat_images: PathBuf,
    pub cache: Option<PathBuf>,
    pub claude_projects: PathBuf,
    /// The text of `~/.claude/settings.json`, when it could be read.
    pub claude_settings: Option<String>,
    pub history_days: u32,
}

pub fn report_in(places: &Places) -> Vec<StorageItem> {
    let mut items = vec![
        StorageItem {
            kind: StorageKind::History,
            bytes: database_size(&places.database),
            count: 1,
            keep_days: Some(places.history_days),
        },
        {
            let (bytes, count) = folder_size(&places.chat_images);
            StorageItem {
                kind: StorageKind::ChatImages,
                bytes,
                count,
                keep_days: Some(CHAT_IMAGES_DAYS),
            }
        },
    ];
    if let Some(cache) = &places.cache {
        let (bytes, count) = folder_size(cache);
        items.push(StorageItem {
            kind: StorageKind::Cache,
            bytes,
            count,
            keep_days: None,
        });
    }
    let (bytes, _) = folder_size(&places.claude_projects);
    items.push(StorageItem {
        kind: StorageKind::ClaudeConversations,
        bytes,
        count: conversation_count(&places.claude_projects),
        keep_days: Some(cleanup_days(places.claude_settings.as_deref())),
    });
    items
}

/// The base and its journal files (`-wal`, `-shm`).
fn database_size(db: &Path) -> u64 {
    ["", "-wal", "-shm"]
        .iter()
        .filter_map(|suffix| {
            let mut name = db.as_os_str().to_owned();
            name.push(suffix);
            fs::metadata(PathBuf::from(name)).ok()
        })
        .map(|m| m.len())
        .sum()
}

/// Bytes and files under `path`, links not followed; `(0, 0)` when it does not exist.
pub fn folder_size(path: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                stack.push(entry.path());
            } else if kind.is_file()
                && let Ok(meta) = entry.metadata()
            {
                bytes += meta.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// The conversations of Claude Code: the transcripts directly in each project's folder (a
/// subagent's lie deeper).
fn conversation_count(projects: &Path) -> u64 {
    let Ok(folders) = fs::read_dir(projects) else {
        return 0;
    };
    folders
        .flatten()
        .filter_map(|folder| fs::read_dir(folder.path()).ok())
        .flat_map(|files| files.flatten())
        .filter(|file| file.path().extension().is_some_and(|e| e == "jsonl"))
        .count() as u64
}

/// `cleanupPeriodDays` of Claude Code's user settings; its default when absent or unreadable.
pub fn cleanup_days(settings: Option<&str>) -> u32 {
    settings
        .and_then(|text| {
            serde_json::from_str::<Value>(&crate::detect::manifest::strip_jsonc(text)).ok()
        })
        .and_then(|json| json.get("cleanupPeriodDays").and_then(Value::as_u64))
        .map_or(CLAUDE_CLEANUP_DAYS, |days| {
            days.min(u64::from(u32::MAX)) as u32
        })
}

/// « Vider » on the pasted images: the folder's content goes, the folder stays.
pub fn clear_chat_images() -> io::Result<()> {
    clear_folder(&crate::chat_tools::images::cache_dir())
}

fn clear_folder(path: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// « 620 Ko », « 1,9 Mo », « 3,4 Go »: decimal units (as the Finder counts), one decimal under
/// 10. In English "620 KB", "1.9 MB", "3.4 GB".
pub fn size_label(bytes: u64) -> String {
    let english = crate::i18n::current() == crate::i18n::Language::En;
    let units: [&str; 5] = if english {
        ["B", "KB", "MB", "GB", "TB"]
    } else {
        ["o", "Ko", "Mo", "Go", "To"]
    };
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 999.5 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let text = if unit > 0 && value < 9.95 {
        format!("{value:.1}")
    } else {
        format!("{value:.0}")
    };
    let text = text.strip_suffix(".0").unwrap_or(&text).to_string();
    let text = if english {
        text
    } else {
        text.replace('.', ",")
    };
    format!("{text}\u{a0}{}", units[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn measures_each_row() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(&root.join("mirador.db"), 1000);
        write(&root.join("mirador.db-wal"), 200);
        write(&root.join("images/a.png"), 300);
        write(&root.join("images/b.png"), 300);
        write(&root.join("cache/WebKit/x"), 50);
        write(&root.join("projects/-w-app/s1.jsonl"), 4000);
        write(&root.join("projects/-w-app/s2.jsonl"), 1000);
        write(
            &root.join("projects/-w-app/s1/subagents/agent-1.jsonl"),
            500,
        );
        let items = report_in(&Places {
            database: root.join("mirador.db"),
            chat_images: root.join("images"),
            cache: Some(root.join("cache")),
            claude_projects: root.join("projects"),
            claude_settings: Some(
                r#"{ // comment
                "cleanupPeriodDays": 90 }"#
                    .into(),
            ),
            history_days: 30,
        });
        let row = |kind| items.iter().find(|i| i.kind == kind).unwrap().clone();
        assert_eq!(row(StorageKind::History).bytes, 1200);
        assert_eq!(row(StorageKind::History).keep_days, Some(30));
        assert_eq!(
            (
                row(StorageKind::ChatImages).bytes,
                row(StorageKind::ChatImages).count
            ),
            (600, 2)
        );
        assert_eq!(row(StorageKind::Cache).bytes, 50);
        let claude = row(StorageKind::ClaudeConversations);
        assert_eq!(
            (claude.bytes, claude.count, claude.keep_days),
            (5500, 2, Some(90))
        );
        assert!(!claude.can_clear() && !claude.is_mirador());
        assert!(row(StorageKind::ChatImages).can_clear());
    }

    #[test]
    fn missing_folders_count_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let items = report_in(&Places {
            database: dir.path().join("none.db"),
            chat_images: dir.path().join("none"),
            cache: None,
            claude_projects: dir.path().join("none"),
            claude_settings: None,
            history_days: 7,
        });
        assert_eq!(items.len(), 3, "no cache row without a cache folder");
        assert!(items.iter().all(|i| i.bytes == 0));
        assert_eq!(items[2].keep_days, Some(CLAUDE_CLEANUP_DAYS));
    }

    #[test]
    fn reads_claude_codes_period() {
        assert_eq!(cleanup_days(None), 30);
        assert_eq!(cleanup_days(Some("{}")), 30);
        assert_eq!(cleanup_days(Some(r#"{"cleanupPeriodDays": 0}"#)), 0);
        assert_eq!(cleanup_days(Some(r#"{"cleanupPeriodDays": "x"}"#)), 30);
        assert_eq!(cleanup_days(Some("not json")), 30);
    }

    #[test]
    fn clears_a_folders_content_only() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("images/a.png"), 10);
        write(&dir.path().join("images/sub/b.png"), 10);
        clear_folder(&dir.path().join("images")).unwrap();
        assert!(dir.path().join("images").is_dir());
        assert_eq!(folder_size(&dir.path().join("images")), (0, 0));
        clear_folder(&dir.path().join("absent")).unwrap();
    }

    #[test]
    fn labels_sizes() {
        crate::i18n::with_language(crate::i18n::Language::Fr, || {
            assert_eq!(size_label(0), "0\u{a0}o");
            assert_eq!(size_label(620_000), "620\u{a0}Ko");
            assert_eq!(size_label(1_900_000), "1,9\u{a0}Mo");
            assert_eq!(size_label(3_400_000_000), "3,4\u{a0}Go");
            assert_eq!(size_label(22_000_000_000), "22\u{a0}Go");
            assert_eq!(size_label(999_600), "1\u{a0}Mo");
        });
        crate::i18n::with_language(crate::i18n::Language::En, || {
            assert_eq!(size_label(1_900_000), "1.9\u{a0}MB");
        });
    }

    #[test]
    fn words_of_each_row() {
        crate::i18n::with_language(crate::i18n::Language::Fr, || {
            let item = |kind, count, keep_days| StorageItem {
                kind,
                bytes: 0,
                count,
                keep_days,
            };
            assert_eq!(
                item(StorageKind::History, 1, Some(1)).purge(),
                "Demandes réglées effacées après 1 jour"
            );
            assert_eq!(
                item(StorageKind::ChatImages, 3, Some(7)).purge(),
                "Effacées après 7 jours"
            );
            assert_eq!(
                item(StorageKind::ChatImages, 1, Some(7)).detail(),
                "1 image"
            );
            assert_eq!(
                item(StorageKind::Cache, 9, None).purge(),
                "Pas de vidage automatique"
            );
            assert!(
                item(StorageKind::ClaudeConversations, 2, Some(0))
                    .purge()
                    .contains("ne garde pas")
            );
        });
    }
}
