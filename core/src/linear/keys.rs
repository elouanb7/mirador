//! Several Linear keys in one keychain item. A key opens one Linear workspace, so Mirador keeps
//! one per workspace; a single item means the system asks the user once, whatever their number.
//!
//! The item holds a JSON object with, for each key, the Linear workspace it opens (its name shows
//! before Linear is read, even offline). An item written before that is the key alone, as Linear
//! gave it: read as one key whose workspace is not known yet.

use super::Organization;
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;

/// A key as the keychain keeps it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedKey {
    pub key: String,
    /// `None`: a key saved alone, not read with yet.
    #[serde(default)]
    pub organization: Option<Organization>,
    /// Whose key it is.
    #[serde(default)]
    pub viewer: Option<String>,
}

/// Never the key itself: this reaches logs and test failures.
impl std::fmt::Debug for SavedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SavedKey")
            .field("organization", &self.organization)
            .field("viewer", &self.viewer)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize)]
struct Item {
    version: u32,
    keys: Vec<SavedKey>,
}

/// The keys of a keychain item.
pub fn decode(item: &str) -> Result<Vec<SavedKey>, String> {
    let item = item.trim();
    if item.is_empty() {
        return Ok(Vec::new());
    }
    if !item.starts_with('{') {
        return Ok(vec![SavedKey {
            key: item.to_string(),
            organization: None,
            viewer: None,
        }]);
    }
    serde_json::from_str::<Item>(item)
        .map(|item| item.keys)
        // Not serde's words: they may quote the item.
        .map_err(|_| tr!("Les clés Linear du trousseau sont illisibles.").to_string())
}

/// The item to write; `None` without a key: the item goes.
pub fn encode(keys: &[SavedKey]) -> Option<String> {
    if keys.is_empty() {
        return None;
    }
    serde_json::to_string(&Item {
        version: VERSION,
        keys: keys.to_vec(),
    })
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(key: &str, organization: Option<&str>) -> SavedKey {
        SavedKey {
            key: key.into(),
            organization: organization.map(|id| Organization {
                id: id.into(),
                name: "Atelier Nord".into(),
                url_key: "atelier".into(),
            }),
            viewer: Some("Elouan".into()),
        }
    }

    #[test]
    fn several_keys_in_one_item() {
        let keys = vec![saved("lin_api_a", Some("org-a")), saved("lin_api_b", None)];
        assert_eq!(decode(&encode(&keys).unwrap()).unwrap(), keys);
        assert_eq!(encode(&[]), None);
    }

    #[test]
    fn a_key_saved_alone_is_still_read() {
        let keys = decode(" lin_api_old \n").unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].key, "lin_api_old");
        assert_eq!(keys[0].organization, None);
    }

    #[test]
    fn a_broken_item_never_shows_its_content() {
        let error = decode("{\"version\":1,\"keys\":\"lin_api_secret\"}").unwrap_err();
        assert!(!error.contains("lin_api_secret"));
        assert!(!format!("{:?}", saved("lin_api_secret", None)).contains("lin_api_secret"));
    }
}
