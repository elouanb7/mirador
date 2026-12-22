//! The sessions Mirador started itself, kept across runs: once stopped (Mirador quit, or
//! « Arrêter »), the chat still tells they were Mirador's and offers « Reprendre dans Cursor »
//! rather than « Session lancée dans un terminal ».

use crate::session_accounts::SessionAccount;
use crate::store::{Store, StoreError};
use std::collections::{BTreeMap, BTreeSet};

/// The `settings` key: a JSON list of session ids, the latest last.
pub const HISTORY_KEY: &str = "hosted_sessions";
/// The `settings` key of the sessions paid with a key: a JSON object, session id → its account
/// (never the key itself).
pub const ACCOUNTS_KEY: &str = "hosted_accounts";
/// The oldest ones go past this many.
const MAX_KEPT: usize = 200;

/// Every session Mirador hosted that is still remembered.
pub fn list(store: &Store) -> Result<BTreeSet<String>, StoreError> {
    Ok(read(store)?.into_iter().collect())
}

/// Remembers a session Mirador starts.
pub fn remember(store: &Store, session_id: &str) -> Result<(), StoreError> {
    let mut ids = read(store)?;
    ids.retain(|id| id != session_id);
    ids.push(session_id.to_string());
    let excess = ids.len().saturating_sub(MAX_KEPT);
    ids.drain(..excess);
    store.set_setting(
        HISTORY_KEY,
        &serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()),
    )
}

/// The key each session was started with, by session id; the others are the subscription's.
pub fn accounts(store: &Store) -> Result<BTreeMap<String, SessionAccount>, StoreError> {
    Ok(store
        .setting(ACCOUNTS_KEY)?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

/// Remembers who pays for a session about to start: resumed, it goes on with the same key.
/// Those of forgotten sessions go, once there are many.
pub fn remember_account(
    store: &Store,
    session_id: &str,
    account: &SessionAccount,
) -> Result<(), StoreError> {
    let mut accounts = accounts(store)?;
    if accounts.len() >= MAX_KEPT {
        let kept = list(store)?;
        accounts.retain(|id, _| kept.contains(id));
    }
    accounts.insert(session_id.to_string(), account.clone());
    store.set_setting(
        ACCOUNTS_KEY,
        &serde_json::to_string(&accounts).unwrap_or_else(|_| "{}".into()),
    )
}

fn read(store: &Store) -> Result<Vec<String>, StoreError> {
    Ok(store
        .setting(HISTORY_KEY)?
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_sessions() {
        let store = Store::open_in_memory().unwrap();
        assert!(list(&store).unwrap().is_empty());
        remember(&store, "a").unwrap();
        remember(&store, "b").unwrap();
        remember(&store, "a").unwrap();
        assert_eq!(read(&store).unwrap(), ["b", "a"]);
        for i in 0..MAX_KEPT {
            remember(&store, &format!("s{i}")).unwrap();
        }
        let ids = list(&store).unwrap();
        assert_eq!(ids.len(), MAX_KEPT);
        assert!(!ids.contains("b") && ids.contains("s0"));
    }

    #[test]
    fn keeps_who_pays_for_a_session() {
        let store = Store::open_in_memory().unwrap();
        assert!(accounts(&store).unwrap().is_empty());
        let deepseek = SessionAccount {
            provider: "deepseek".into(),
            model: Some("deepseek-flash[1m]".into()),
            context: None,
        };
        remember_account(&store, "a", &deepseek).unwrap();
        remember(&store, "a").unwrap();
        for i in 0..MAX_KEPT {
            remember_account(&store, &format!("never-started-{i}"), &deepseek).unwrap();
        }
        let kept = accounts(&store).unwrap();
        assert_eq!(kept["a"], deepseek);
        assert_eq!(
            kept.len(),
            2,
            "launches that failed are forgotten in the end"
        );
    }
}
