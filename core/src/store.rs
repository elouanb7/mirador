//! The SQLite base: workspaces, sessions, requests, rules and settings.

use crate::detect::Candidate;
use crate::model::{
    AgentKind, Channel, PermissionMode, Request, RequestKind, RequestStatus, Session, SessionState,
    Snapshot, Workspace, WorkspaceStatus,
};
use crate::recap::history::{DayMinutes, DayUsage, HourTokens, SessionRead, Signature};
use crate::recap::quota::QuotaReading;
use chrono::NaiveDate;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("cannot create {path}: {source}")]
    Dir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the database was written by a newer Mirador (schema {0})")]
    TooNew(i64),
}

type Result<T> = std::result::Result<T, StoreError>;

const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE workspaces (
    id INTEGER PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    client TEXT,
    folders TEXT NOT NULL DEFAULT '[]',
    code_workspace TEXT,
    keywords TEXT NOT NULL DEFAULT '[]',
    description TEXT,
    linear_team TEXT,
    linear_label TEXT,
    last_opened_at INTEGER,
    status TEXT NOT NULL DEFAULT 'suggested',
    sources TEXT NOT NULL DEFAULT '[]',
    updated_at INTEGER NOT NULL
);
CREATE TABLE sessions (
    session_id TEXT PRIMARY KEY,
    workspace_id INTEGER REFERENCES workspaces(id) ON DELETE SET NULL,
    title TEXT,
    state TEXT NOT NULL,
    cwd TEXT NOT NULL,
    transcript_path TEXT,
    entrypoint TEXT,
    started_at INTEGER NOT NULL,
    last_activity_at INTEGER NOT NULL,
    summary TEXT,
    ended_at INTEGER
);
CREATE TABLE requests (
    id INTEGER PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    agent_id TEXT,
    kind TEXT NOT NULL,
    tool_name TEXT,
    tool_input TEXT NOT NULL DEFAULT 'null',
    suggestions TEXT NOT NULL DEFAULT '[]',
    text TEXT NOT NULL,
    received_at INTEGER NOT NULL,
    status TEXT NOT NULL,
    answer TEXT,
    answered_at INTEGER,
    channel TEXT
);
CREATE INDEX requests_by_status ON requests(status, session_id);
CREATE TABLE rules (
    id INTEGER PRIMARY KEY,
    rule TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    request_id INTEGER REFERENCES requests(id) ON DELETE SET NULL
);
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#,
    // 2: pinned workspaces come first in the sidebar and the overview.
    "ALTER TABLE workspaces ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;",
    // 3: Linear. A workspace's team, project and label set by the user (kept apart from the
    // `linear_*` columns, which detection rewrites from `mirador.json`), and the issues launched
    // from Mirador with the session that started for them.
    r#"
CREATE TABLE linear_routes (
    workspace_id INTEGER PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
    team TEXT,
    project TEXT,
    label TEXT
);
CREATE TABLE linear_links (
    issue_id TEXT PRIMARY KEY,
    identifier TEXT NOT NULL,
    workspace_id INTEGER REFERENCES workspaces(id) ON DELETE SET NULL,
    session_id TEXT REFERENCES sessions(session_id) ON DELETE SET NULL,
    launched_at INTEGER NOT NULL,
    linked_at INTEGER
);
CREATE INDEX linear_links_by_session ON linear_links(session_id);
"#,
    // 4: sessions seen only in their transcript (no hook reported them yet).
    "ALTER TABLE sessions ADD COLUMN source TEXT NOT NULL DEFAULT 'hook';",
    // 5: titles taken from a block a tool put before the prompt (`<browser_instruction>…`):
    // read again from the transcript, cleaned.
    "UPDATE sessions SET title = NULL WHERE title LIKE '<%';",
    // 6: the user's tags on a workspace, a JSON list.
    "ALTER TABLE workspaces ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';",
    // 7: the app each session runs in (`editors::Editor::id`), told by the hook.
    "CREATE TABLE session_hosts (session_id TEXT PRIMARY KEY, host TEXT NOT NULL);",
    // 8: when the user last sent a message in a session: the order of the lists.
    "ALTER TABLE sessions ADD COLUMN last_prompt_at INTEGER;",
    // 9: a session without workspace set apart by the user (« Ponctuelle », 1) or put back in
    // « Non classé » against its folder's rule (0); no row: its folder decides (`one_off`).
    r#"
CREATE TABLE session_one_off (
    session_id TEXT PRIMARY KEY REFERENCES sessions(session_id) ON DELETE CASCADE,
    one_off INTEGER NOT NULL
);
"#,
    // 10: the names Claude Code gives a session (`session_names`), the sessions pinned in
    // Mirador (`pins`), and the titles kept raw from a block Claude Code adds
    // (`<task-notification>`, `<pasted_content …>`): read again from the transcript, cleaned.
    r#"
CREATE TABLE session_names (
    session_id TEXT PRIMARY KEY REFERENCES sessions(session_id) ON DELETE CASCADE,
    custom_title TEXT,
    ai_title TEXT
);
CREATE TABLE session_pins (
    session_id TEXT PRIMARY KEY REFERENCES sessions(session_id) ON DELETE CASCADE,
    pinned_at INTEGER NOT NULL
);
UPDATE sessions SET title = NULL WHERE title LIKE '<%';
"#,
    // 11: a notice for a permission Claude Code shows in the editor (`permission_prompt`), to
    // give there; it may carry the call it is about (`engine`).
    "ALTER TABLE requests ADD COLUMN in_editor INTEGER NOT NULL DEFAULT 0;",
    // 12: the session that writes each « En cours » section of a STATUS.md (`task_owners`), by
    // file and section title.
    r#"
CREATE TABLE task_owners (
    file TEXT NOT NULL,
    title TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (file, title)
);
"#,
    // 13: « Activité » (`recap`). Each session's local days as its transcript told them (kept
    // after Claude Code deletes it): tokens, API cost, answers and the minutes at work (1 440
    // bits); the signature of each transcript read (sizes and latest date of the file and its
    // subagents'), to skip those unchanged; and every reading of the plan's quotas.
    r#"
CREATE TABLE day_usage (
    day TEXT NOT NULL, -- local date, YYYY-MM-DD
    session_id TEXT NOT NULL,
    cwd TEXT NOT NULL,
    tokens INTEGER NOT NULL,
    cost REAL NOT NULL,
    unpriced INTEGER NOT NULL,
    answers INTEGER NOT NULL,
    minutes BLOB NOT NULL, -- 1 440 bits: the local minutes of that day Claude was at work
    PRIMARY KEY (day, session_id)
);
CREATE INDEX day_usage_by_session ON day_usage(session_id);
CREATE TABLE usage_files (
    path TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    modified INTEGER NOT NULL
);
CREATE TABLE quota_readings (
    at INTEGER PRIMARY KEY,
    five_hour REAL,
    five_hour_resets INTEGER,
    seven_day REAL,
    seven_day_resets INTEGER
);
"#,
    // 14: « Activité » by day. Each day's tokens local hour by local hour (`hour_tokens`: 24 ×
    // u64, little-endian; NULL for a day kept before). Every signature is forgotten, so the next
    // sync reads each transcript still there once more and fills its days' hours; the days of
    // the transcripts Claude Code already deleted stay as they are, without hours.
    r#"
ALTER TABLE day_usage ADD COLUMN hour_tokens BLOB;
DELETE FROM usage_files;
"#,
    // 15: the Linear workspace (its id) a workspace is linked to: several can be read at once.
    "ALTER TABLE linear_routes ADD COLUMN organization TEXT;",
    // 16: the answers bookmarked in Mirador (`bookmarks`), by the transcript's line, with their
    // start: the list reads without the transcript.
    r#"
CREATE TABLE message_bookmarks (
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    uuid TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    written_at INTEGER,
    excerpt TEXT NOT NULL,
    PRIMARY KEY (session_id, uuid)
);
"#,
    // 17: the « À valider » items ticked in Mirador (`wrap_up`), by folder and words.
    r#"
CREATE TABLE validated_items (
    folder TEXT NOT NULL,
    item TEXT NOT NULL,
    validated_at INTEGER NOT NULL,
    PRIMARY KEY (folder, item)
);
"#,
    // 18: the AI tool a session belongs to (`model::AgentKind`). Those known so far are Claude
    // Code's.
    "ALTER TABLE sessions ADD COLUMN agent TEXT NOT NULL DEFAULT 'claude_code';",
    // 19: the tasks written ahead for a workspace (`task_queue`), and the alerts the user
    // dismissed (`alerts`), by session ('' for the plan's), kind and the moment they tell of.
    r#"
CREATE TABLE queued_tasks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    text TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX queued_tasks_by_workspace ON queued_tasks(workspace_id, position);
CREATE TABLE dismissed_alerts (
    session_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    since INTEGER NOT NULL,
    dismissed_at INTEGER NOT NULL,
    PRIMARY KEY (session_id, kind, since)
);
"#,
    // 20: the permission mode a session's last event told (`model::PermissionMode`).
    "ALTER TABLE sessions ADD COLUMN permission_mode TEXT;",
    // 21: on Windows, the folders were kept as `\\?\C:\…` (`paths::canonical`). The lists are
    // JSON: each `\` is written twice there. No path of another system starts so.
    r#"
UPDATE workspaces SET folders =
    replace(replace(folders, '"\\\\?\\UNC\\', '"\\\\'), '"\\\\?\\', '"');
UPDATE OR IGNORE workspaces SET key = '\\' || substr(key, 9) WHERE substr(key, 1, 8) = '\\?\UNC\';
UPDATE OR IGNORE workspaces SET key = substr(key, 5) WHERE substr(key, 1, 4) = '\\?\';
UPDATE workspaces SET code_workspace = '\\' || substr(code_workspace, 9)
    WHERE substr(code_workspace, 1, 8) = '\\?\UNC\';
UPDATE workspaces SET code_workspace = substr(code_workspace, 5)
    WHERE substr(code_workspace, 1, 4) = '\\?\';
UPDATE OR IGNORE validated_items SET folder = '\\' || substr(folder, 9)
    WHERE substr(folder, 1, 8) = '\\?\UNC\';
UPDATE OR IGNORE validated_items SET folder = substr(folder, 5)
    WHERE substr(folder, 1, 4) = '\\?\';
"#,
];

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|source| StoreError::Dir {
                path: dir.to_path_buf(),
                source,
            })?;
        }
        let conn = Connection::open(path)?;
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        Self::setup(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::setup(Connection::open_in_memory()?)
    }

    /// For reading the last known state while Mirador is not running.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(Duration::from_secs(2))?;
        Ok(Self { conn })
    }

    /// For the modules that keep their own queries (`task_queue`, `alerts`).
    pub(crate) fn connection(&self) -> &Connection {
        &self.conn
    }

    fn setup(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(Duration::from_secs(2))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let latest = MIGRATIONS.len() as i64;
        if version > latest {
            return Err(StoreError::TooNew(version));
        }
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", index as i64 + 1)?;
            tx.commit()?;
        }
        Ok(())
    }

    // Workspaces

    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let mut statement = self.conn.prepare(&format!(
            "{WORKSPACE_SELECT} ORDER BY last_opened_at IS NULL, last_opened_at DESC, name"
        ))?;
        let rows = statement.query_map([], workspace_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn workspace(&self, id: i64) -> Result<Option<Workspace>> {
        Ok(self
            .conn
            .query_row(
                &format!("{WORKSPACE_SELECT} WHERE id = ?1"),
                [id],
                workspace_from_row,
            )
            .optional()?)
    }

    /// Saves detection results: the whole list found by one detection. A new folder comes in as
    /// a suggestion; a validated workspace keeps what the user set and only gets its dates and
    /// sources refreshed; an ignored one stays ignored. A suggestion the detection no longer
    /// finds is removed (its sessions are attached again on the next reload), unless the list
    /// is empty, which more likely means the sources could not be read. Returns how many
    /// workspaces are new.
    pub fn upsert_candidates(&self, candidates: &[Candidate], now: i64) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut added = 0;
        for c in candidates {
            let key = c.key.to_string_lossy().into_owned();
            let existing: Option<(i64, String)> = tx
                .query_row(
                    "SELECT id, status FROM workspaces WHERE key = ?1",
                    [&key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let folders = json_paths(&c.folders);
            let sources = serde_json::to_string(&c.sources).unwrap_or_else(|_| "[]".into());
            match existing {
                None => {
                    tx.execute(
                        "INSERT INTO workspaces (key, name, client, folders, code_workspace, keywords,
                            description, linear_team, linear_label, last_opened_at, status, sources, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'suggested', ?11, ?12)",
                        params![
                            key,
                            c.name,
                            c.client,
                            folders,
                            c.code_workspace.as_ref().map(|p| p.to_string_lossy().into_owned()),
                            serde_json::to_string(&c.keywords).unwrap_or_else(|_| "[]".into()),
                            c.description,
                            c.linear_team,
                            c.linear_label,
                            c.last_opened_at,
                            sources,
                            now
                        ],
                    )?;
                    added += 1;
                }
                Some((id, status)) if status == WorkspaceStatus::Suggested.as_str() => {
                    tx.execute(
                        "UPDATE workspaces SET name = ?2, client = ?3, folders = ?4, code_workspace = ?5,
                            keywords = ?6, description = ?7, linear_team = ?8, linear_label = ?9,
                            last_opened_at = ?10, sources = ?11, updated_at = ?12
                         WHERE id = ?1",
                        params![
                            id,
                            c.name,
                            c.client,
                            folders,
                            c.code_workspace.as_ref().map(|p| p.to_string_lossy().into_owned()),
                            serde_json::to_string(&c.keywords).unwrap_or_else(|_| "[]".into()),
                            c.description,
                            c.linear_team,
                            c.linear_label,
                            c.last_opened_at,
                            sources,
                            now
                        ],
                    )?;
                }
                Some((id, status)) if status == WorkspaceStatus::Validated.as_str() => {
                    tx.execute(
                        "UPDATE workspaces SET last_opened_at = MAX(COALESCE(last_opened_at, 0), COALESCE(?2, 0)),
                            sources = ?3, updated_at = ?4 WHERE id = ?1",
                        params![id, c.last_opened_at, sources, now],
                    )?;
                }
                Some(_) => {}
            }
        }
        if !candidates.is_empty() {
            let found: std::collections::HashSet<String> = candidates
                .iter()
                .map(|c| c.key.to_string_lossy().into_owned())
                .collect();
            let suggested: Vec<(i64, String)> = tx
                .prepare("SELECT id, key FROM workspaces WHERE status = ?1")?
                .query_map([WorkspaceStatus::Suggested.as_str()], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            for (id, key) in suggested {
                if !found.contains(&key) {
                    tx.execute("DELETE FROM workspaces WHERE id = ?1", [id])?;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    /// A hidden (ignored) workspace loses its pin.
    pub fn set_workspace_status(&self, id: i64, status: WorkspaceStatus) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE workspaces SET status = ?2, updated_at = ?3,
                pinned = CASE WHEN ?2 = 'ignored' THEN 0 ELSE pinned END
             WHERE id = ?1",
            params![id, status.as_str(), crate::util::now_ms()],
        )?;
        Ok(changed > 0)
    }

    /// Adds a workspace chosen by the user (« Créer un workspace pour ce dossier »), validated;
    /// an existing one with the same key is validated again. Returns its id.
    pub fn add_workspace(&self, c: &Candidate, now: i64) -> Result<i64> {
        let key = c.key.to_string_lossy().into_owned();
        self.conn.execute(
            "INSERT INTO workspaces (key, name, client, folders, code_workspace, keywords,
                description, linear_team, linear_label, last_opened_at, status, sources, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'validated', ?11, ?12)
             ON CONFLICT(key) DO UPDATE SET status = 'validated', updated_at = ?12",
            params![
                key,
                c.name,
                c.client,
                json_paths(&c.folders),
                c.code_workspace
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                serde_json::to_string(&c.keywords).unwrap_or_else(|_| "[]".into()),
                c.description,
                c.linear_team,
                c.linear_label,
                c.last_opened_at,
                serde_json::to_string(&c.sources).unwrap_or_else(|_| "[]".into()),
                now
            ],
        )?;
        Ok(self
            .conn
            .query_row("SELECT id FROM workspaces WHERE key = ?1", [&key], |r| {
                r.get(0)
            })?)
    }

    /// Workspaces an editor window shows, or showed until a moment ago: their last opening
    /// becomes `now`, so one just closed stays among the recent ones. True when one changed.
    pub fn mark_workspaces_seen_open(&self, ids: &[i64], now: i64) -> Result<bool> {
        let mut changed = 0;
        for id in ids {
            changed += self.conn.execute(
                "UPDATE workspaces SET last_opened_at = ?2
                 WHERE id = ?1 AND COALESCE(last_opened_at, 0) < ?2",
                params![id, now],
            )?;
        }
        Ok(changed > 0)
    }

    /// Pinning also validates the workspace (shown again if it was hidden): detection keeps it.
    pub fn set_workspace_pinned(&self, id: i64, pinned: bool) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE workspaces SET pinned = ?2, updated_at = ?3,
                status = CASE WHEN ?2 THEN 'validated' ELSE status END
             WHERE id = ?1",
            params![id, pinned, crate::util::now_ms()],
        )?;
        Ok(changed > 0)
    }

    /// Replaces a workspace's tags (cleaned, see [`crate::tags::normalize`]). A tagged workspace
    /// is validated too (shown again if it was hidden): detection keeps it.
    pub fn set_workspace_tags(&self, id: i64, tags: &[String]) -> Result<bool> {
        let tags = crate::tags::normalize(tags);
        let changed = self.conn.execute(
            "UPDATE workspaces SET tags = ?2, updated_at = ?3,
                status = CASE WHEN ?4 THEN 'validated' ELSE status END
             WHERE id = ?1",
            params![
                id,
                serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into()),
                crate::util::now_ms(),
                !tags.is_empty()
            ],
        )?;
        Ok(changed > 0)
    }

    /// Renames the tag `from` to `to` (cleaned) on every workspace carrying it, the hidden ones
    /// too, in one transaction (see [`crate::tags::rename`]): in its place, kept once where the
    /// workspace had `to` already. The tag takes the new spelling everywhere, also on the
    /// workspaces that carried `to` spelled otherwise (« perso » then reads « Perso »). Renaming
    /// only the case or accents works. Returns how many workspaces changed. Does nothing (0)
    /// when no workspace carries `from` or when `to` cleans to nothing: the server refuses an
    /// empty name before.
    pub fn rename_tag(&self, from: &str, to: &str) -> Result<usize> {
        let (Some(from), Some(to)) = (crate::tags::clean(from), crate::tags::clean(to)) else {
            return Ok(0);
        };
        self.rewrite_tags(|all| {
            let in_use = all
                .iter()
                .flatten()
                .any(|tag| crate::tags::same(tag, &from));
            all.iter()
                .map(|tags| {
                    if in_use {
                        crate::tags::rename(tags, &from, &to)
                    } else {
                        tags.clone()
                    }
                })
                .collect()
        })
    }

    /// Takes the tag `name` (any spelling) off every workspace, the hidden ones too, in one
    /// transaction. Returns how many workspaces changed.
    pub fn delete_tag(&self, name: &str) -> Result<usize> {
        self.rewrite_tags(|all| {
            all.iter()
                .map(|tags| crate::tags::remove(tags, name))
                .collect()
        })
    }

    /// Every workspace's tags through `change` (given them all, in one order; returning the
    /// new lists in that order), in one transaction. The status stays. How many changed.
    fn rewrite_tags(
        &self,
        change: impl FnOnce(&[Vec<String>]) -> Vec<Vec<String>>,
    ) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let (ids, before): (Vec<i64>, Vec<Vec<String>>) = {
            let mut statement = tx.prepare("SELECT id, tags FROM workspaces ORDER BY id")?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    parse_json_list::<String>(&row.get::<_, String>(1)?),
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter()
                .unzip()
        };
        let after = change(&before);
        let now = crate::util::now_ms();
        let mut changed = 0;
        for ((id, old), new) in ids.iter().zip(&before).zip(after) {
            if *old != new {
                tx.execute(
                    "UPDATE workspaces SET tags = ?2, updated_at = ?3 WHERE id = ?1",
                    params![
                        id,
                        serde_json::to_string(&new).unwrap_or_else(|_| "[]".into()),
                        now
                    ],
                )?;
                changed += 1;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    // Sessions

    /// The app a session runs in, once known: kept, never replaced. True when saved now.
    pub fn set_session_host(&self, session_id: &str, host: &str) -> Result<bool> {
        let changed = self.conn.execute(
            "INSERT OR IGNORE INTO session_hosts (session_id, host) VALUES (?1, ?2)",
            params![session_id, host],
        )?;
        Ok(changed > 0)
    }

    /// Each session's app, by session id.
    pub fn session_hosts(&self) -> Result<std::collections::HashMap<String, String>> {
        let mut statement = self
            .conn
            .prepare("SELECT session_id, host FROM session_hosts")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn session(&self, session_id: &str) -> Result<Option<Session>> {
        Ok(self
            .conn
            .query_row(
                &format!("{SESSION_SELECT} WHERE session_id = ?1"),
                [session_id],
                session_from_row,
            )
            .optional()?)
    }

    /// Inserts or replaces the whole row.
    pub fn save_session(&self, s: &Session) -> Result<()> {
        self.conn.execute(
            "INSERT INTO sessions (session_id, workspace_id, title, state, cwd, transcript_path,
                entrypoint, started_at, last_activity_at, summary, ended_at, last_prompt_at,
                agent, permission_mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(session_id) DO UPDATE SET workspace_id = ?2, title = ?3, state = ?4,
                cwd = ?5, transcript_path = ?6, entrypoint = ?7, started_at = ?8,
                last_activity_at = ?9, summary = ?10, ended_at = ?11, last_prompt_at = ?12,
                agent = ?13, permission_mode = ?14",
            params![
                s.session_id,
                s.workspace_id,
                s.title,
                s.state.as_str(),
                s.cwd.to_string_lossy(),
                s.transcript_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                s.entrypoint,
                s.started_at,
                s.last_activity_at,
                s.summary,
                s.ended_at,
                s.last_prompt_at,
                s.agent.as_str(),
                s.mode.map(|mode| mode.as_str())
            ],
        )?;
        Ok(())
    }

    /// Sessions active since `since` (milliseconds), and the pinned ones, most recent first.
    pub fn sessions(&self, since: i64) -> Result<Vec<Session>> {
        // A pinned session stays, whatever its age (`pins`).
        let mut statement = self.conn.prepare(&format!(
            "{SESSION_SELECT} WHERE last_activity_at >= ?1
                OR session_id IN (SELECT session_id FROM session_pins)
             ORDER BY last_activity_at DESC"
        ))?;
        let rows = statement.query_map([since], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every session, whatever its age.
    pub fn all_sessions(&self) -> Result<Vec<Session>> {
        let mut statement = self.conn.prepare(SESSION_SELECT)?;
        let rows = statement.query_map([], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn unattached_sessions(&self) -> Result<Vec<Session>> {
        let mut statement = self
            .conn
            .prepare(&format!("{SESSION_SELECT} WHERE workspace_id IS NULL"))?;
        let rows = statement.query_map([], session_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The user's choice for a session without workspace: `Some(true)` « Ponctuelle »,
    /// `Some(false)` kept in « Non classé » whatever its folder, `None` its folder decides.
    pub fn set_session_one_off(&self, session_id: &str, mark: Option<bool>) -> Result<()> {
        match mark {
            Some(one_off) => self.conn.execute(
                "INSERT INTO session_one_off (session_id, one_off) VALUES (?1, ?2)
                 ON CONFLICT(session_id) DO UPDATE SET one_off = ?2",
                params![session_id, one_off],
            )?,
            None => self.conn.execute(
                "DELETE FROM session_one_off WHERE session_id = ?1",
                [session_id],
            )?,
        };
        Ok(())
    }

    /// Each session's choice (see [`Store::set_session_one_off`]), by session id.
    pub fn session_one_off_marks(&self) -> Result<std::collections::HashMap<String, bool>> {
        let mut statement = self
            .conn
            .prepare("SELECT session_id, one_off FROM session_one_off")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // Names and pins (`session_names`, `pins`)

    /// The names Claude Code gives each session, by session id.
    pub fn session_names(
        &self,
    ) -> Result<std::collections::HashMap<String, crate::session_names::Names>> {
        let mut statement = self
            .conn
            .prepare("SELECT session_id, custom_title, ai_title FROM session_names")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get(0)?,
                crate::session_names::Names {
                    custom_title: row.get(1)?,
                    ai_title: row.get(2)?,
                },
            ))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn session_names_of(
        &self,
        session_id: &str,
    ) -> Result<Option<crate::session_names::Names>> {
        Ok(self
            .conn
            .query_row(
                "SELECT custom_title, ai_title FROM session_names WHERE session_id = ?1",
                [session_id],
                |row| {
                    Ok(crate::session_names::Names {
                        custom_title: row.get(0)?,
                        ai_title: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// Replaces a session's names; nothing for a session the base does not hold. Returns
    /// whether a row was written.
    pub fn set_session_names(
        &self,
        session_id: &str,
        names: &crate::session_names::Names,
    ) -> Result<bool> {
        let written = self.conn.execute(
            "INSERT INTO session_names (session_id, custom_title, ai_title)
             SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM sessions WHERE session_id = ?1)
             ON CONFLICT(session_id) DO UPDATE SET custom_title = ?2, ai_title = ?3",
            params![session_id, names.custom_title, names.ai_title],
        )?;
        Ok(written > 0)
    }

    /// Pins a session at `now` (a pin already there keeps its date), or takes the pin off.
    /// Returns whether it changed.
    pub fn set_session_pinned(&self, session_id: &str, pinned: bool, now: i64) -> Result<bool> {
        let changed = if pinned {
            self.conn.execute(
                "INSERT OR IGNORE INTO session_pins (session_id, pinned_at) VALUES (?1, ?2)",
                params![session_id, now],
            )?
        } else {
            self.conn.execute(
                "DELETE FROM session_pins WHERE session_id = ?1",
                [session_id],
            )?
        };
        Ok(changed > 0)
    }

    /// The pinned sessions, by id.
    pub fn pinned_sessions(&self) -> Result<std::collections::HashSet<String>> {
        let mut statement = self.conn.prepare("SELECT session_id FROM session_pins")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // Bookmarks (`bookmarks`)

    /// Bookmarks an answer in Mirador; one already there stays as it is.
    pub fn add_bookmark(
        &self,
        session_id: &str,
        bookmark: &crate::bookmarks::Bookmark,
        excerpt: &str,
    ) -> Result<bool> {
        let changed = self.conn.execute(
            "INSERT OR IGNORE INTO message_bookmarks (session_id, uuid, added_at, written_at, excerpt)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                session_id,
                bookmark.uuid,
                bookmark.added_at,
                bookmark.written_at,
                excerpt
            ],
        )?;
        Ok(changed > 0)
    }

    pub fn remove_bookmark(&self, session_id: &str, uuid: &str) -> Result<bool> {
        let changed = self.conn.execute(
            "DELETE FROM message_bookmarks WHERE session_id = ?1 AND uuid = ?2",
            [session_id, uuid],
        )?;
        Ok(changed > 0)
    }

    /// The bookmarks set in Mirador: each one's session and the start of its answer.
    pub fn bookmarks(&self) -> Result<Vec<(String, crate::bookmarks::Bookmark, String)>> {
        let mut statement = self.conn.prepare(
            "SELECT session_id, uuid, added_at, written_at, excerpt FROM message_bookmarks",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get(0)?,
                crate::bookmarks::Bookmark {
                    uuid: row.get(1)?,
                    added_at: row.get(2)?,
                    written_at: row.get(3)?,
                },
                row.get(4)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // Ticked « À valider » items (`wrap_up`)

    /// Ticks an item of a folder's « À valider » (`key`: `wrap_up::item_key`); one already
    /// ticked keeps its date.
    pub fn tick_item(&self, folder: &Path, key: &str, at: i64) -> Result<bool> {
        let changed = self.conn.execute(
            "INSERT OR IGNORE INTO validated_items (folder, item, validated_at)
             VALUES (?1, ?2, ?3)",
            params![folder.to_string_lossy(), key, at],
        )?;
        Ok(changed > 0)
    }

    pub fn untick_item(&self, folder: &Path, key: &str) -> Result<bool> {
        let changed = self.conn.execute(
            "DELETE FROM validated_items WHERE folder = ?1 AND item = ?2",
            params![folder.to_string_lossy(), key],
        )?;
        Ok(changed > 0)
    }

    /// Every ticked item, by folder.
    pub fn ticked_items(
        &self,
    ) -> Result<std::collections::HashMap<PathBuf, crate::wrap_up::Ticks>> {
        let mut statement = self
            .conn
            .prepare("SELECT folder, item, validated_at FROM validated_items")?;
        let mut rows = statement.query([])?;
        let mut ticked: std::collections::HashMap<PathBuf, crate::wrap_up::Ticks> =
            std::collections::HashMap::new();
        while let Some(row) = rows.next()? {
            ticked
                .entry(PathBuf::from(row.get::<_, String>(0)?))
                .or_default()
                .insert(row.get(1)?, row.get(2)?);
        }
        Ok(ticked)
    }

    // « En cours » sections (`task_owners`)

    /// Every section known to be written by a session, by file then title.
    pub fn task_owners(&self) -> Result<Vec<crate::task_owners::TaskOwner>> {
        let mut statement = self.conn.prepare(
            "SELECT file, title, session_id, updated_at FROM task_owners ORDER BY file, title",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(crate::task_owners::TaskOwner {
                file: PathBuf::from(row.get::<_, String>(0)?),
                title: row.get(1)?,
                session_id: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The section `title` of `file` is written by `session_id`. True when its session changed
    /// (or it had none).
    pub fn set_task_owner(
        &self,
        file: &Path,
        title: &str,
        session_id: &str,
        now: i64,
    ) -> Result<bool> {
        let file = file.to_string_lossy();
        let before: Option<String> = self
            .conn
            .query_row(
                "SELECT session_id FROM task_owners WHERE file = ?1 AND title = ?2",
                params![file, title],
                |row| row.get(0),
            )
            .optional()?;
        self.conn.execute(
            "INSERT INTO task_owners (file, title, session_id, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (file, title) DO UPDATE SET session_id = ?3, updated_at = ?4",
            params![file, title, session_id, now],
        )?;
        Ok(before.as_deref() != Some(session_id))
    }

    /// Forgets the sections of `file` other than `keep`; returns how many.
    pub fn forget_task_owners(&self, file: &Path, keep: &[&str]) -> Result<usize> {
        let file = file.to_string_lossy();
        let mut statement = self
            .conn
            .prepare("SELECT title FROM task_owners WHERE file = ?1")?;
        let titles: Vec<String> = statement
            .query_map([&file], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut forgotten = 0;
        for title in titles.iter().filter(|t| !keep.contains(&t.as_str())) {
            forgotten += self.conn.execute(
                "DELETE FROM task_owners WHERE file = ?1 AND title = ?2",
                params![file, title],
            )?;
        }
        Ok(forgotten)
    }

    // « Activité » (`recap`)

    /// Each transcript's signature when its days were last kept, by path.
    pub fn usage_signatures(&self) -> Result<HashMap<String, Signature>> {
        let mut statement = self
            .conn
            .prepare("SELECT path, size, modified FROM usage_files")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Signature {
                    size: row.get::<_, i64>(1)?.max(0) as u64,
                    modified: row.get(2)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The sessions with a day kept that holds an answer without a price.
    pub fn unpriced_sessions(&self) -> Result<HashSet<String>> {
        let mut statement = self
            .conn
            .prepare("SELECT DISTINCT session_id FROM day_usage WHERE unpriced = 1")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A session's days kept, oldest first.
    pub fn session_days(&self, session_id: &str) -> Result<Vec<DayUsage>> {
        let mut statement = self.conn.prepare(&format!(
            "{DAY_USAGE_SELECT} WHERE session_id = ?1 ORDER BY day"
        ))?;
        let rows = statement.query_map([session_id], day_usage_from_row)?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect())
    }

    /// In one transaction: each transcript's days, when they changed (`true`: its rows are
    /// replaced by `days`), and its signature. True when a day changed.
    pub fn save_session_days(&self, reads: &[(SessionRead, bool)]) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let mut changed = false;
        for (read, days_changed) in reads {
            if *days_changed {
                changed = true;
                tx.execute(
                    "DELETE FROM day_usage WHERE session_id = ?1",
                    [&read.session_id],
                )?;
                for day in &read.days {
                    tx.execute(
                        "INSERT OR REPLACE INTO day_usage (day, session_id, cwd, tokens, cost,
                            unpriced, answers, minutes, hour_tokens)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            day.day.format("%Y-%m-%d").to_string(),
                            day.session_id,
                            day.cwd,
                            day.tokens.min(i64::MAX as u64) as i64,
                            day.cost,
                            day.unpriced,
                            day.answers,
                            day.minutes.as_bytes(),
                            day.hours.map(|hours| hours.to_bytes())
                        ],
                    )?;
                }
            }
            tx.execute(
                "INSERT INTO usage_files (path, size, modified) VALUES (?1, ?2, ?3)
                 ON CONFLICT (path) DO UPDATE SET size = ?2, modified = ?3",
                params![
                    read.path,
                    read.signature.size.min(i64::MAX as u64) as i64,
                    read.signature.modified
                ],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// The days kept from `from` to `to` (excluded), by day then session.
    pub fn day_usage_between(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<DayUsage>> {
        let mut statement = self.conn.prepare(&format!(
            "{DAY_USAGE_SELECT} WHERE day >= ?1 AND day < ?2 ORDER BY day, session_id"
        ))?;
        let rows = statement.query_map(params![day_key(from), day_key(to)], day_usage_from_row)?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect())
    }

    /// The tokens of the days from `from` to `to` (excluded).
    pub fn usage_tokens_between(&self, from: NaiveDate, to: NaiveDate) -> Result<u64> {
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(tokens), 0) FROM day_usage WHERE day >= ?1 AND day < ?2",
            params![day_key(from), day_key(to)],
            |row| row.get(0),
        )?;
        Ok(total.max(0) as u64)
    }

    /// The oldest day kept.
    pub fn first_usage_day(&self) -> Result<Option<NaiveDate>> {
        let day: Option<String> =
            self.conn
                .query_row("SELECT MIN(day) FROM day_usage", [], |row| row.get(0))?;
        Ok(day.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()))
    }

    pub fn add_quota_reading(&self, reading: &QuotaReading) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO quota_readings (at, five_hour, five_hour_resets, seven_day,
                seven_day_resets)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                reading.at,
                reading.five_hour,
                reading.five_hour_resets,
                reading.seven_day,
                reading.seven_day_resets
            ],
        )?;
        Ok(())
    }

    /// The quota readings from `from` to `to` (excluded, milliseconds), oldest first.
    pub fn quota_readings(&self, from: i64, to: i64) -> Result<Vec<QuotaReading>> {
        let mut statement = self.conn.prepare(
            "SELECT at, five_hour, five_hour_resets, seven_day, seven_day_resets
             FROM quota_readings WHERE at >= ?1 AND at < ?2 ORDER BY at",
        )?;
        let rows = statement.query_map([from, to], |row| {
            Ok(QuotaReading {
                at: row.get(0)?,
                five_hour: row.get(1)?,
                five_hour_resets: row.get(2)?,
                seven_day: row.get(3)?,
                seven_day_resets: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When the first quota reading arrived, in milliseconds.
    pub fn first_quota_reading(&self) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT MIN(at) FROM quota_readings", [], |row| row.get(0))?)
    }

    // Requests

    /// Inserts a request (its `id` is ignored) and returns the new id.
    pub fn insert_request(&self, r: &Request) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO requests (session_id, agent_id, kind, tool_name, tool_input, suggestions,
                text, received_at, status, in_editor)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                r.session_id,
                r.agent_id,
                r.kind.as_str(),
                r.tool_name,
                r.tool_input.to_string(),
                Value::Array(r.suggestions.clone()).to_string(),
                r.text,
                r.received_at,
                r.status.as_str(),
                r.in_editor
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn request(&self, id: i64) -> Result<Option<Request>> {
        Ok(self
            .conn
            .query_row(
                &format!("{REQUEST_SELECT} WHERE id = ?1"),
                [id],
                request_from_row,
            )
            .optional()?)
    }

    pub fn pending_requests(&self) -> Result<Vec<Request>> {
        let mut statement = self.conn.prepare(&format!(
            "{REQUEST_SELECT} WHERE status = 'pending' ORDER BY received_at DESC"
        ))?;
        let rows = statement.query_map([], request_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn pending_for_session(&self, session_id: &str) -> Result<Vec<Request>> {
        let mut statement = self.conn.prepare(&format!(
            "{REQUEST_SELECT} WHERE status = 'pending' AND session_id = ?1 ORDER BY received_at"
        ))?;
        let rows = statement.query_map([session_id], request_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The requests that waited at some point from `since` (milliseconds) on: received or
    /// closed since, or still pending; oldest first (the day's timeline).
    pub fn requests_since(&self, since: i64) -> Result<Vec<Request>> {
        let mut statement = self.conn.prepare(&format!(
            "{REQUEST_SELECT} WHERE received_at >= ?1 OR answered_at >= ?1 OR status = 'pending'
             ORDER BY received_at"
        ))?;
        let rows = statement.query_map([since], request_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A session's requests received or closed from `since` (milliseconds) on, most recently
    /// received first.
    pub fn session_requests_since(&self, session_id: &str, since: i64) -> Result<Vec<Request>> {
        let mut statement = self.conn.prepare(&format!(
            "{REQUEST_SELECT} WHERE session_id = ?1 AND (received_at >= ?2 OR answered_at >= ?2)
             ORDER BY received_at DESC, id DESC"
        ))?;
        let rows = statement.query_map(params![session_id, since], request_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Closes a pending request. Returns false when it was not pending any more.
    pub fn close_request(
        &self,
        id: i64,
        status: RequestStatus,
        answer: Option<&Value>,
        channel: Option<Channel>,
        at: i64,
    ) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE requests SET status = ?2, answer = ?3, channel = ?4, answered_at = ?5
             WHERE id = ?1 AND status = 'pending'",
            params![
                id,
                status.as_str(),
                answer.map(Value::to_string),
                channel.map(Channel::as_str),
                at
            ],
        )?;
        Ok(changed > 0)
    }

    /// At start-up: hooks from a previous run are gone, their requests can no longer be answered.
    pub fn expire_all_pending(&self, at: i64) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE requests SET status = 'expired', answered_at = ?1 WHERE status = 'pending'",
            [at],
        )?)
    }

    /// Drops closed requests older than `before` (history kept 30 days by default).
    pub fn purge_closed_requests(&self, before: i64) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM requests WHERE status != 'pending' AND received_at < ?1",
            [before],
        )?)
    }

    // Rules and settings

    pub fn insert_rule(&self, rule: &Value, request_id: i64, at: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rules (rule, added_at, request_id) VALUES (?1, ?2, ?3)",
            params![rule.to_string(), at, request_id],
        )?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }

    /// Workspaces not ignored, sessions active since `sessions_since`, pending requests.
    pub fn snapshot(&self, sessions_since: i64) -> Result<Snapshot> {
        Ok(Snapshot {
            workspaces: self
                .workspaces()?
                .into_iter()
                .filter(|w| w.status != WorkspaceStatus::Ignored)
                .collect(),
            sessions: self.sessions(sessions_since)?,
            pending: self.pending_requests()?,
            terminal_dialogs: Vec::new(),
            one_off: Default::default(),
            pinned: Default::default(),
            bookmarked: Default::default(),
            task_owners: Vec::new(),
        })
    }
}

const DAY_USAGE_SELECT: &str = "SELECT day, session_id, cwd, tokens, cost, unpriced, answers,
    minutes, hour_tokens FROM day_usage";

/// A row of `day_usage`; `None` for a day that does not read as a date.
fn day_usage_from_row(row: &Row) -> rusqlite::Result<Option<DayUsage>> {
    let day: String = row.get(0)?;
    let Ok(day) = NaiveDate::parse_from_str(&day, "%Y-%m-%d") else {
        return Ok(None);
    };
    Ok(Some(DayUsage {
        day,
        session_id: row.get(1)?,
        cwd: row.get(2)?,
        tokens: row.get::<_, i64>(3)?.max(0) as u64,
        cost: row.get(4)?,
        unpriced: row.get(5)?,
        answers: row.get(6)?,
        minutes: DayMinutes::from_bytes(&row.get::<_, Vec<u8>>(7)?),
        hours: row
            .get::<_, Option<Vec<u8>>>(8)?
            .map(|bytes| HourTokens::from_bytes(&bytes)),
    }))
}

fn day_key(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

const WORKSPACE_SELECT: &str = "SELECT id, key, name, client, folders, code_workspace, keywords,
    description, linear_team, linear_label, last_opened_at, status, sources, pinned, tags
    FROM workspaces";

fn workspace_from_row(row: &Row) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: row.get(0)?,
        key: row.get(1)?,
        name: row.get(2)?,
        client: row.get(3)?,
        folders: parse_json_list::<String>(&row.get::<_, String>(4)?)
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        code_workspace: row.get::<_, Option<String>>(5)?.map(PathBuf::from),
        keywords: parse_json_list(&row.get::<_, String>(6)?),
        description: row.get(7)?,
        linear_team: row.get(8)?,
        linear_label: row.get(9)?,
        last_opened_at: row.get(10)?,
        status: WorkspaceStatus::parse(&row.get::<_, String>(11)?)
            .unwrap_or(WorkspaceStatus::Suggested),
        sources: parse_json_list(&row.get::<_, String>(12)?),
        pinned: row.get(13)?,
        tags: parse_json_list(&row.get::<_, String>(14)?),
    })
}

const SESSION_SELECT: &str = "SELECT session_id, workspace_id, title, state, cwd, transcript_path,
    entrypoint, started_at, last_activity_at, summary, ended_at, last_prompt_at, agent,
    permission_mode
    FROM sessions";

fn session_from_row(row: &Row) -> rusqlite::Result<Session> {
    Ok(Session {
        session_id: row.get(0)?,
        workspace_id: row.get(1)?,
        title: row.get(2)?,
        state: SessionState::parse(&row.get::<_, String>(3)?).unwrap_or(SessionState::Idle),
        cwd: PathBuf::from(row.get::<_, String>(4)?),
        transcript_path: row.get::<_, Option<String>>(5)?.map(PathBuf::from),
        entrypoint: row.get(6)?,
        started_at: row.get(7)?,
        last_activity_at: row.get(8)?,
        summary: row.get(9)?,
        ended_at: row.get(10)?,
        last_prompt_at: row.get(11)?,
        agent: AgentKind::parse(&row.get::<_, String>(12)?).unwrap_or_default(),
        mode: row
            .get::<_, Option<String>>(13)?
            .and_then(|mode| PermissionMode::parse(&mode)),
    })
}

const REQUEST_SELECT: &str = "SELECT id, session_id, agent_id, kind, tool_name, tool_input,
    suggestions, text, received_at, status, answer, answered_at, channel, in_editor FROM requests";

fn request_from_row(row: &Row) -> rusqlite::Result<Request> {
    let json = |text: String| serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
    Ok(Request {
        id: row.get(0)?,
        session_id: row.get(1)?,
        agent_id: row.get(2)?,
        kind: RequestKind::parse(&row.get::<_, String>(3)?).unwrap_or(RequestKind::Notice),
        tool_name: row.get(4)?,
        tool_input: json(row.get(5)?),
        suggestions: match json(row.get(6)?) {
            Value::Array(items) => items,
            _ => Vec::new(),
        },
        text: row.get(7)?,
        received_at: row.get(8)?,
        status: RequestStatus::parse(&row.get::<_, String>(9)?).unwrap_or(RequestStatus::Expired),
        answer: row.get::<_, Option<String>>(10)?.map(json),
        answered_at: row.get(11)?,
        channel: row
            .get::<_, Option<String>>(12)?
            .and_then(|c| Channel::parse(&c)),
        in_editor: row.get(13)?,
    })
}

fn parse_json_list<T: for<'de> serde::Deserialize<'de>>(text: &str) -> Vec<T> {
    serde_json::from_str(text).unwrap_or_default()
}

fn json_paths(paths: &[PathBuf]) -> String {
    let list: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

// Linear

impl Store {
    pub fn linear_routes(&self) -> Result<Vec<crate::linear::Route>> {
        let mut statement = self
            .conn
            .prepare(&format!("{LINEAR_ROUTE_SELECT} ORDER BY workspace_id"))?;
        let rows = statement.query_map([], linear_route_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn linear_route(&self, workspace_id: i64) -> Result<Option<crate::linear::Route>> {
        Ok(self
            .conn
            .query_row(
                &format!("{LINEAR_ROUTE_SELECT} WHERE workspace_id = ?1"),
                [workspace_id],
                linear_route_from_row,
            )
            .optional()?)
    }

    /// Saves what a workspace is linked to in Linear, and its label; empty fields are cleared, and a
    /// route left empty is removed.
    pub fn set_linear_route(&self, route: &crate::linear::Route) -> Result<()> {
        let clean = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        let (organization, team, project, label) = (
            clean(&route.organization),
            clean(&route.team),
            clean(&route.project),
            clean(&route.label),
        );
        if organization.is_none() && team.is_none() && project.is_none() && label.is_none() {
            self.conn.execute(
                "DELETE FROM linear_routes WHERE workspace_id = ?1",
                [route.workspace_id],
            )?;
        } else {
            self.conn.execute(
                "INSERT INTO linear_routes (workspace_id, team, project, label, organization)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(workspace_id) DO UPDATE SET team = ?2, project = ?3, label = ?4,
                    organization = ?5",
                params![route.workspace_id, team, project, label, organization],
            )?;
        }
        Ok(())
    }

    /// Issues launched from Mirador, oldest launch first.
    pub fn linear_links(&self) -> Result<Vec<crate::linear::Link>> {
        let mut statement = self.conn.prepare(&format!(
            "{LINEAR_LINK_SELECT} ORDER BY launched_at, issue_id"
        ))?;
        let rows = statement.query_map([], linear_link_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// « Lancer avec Claude »: the issue waits for a session in this workspace. Launching it
    /// again starts over (new workspace, no session).
    pub fn record_linear_launch(
        &self,
        issue_id: &str,
        identifier: &str,
        workspace_id: i64,
        at: i64,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO linear_links (issue_id, identifier, workspace_id, session_id, launched_at, linked_at)
             VALUES (?1, ?2, ?3, NULL, ?4, NULL)
             ON CONFLICT(issue_id) DO UPDATE SET identifier = ?2, workspace_id = ?3,
                session_id = NULL, launched_at = ?4, linked_at = NULL",
            params![issue_id, identifier, workspace_id, at],
        )?;
        Ok(())
    }

    /// An issue launched in a session Mirador started itself: it is that one's, and no other
    /// launch waiting in the same workspace may hold the session. A session not known yet is
    /// linked by its first events, as an editor's.
    pub fn record_linear_session(
        &self,
        issue_id: &str,
        identifier: &str,
        workspace_id: Option<i64>,
        session_id: &str,
        at: i64,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE linear_links SET session_id = NULL, linked_at = NULL
             WHERE session_id = ?1 AND issue_id <> ?2",
            params![session_id, issue_id],
        )?;
        self.conn.execute(
            "INSERT INTO linear_links (issue_id, identifier, workspace_id, session_id, launched_at, linked_at)
             VALUES (?1, ?2, ?3, (SELECT session_id FROM sessions WHERE session_id = ?4), ?5, ?5)
             ON CONFLICT(issue_id) DO UPDATE SET identifier = ?2, workspace_id = ?3,
                session_id = excluded.session_id, launched_at = ?5, linked_at = ?5",
            params![issue_id, identifier, workspace_id, session_id, at],
        )?;
        Ok(())
    }

    /// The editor could not open: the issue no longer waits for a session.
    pub fn forget_linear_launch(&self, issue_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM linear_links WHERE issue_id = ?1 AND session_id IS NULL",
            [issue_id],
        )?;
        Ok(())
    }

    /// Launches still waiting for their session, launched at `since` or later, oldest first.
    pub fn pending_linear_launches(&self, since: i64) -> Result<Vec<crate::linear::Link>> {
        let mut statement = self.conn.prepare(&format!(
            "{LINEAR_LINK_SELECT} WHERE session_id IS NULL AND launched_at >= ?1 ORDER BY launched_at, issue_id"
        ))?;
        let rows = statement.query_map([since], linear_link_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn linear_link_of_session(&self, session_id: &str) -> Result<Option<crate::linear::Link>> {
        Ok(self
            .conn
            .query_row(
                &format!("{LINEAR_LINK_SELECT} WHERE session_id = ?1"),
                [session_id],
                linear_link_from_row,
            )
            .optional()?)
    }

    /// Links a waiting launch to its session. False when it had one already.
    pub fn link_linear_session(&self, issue_id: &str, session_id: &str, at: i64) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE linear_links SET session_id = ?2, linked_at = ?3 WHERE issue_id = ?1 AND session_id IS NULL",
            params![issue_id, session_id, at],
        )?;
        Ok(changed > 0)
    }
}

const LINEAR_ROUTE_SELECT: &str =
    "SELECT workspace_id, team, project, label, organization FROM linear_routes";

fn linear_route_from_row(row: &Row) -> rusqlite::Result<crate::linear::Route> {
    Ok(crate::linear::Route {
        workspace_id: row.get(0)?,
        team: row.get(1)?,
        project: row.get(2)?,
        label: row.get(3)?,
        organization: row.get(4)?,
    })
}

const LINEAR_LINK_SELECT: &str = "SELECT issue_id, identifier, workspace_id, session_id, launched_at, linked_at FROM linear_links";

fn linear_link_from_row(row: &Row) -> rusqlite::Result<crate::linear::Link> {
    Ok(crate::linear::Link {
        issue_id: row.get(0)?,
        identifier: row.get(1)?,
        workspace_id: row.get(2)?,
        session_id: row.get(3)?,
        launched_at: row.get(4)?,
        linked_at: row.get(5)?,
    })
}

// Sessions seen in their transcript (`transcript::feed`). The hooks' rows are only completed,
// never overridden.

impl Store {
    pub fn session_with_source(
        &self,
        session_id: &str,
    ) -> Result<Option<(Session, crate::model::SessionSource)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT session_id, workspace_id, title, state, cwd, transcript_path, entrypoint,
                    started_at, last_activity_at, summary, ended_at, last_prompt_at, agent,
                    permission_mode, source
                 FROM sessions WHERE session_id = ?1",
                [session_id],
                |row| {
                    let source: String = row.get(14)?;
                    Ok((
                        session_from_row(row)?,
                        crate::model::SessionSource::parse(&source)
                            .unwrap_or(crate::model::SessionSource::Hook),
                    ))
                },
            )
            .optional()?)
    }

    /// A hook reported the session: from now on its state is theirs.
    pub fn mark_session_hooked(&self, session_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET source = 'hook' WHERE session_id = ?1 AND source != 'hook'",
            [session_id],
        )?;
        Ok(())
    }

    /// Adds a session found in its transcript; false when the session already exists.
    pub fn insert_transcript_session(&self, s: &Session) -> Result<bool> {
        let added = self.conn.execute(
            "INSERT INTO sessions (session_id, workspace_id, title, state, cwd, transcript_path,
                entrypoint, started_at, last_activity_at, summary, ended_at, last_prompt_at,
                agent, permission_mode, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'transcript')
             ON CONFLICT(session_id) DO NOTHING",
            params![
                s.session_id,
                s.workspace_id,
                s.title,
                s.state.as_str(),
                s.cwd.to_string_lossy(),
                s.transcript_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                s.entrypoint,
                s.started_at,
                s.last_activity_at,
                s.summary,
                s.ended_at,
                s.last_prompt_at,
                s.agent.as_str(),
                s.mode.map(|mode| mode.as_str())
            ],
        )?;
        Ok(added > 0)
    }

    /// Updates what a transcript says about a session no hook reported; false when a hook
    /// took it over meanwhile.
    pub fn update_transcript_session(&self, s: &Session) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE sessions SET title = ?2, state = ?3, transcript_path = ?4, entrypoint = ?5,
                last_activity_at = ?6, summary = ?7,
                last_prompt_at = COALESCE(MAX(last_prompt_at, ?8), last_prompt_at, ?8)
             WHERE session_id = ?1 AND source = 'transcript'",
            params![
                s.session_id,
                s.title,
                s.state.as_str(),
                s.transcript_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                s.entrypoint,
                s.last_activity_at,
                s.summary,
                s.last_prompt_at
            ],
        )?;
        Ok(changed > 0)
    }

    /// What a transcript adds to a session the hooks reported: the title, entry point and
    /// transcript they left empty, a later activity and a later message from the user. Never
    /// its state.
    pub fn complete_hooked_session(&self, s: &Session) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE sessions SET title = COALESCE(title, ?2), entrypoint = COALESCE(entrypoint, ?3),
                transcript_path = COALESCE(transcript_path, ?4),
                last_activity_at = MAX(last_activity_at, ?5),
                last_prompt_at = COALESCE(MAX(last_prompt_at, ?6), last_prompt_at, ?6),
                started_at = MIN(started_at, ?7)
             WHERE session_id = ?1",
            params![
                s.session_id,
                s.title,
                s.entrypoint,
                s.transcript_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                s.last_activity_at,
                s.last_prompt_at,
                s.started_at
            ],
        )?;
        Ok(changed > 0)
    }
}

/// A base at `path` as the first `version` migrations left it, to test those that follow.
#[cfg(test)]
pub(crate) fn base_at_version(path: &Path, version: usize) -> Connection {
    let conn = Connection::open(path).expect("open the base");
    for sql in &MIGRATIONS[..version] {
        conn.execute_batch(sql).expect("migrate");
    }
    conn.pragma_update(None, "user_version", version as i64)
        .expect("set the version");
    conn
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeSet;

    fn candidate(key: &str, name: &str) -> Candidate {
        Candidate {
            key: PathBuf::from(key),
            name: name.into(),
            folders: vec![PathBuf::from(key)],
            sources: BTreeSet::from(["cursor".to_string()]),
            ..Candidate::default()
        }
    }

    #[test]
    fn a_linear_route_kept_before_linear_workspaces_still_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("base.db");
        let old = base_at_version(&path, 14);
        old.execute_batch(
            "INSERT INTO workspaces (id, key, name, updated_at) VALUES (1, '/w/a', 'a', 0);
             INSERT INTO linear_routes (workspace_id, team) VALUES (1, 'ELO');",
        )
        .unwrap();
        drop(old);
        let store = Store::open(&path).unwrap();
        let mut route = store.linear_route(1).unwrap().unwrap();
        assert_eq!(route.team.as_deref(), Some("ELO"));
        assert_eq!(route.organization, None);
        // Linked to a whole Linear workspace: no team, and the row stays.
        route.team = None;
        route.organization = Some("org-atelier".into());
        store.set_linear_route(&route).unwrap();
        assert_eq!(store.linear_route(1).unwrap().unwrap(), route);
    }

    #[test]
    fn migration_21_spells_windows_folders_as_windows_does() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mirador.db");
        let old = base_at_version(&path, 20);
        old.execute_batch(
            r#"
INSERT INTO workspaces (id, key, name, folders, code_workspace, updated_at) VALUES
    (1, '\\?\C:\code\atelier', 'atelier', '["\\\\?\\C:\\code\\atelier","\\\\?\\C:\\code\\site"]',
     '\\?\C:\code\atelier.code-workspace', 0),
    (2, '\\?\UNC\nas\code', 'nas', '["\\\\?\\UNC\\nas\\code"]', NULL, 0),
    (3, '/w/a', 'a', '["/w/a"]', NULL, 0);
INSERT INTO validated_items (folder, item, validated_at) VALUES ('\\?\C:\code\atelier', 'x', 1);
"#,
        )
        .unwrap();
        drop(old);
        let store = Store::open(&path).unwrap();
        let workspaces = store.workspaces().unwrap();
        let of = |id: i64| workspaces.iter().find(|w| w.id == id).unwrap();
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(of(1).key, r"C:\code\atelier");
        assert_eq!(of(1).folders, paths(&[r"C:\code\atelier", r"C:\code\site"]));
        assert_eq!(
            of(1).code_workspace,
            Some(PathBuf::from(r"C:\code\atelier.code-workspace"))
        );
        assert_eq!(of(2).key, r"\\nas\code");
        assert_eq!(of(2).folders, paths(&[r"\\nas\code"]));
        assert_eq!(
            (of(3).key.as_str(), &of(3).folders),
            ("/w/a", &paths(&["/w/a"]))
        );
        let ticked =
            store
                .connection()
                .query_row("SELECT folder FROM validated_items", [], |row| {
                    row.get::<_, String>(0)
                });
        assert_eq!(ticked.unwrap(), r"C:\code\atelier");
    }

    #[test]
    fn migrates_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/mirador.db");
        Store::open(&path).unwrap();
        let store = Store::open(&path).unwrap();
        assert!(store.workspaces().unwrap().is_empty());
        Store::open_read_only(&path).unwrap();
    }

    #[test]
    fn migration_14_adds_the_hours_and_forgets_the_signatures() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mirador.db");
        let old = base_at_version(&path, 13);
        let minutes = DayMinutes::default();
        old.execute(
            "INSERT INTO day_usage (day, session_id, cwd, tokens, cost, unpriced, answers, minutes)
             VALUES ('2026-11-02', 'gone', '/w', 900, 1.5, 0, 3, ?1)",
            [minutes.as_bytes()],
        )
        .unwrap();
        old.execute(
            "INSERT INTO usage_files (path, size, modified) VALUES ('/p/gone.jsonl', 10, 20)",
            [],
        )
        .unwrap();
        drop(old);

        let store = Store::open(&path).unwrap();
        // The day kept reads as before, without hours; every transcript is to read again.
        let kept = store.session_days("gone").unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!((kept[0].tokens, kept[0].answers), (900, 3));
        assert_eq!(kept[0].hours, None);
        assert!(store.usage_signatures().unwrap().is_empty());

        // A day read with its hours keeps them.
        let mut hours = HourTokens::default();
        hours.add(9, 700);
        hours.add(23, 200);
        let day = DayUsage {
            hours: Some(hours),
            ..kept[0].clone()
        };
        let read = SessionRead {
            path: "/p/gone.jsonl".into(),
            signature: Signature::default(),
            session_id: "gone".into(),
            days: vec![day.clone()],
        };
        assert!(store.save_session_days(&[(read, true)]).unwrap());
        let again = store.session_days("gone").unwrap();
        assert_eq!(again, vec![day]);
        assert_eq!(again[0].hours.unwrap().get(23), 200);
        // Reopened: nothing migrates twice.
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.session_days("gone").unwrap()[0].hours, Some(hours));
        assert_eq!(store.usage_signatures().unwrap().len(), 1);
    }

    #[test]
    fn the_sessions_kept_before_other_tools_are_claude_codes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mirador.db");
        // The migration that adds the tool is the one naming this column.
        let before = MIGRATIONS
            .iter()
            .position(|sql| sql.contains("ADD COLUMN agent TEXT"))
            .unwrap();
        let old = base_at_version(&path, before);
        old.execute(
            "INSERT INTO sessions (session_id, state, cwd, started_at, last_activity_at)
             VALUES ('old', 'idle', '/w/a', 1, 2)",
            [],
        )
        .unwrap();
        drop(old);
        let store = Store::open(&path).unwrap();
        let mut session = store.session("old").unwrap().unwrap();
        assert_eq!(session.agent, AgentKind::ClaudeCode);
        assert_eq!(session.cwd, PathBuf::from("/w/a"));

        session.session_id = "codex".into();
        session.agent = AgentKind::Codex;
        assert!(store.insert_transcript_session(&session).unwrap());
        assert_eq!(store.session("codex").unwrap(), Some(session.clone()));
        session.title = Some("Export".into());
        store.save_session(&session).unwrap();
        assert_eq!(store.session("codex").unwrap(), Some(session));
    }

    #[test]
    fn detection_never_overrides_the_user() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            store
                .upsert_candidates(&[candidate("/w/a", "a")], 1)
                .unwrap(),
            1
        );
        let id = store.workspaces().unwrap()[0].id;

        // A suggestion follows detection.
        store
            .upsert_candidates(&[candidate("/w/a", "a2")], 2)
            .unwrap();
        assert_eq!(store.workspace(id).unwrap().unwrap().name, "a2");

        // A validated workspace keeps its name.
        store
            .set_workspace_status(id, WorkspaceStatus::Validated)
            .unwrap();
        let mut renamed = candidate("/w/a", "a3");
        renamed.last_opened_at = Some(50);
        store.upsert_candidates(&[renamed], 3).unwrap();
        let w = store.workspace(id).unwrap().unwrap();
        assert_eq!(w.name, "a2");
        assert_eq!(w.last_opened_at, Some(50));

        // An ignored workspace stays out of the snapshot.
        store
            .set_workspace_status(id, WorkspaceStatus::Ignored)
            .unwrap();
        assert!(store.snapshot(0).unwrap().workspaces.is_empty());
    }

    #[test]
    fn a_workspace_added_by_hand_is_validated_and_kept() {
        let store = Store::open_in_memory().unwrap();
        let id = store.add_workspace(&candidate("/w/new", "new"), 1).unwrap();
        let w = store.workspace(id).unwrap().unwrap();
        assert_eq!(w.status, WorkspaceStatus::Validated);
        assert_eq!(w.folders, vec![PathBuf::from("/w/new")]);
        // Added again after being hidden: the same one, shown again.
        store
            .set_workspace_status(id, WorkspaceStatus::Ignored)
            .unwrap();
        assert_eq!(
            store.add_workspace(&candidate("/w/new", "x"), 2).unwrap(),
            id
        );
        assert_eq!(
            store.workspace(id).unwrap().unwrap().status,
            WorkspaceStatus::Validated
        );
        // A later detection that does not find it keeps it.
        store
            .upsert_candidates(&[candidate("/w/other", "other")], 3)
            .unwrap();
        assert!(store.workspace(id).unwrap().is_some());
    }

    #[test]
    fn pinning_validates_and_hiding_unpins() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_candidates(&[candidate("/w/a", "a"), candidate("/w/b", "b")], 1)
            .unwrap();
        let id = store.workspaces().unwrap()[0].id;
        assert!(store.set_workspace_pinned(id, true).unwrap());
        let w = store.workspace(id).unwrap().unwrap();
        assert!(w.pinned);
        assert_eq!(w.status, WorkspaceStatus::Validated);

        // Detection keeps a pinned workspace even when it no longer finds it.
        store
            .upsert_candidates(&[candidate("/w/b", "b")], 2)
            .unwrap();
        assert!(store.workspace(id).unwrap().unwrap().pinned);

        store
            .set_workspace_status(id, WorkspaceStatus::Ignored)
            .unwrap();
        assert!(!store.workspace(id).unwrap().unwrap().pinned);
        assert!(!store.set_workspace_pinned(999, true).unwrap());
    }

    #[test]
    fn a_session_host_is_kept_once_known() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.set_session_host("s1", "cursor").unwrap());
        assert!(
            !store.set_session_host("s1", "iterm").unwrap(),
            "the first one stays"
        );
        assert_eq!(
            store.session_hosts().unwrap().get("s1").map(String::as_str),
            Some("cursor")
        );
    }

    #[test]
    fn tags_are_cleaned_kept_by_detection_and_validate() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_candidates(&[candidate("/w/a", "a"), candidate("/w/b", "b")], 1)
            .unwrap();
        let id = store.workspaces().unwrap()[0].id;
        let tags = vec![
            " Freelance ".to_string(),
            "freelance".into(),
            "Perso".into(),
        ];
        assert!(store.set_workspace_tags(id, &tags).unwrap());
        let w = store.workspace(id).unwrap().unwrap();
        assert_eq!(w.tags, vec!["Freelance", "Perso"]);
        assert_eq!(w.status, WorkspaceStatus::Validated);
        // A new detection leaves the tags alone.
        store
            .upsert_candidates(&[candidate("/w/a", "a"), candidate("/w/b", "b")], 2)
            .unwrap();
        assert_eq!(store.workspace(id).unwrap().unwrap().tags.len(), 2);
        assert!(store.set_workspace_tags(id, &[]).unwrap());
        assert!(store.workspace(id).unwrap().unwrap().tags.is_empty());
        assert!(!store.set_workspace_tags(999, &tags).unwrap());
    }

    fn tagged_store(tags: &[&[&str]]) -> (Store, Vec<i64>) {
        let store = Store::open_in_memory().unwrap();
        let candidates: Vec<Candidate> = (0..tags.len())
            .map(|n| candidate(&format!("/w/{n}"), &format!("w{n}")))
            .collect();
        store.upsert_candidates(&candidates, 1).unwrap();
        let mut ids = Vec::new();
        for (n, list) in tags.iter().enumerate() {
            let id = store
                .workspaces()
                .unwrap()
                .into_iter()
                .find(|w| w.name == format!("w{n}"))
                .unwrap()
                .id;
            let list: Vec<String> = list.iter().map(|t| t.to_string()).collect();
            store.set_workspace_tags(id, &list).unwrap();
            ids.push(id);
        }
        (store, ids)
    }

    fn tags_of(store: &Store, id: i64) -> Vec<String> {
        store.workspace(id).unwrap().unwrap().tags
    }

    #[test]
    fn a_tag_is_renamed_on_every_workspace() {
        let (store, ids) = tagged_store(&[
            &["Freelance", "Maison", "Client"],
            &["maison"],
            &["perso", "Maison"],
            &["Perso"],
            &[],
        ]);
        // A hidden workspace is renamed too, and stays hidden.
        store
            .set_workspace_status(ids[1], WorkspaceStatus::Ignored)
            .unwrap();
        assert_eq!(store.rename_tag("MAISON", " Chez  moi ").unwrap(), 3);
        assert_eq!(tags_of(&store, ids[0]), ["Freelance", "Chez moi", "Client"]);
        assert_eq!(tags_of(&store, ids[1]), ["Chez moi"]);
        assert_eq!(
            store.workspace(ids[1]).unwrap().unwrap().status,
            WorkspaceStatus::Ignored
        );
        assert_eq!(tags_of(&store, ids[2]), ["perso", "Chez moi"]);
        assert_eq!(tags_of(&store, ids[3]), ["Perso"]);

        // Into a tag in use: kept once, and spelled as typed everywhere.
        assert_eq!(store.rename_tag("chez moi", "Perso").unwrap(), 3);
        assert_eq!(tags_of(&store, ids[0]), ["Freelance", "Perso", "Client"]);
        assert_eq!(tags_of(&store, ids[1]), ["Perso"]);
        assert_eq!(tags_of(&store, ids[2]), ["Perso"]);
        assert_eq!(tags_of(&store, ids[3]), ["Perso"]);

        // Only the case or accents.
        assert_eq!(store.rename_tag("Perso", "PERSO").unwrap(), 4);
        assert_eq!(tags_of(&store, ids[2]), ["PERSO"]);

        // Nothing carries it, the same name again, or an empty name: nothing changes.
        assert_eq!(store.rename_tag("Absent", "Freelance").unwrap(), 0);
        assert_eq!(store.rename_tag("PERSO", "PERSO").unwrap(), 0);
        assert_eq!(store.rename_tag("PERSO", "   ").unwrap(), 0);
        assert_eq!(tags_of(&store, ids[3]), ["PERSO"]);
    }

    #[test]
    fn a_tag_is_deleted_from_every_workspace() {
        let (store, ids) = tagged_store(&[&["Été", "Freelance"], &["ete"], &["Freelance"]]);
        assert_eq!(store.delete_tag(" ÉTÉ ").unwrap(), 2);
        assert_eq!(tags_of(&store, ids[0]), ["Freelance"]);
        assert!(tags_of(&store, ids[1]).is_empty());
        // Still validated: only the tags change.
        assert_eq!(
            store.workspace(ids[1]).unwrap().unwrap().status,
            WorkspaceStatus::Validated
        );
        assert_eq!(tags_of(&store, ids[2]), ["Freelance"]);
        assert_eq!(store.delete_tag("Été").unwrap(), 0);
        assert_eq!(store.delete_tag("").unwrap(), 0);
    }

    #[test]
    fn detection_removes_stale_suggestions_only() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_candidates(
                &[
                    candidate("/w/commissions/backend", "backend"),
                    candidate("/w/commissions/frontend", "frontend"),
                    candidate("/w/kept", "kept"),
                    candidate("/w/set-aside", "set-aside"),
                ],
                1,
            )
            .unwrap();
        let id_of = |key: &str| {
            store
                .workspaces()
                .unwrap()
                .into_iter()
                .find(|w| w.key == key)
                .map(|w| w.id)
        };
        let kept = id_of("/w/kept").unwrap();
        let set_aside = id_of("/w/set-aside").unwrap();
        store
            .set_workspace_status(kept, WorkspaceStatus::Validated)
            .unwrap();
        store
            .set_workspace_status(set_aside, WorkspaceStatus::Ignored)
            .unwrap();
        let backend = id_of("/w/commissions/backend").unwrap();
        let mut session = Session {
            session_id: "s1".into(),
            workspace_id: Some(backend),
            title: None,
            state: SessionState::Idle,
            cwd: PathBuf::from("/w/commissions/backend"),
            transcript_path: None,
            entrypoint: None,
            started_at: 1,
            last_activity_at: 1,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        };
        store.save_session(&session).unwrap();

        // The new rules find one workspace for the opened folder instead of its two repos.
        assert_eq!(
            store
                .upsert_candidates(&[candidate("/w/commissions", "commissions")], 2)
                .unwrap(),
            1
        );
        let mut keys: Vec<String> = store
            .workspaces()
            .unwrap()
            .into_iter()
            .map(|w| w.key)
            .collect();
        keys.sort();
        assert_eq!(keys, vec!["/w/commissions", "/w/kept", "/w/set-aside"]);
        session.workspace_id = None;
        assert_eq!(store.unattached_sessions().unwrap(), vec![session]);

        // An empty detection removes nothing.
        store.upsert_candidates(&[], 3).unwrap();
        assert_eq!(store.workspaces().unwrap().len(), 3);
    }

    #[test]
    fn requests_close_once() {
        let store = Store::open_in_memory().unwrap();
        let session = Session {
            session_id: "s1".into(),
            workspace_id: None,
            title: None,
            state: SessionState::Waiting,
            cwd: PathBuf::from("/w/a"),
            transcript_path: None,
            entrypoint: Some("claude-vscode".into()),
            started_at: 1,
            last_activity_at: 1,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        };
        store.save_session(&session).unwrap();
        let request = Request {
            id: 0,
            session_id: "s1".into(),
            agent_id: None,
            kind: RequestKind::Permission,
            tool_name: Some("Bash".into()),
            tool_input: json!({"command": "ls"}),
            suggestions: vec![json!({"type": "addRules"})],
            text: "ls".into(),
            received_at: 2,
            status: RequestStatus::Pending,
            answer: None,
            answered_at: None,
            channel: None,
            in_editor: false,
        };
        let id = store.insert_request(&request).unwrap();
        assert_eq!(store.pending_for_session("s1").unwrap().len(), 1);
        let answer = json!({"kind": "allow"});
        assert!(
            store
                .close_request(
                    id,
                    RequestStatus::Answered,
                    Some(&answer),
                    Some(Channel::Cli),
                    3
                )
                .unwrap()
        );
        assert!(
            !store
                .close_request(id, RequestStatus::Expired, None, None, 4)
                .unwrap()
        );
        let stored = store.request(id).unwrap().unwrap();
        assert_eq!(stored.status, RequestStatus::Answered);
        assert_eq!(store.requests_since(3).unwrap().len(), 1, "closed at 3");
        assert!(store.requests_since(4).unwrap().is_empty());
        assert_eq!(stored.channel, Some(Channel::Cli));
        assert_eq!(stored.suggestions, vec![json!({"type": "addRules"})]);
        assert_eq!(store.purge_closed_requests(10).unwrap(), 1);

        // A permission waiting in the editor keeps its mark (migration 11).
        let notice = Request {
            kind: RequestKind::Notice,
            suggestions: Vec::new(),
            received_at: 20,
            in_editor: true,
            ..request
        };
        let id = store.insert_request(&notice).unwrap();
        assert!(store.request(id).unwrap().unwrap().in_editor);
        let recent = store.session_requests_since("s1", 15).unwrap();
        assert_eq!(recent.len(), 1);
        assert!(recent[0].in_editor && recent[0].tool_name.is_some());
        assert!(store.session_requests_since("s2", 15).unwrap().is_empty());
    }

    #[test]
    fn a_bookmark_is_set_once_and_taken_off() {
        use crate::bookmarks::Bookmark;
        let store = Store::open_in_memory().unwrap();
        store
            .conn
            .execute_batch("PRAGMA foreign_keys = OFF;")
            .unwrap();
        let answer = Bookmark {
            uuid: "a1".into(),
            added_at: 5,
            written_at: Some(3),
        };
        assert!(store.add_bookmark("s1", &answer, "Le début").unwrap());
        assert!(!store.add_bookmark("s1", &answer, "autre").unwrap());
        // The whole conversation beside one of its answers.
        let whole = Bookmark::of_conversation(8);
        assert!(whole.is_of_conversation() && !answer.is_of_conversation());
        assert!(store.add_bookmark("s1", &whole, "").unwrap());
        assert!(!store.add_bookmark("s1", &whole, "").unwrap());
        let mut kept = store.bookmarks().unwrap();
        kept.sort_by_key(|(_, b, _)| b.added_at);
        assert_eq!(
            kept,
            [
                ("s1".to_string(), answer, "Le début".to_string()),
                ("s1".to_string(), whole, String::new()),
            ]
        );
        assert!(store.remove_bookmark("s1", "").unwrap());
        assert!(!store.remove_bookmark("s1", "").unwrap());
        assert_eq!(store.bookmarks().unwrap().len(), 1);
    }

    #[test]
    fn an_item_is_ticked_once_per_folder() {
        let store = Store::open_in_memory().unwrap();
        let (app, site) = (Path::new("/w/app"), Path::new("/w/site"));
        assert!(store.tick_item(app, "Le menu", 5).unwrap());
        assert!(!store.tick_item(app, "Le menu", 9).unwrap());
        assert!(store.tick_item(site, "Le menu", 6).unwrap());
        let ticked = store.ticked_items().unwrap();
        assert_eq!(ticked[app].get("Le menu"), Some(&5));
        assert!(store.untick_item(app, "Le menu").unwrap());
        assert!(!store.untick_item(app, "Le menu").unwrap());
        let ticked = store.ticked_items().unwrap();
        assert!(!ticked.contains_key(app) && ticked[site].len() == 1);
    }

    #[test]
    fn settings_round_trip() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.setting("scan_roots").unwrap(), None);
        store.set_setting("scan_roots", "[]").unwrap();
        store.set_setting("scan_roots", "[\"/w\"]").unwrap();
        assert_eq!(
            store.setting("scan_roots").unwrap().as_deref(),
            Some("[\"/w\"]")
        );
    }

    #[test]
    fn a_workspace_seen_open_counts_as_opened() {
        let store = Store::open_in_memory().unwrap();
        let mut opened = candidate("/w/mirador", "mirador");
        opened.last_opened_at = Some(100);
        let id = store.add_workspace(&opened, 1).unwrap();
        assert!(store.mark_workspaces_seen_open(&[id], 500).unwrap());
        assert_eq!(
            store.workspace(id).unwrap().unwrap().last_opened_at,
            Some(500)
        );
        // Never back in time.
        assert!(!store.mark_workspaces_seen_open(&[id], 400).unwrap());
        assert_eq!(
            store.workspace(id).unwrap().unwrap().last_opened_at,
            Some(500)
        );
        assert!(!store.mark_workspaces_seen_open(&[id + 1], 600).unwrap());
    }
}
