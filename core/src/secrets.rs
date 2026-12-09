//! Keys kept in the system's keychain (cahier des charges, « Trousseau ») through the `keyring`
//! crate: Keychain on macOS, Credential Manager on Windows, Secret Service on Linux. One item
//! per key, service « Mirador », the account naming the provider (« linear », « anthropic »,
//! « typesafe »). Never in SQLite, never in a file, never in a log.
//!
//! Tests use [`MemorySecret`]: they never touch the keychain.

use std::sync::Mutex;

/// Where a key lives.
pub trait SecretStore: Send + Sync {
    /// `None` when no key is saved.
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, secret: &str) -> Result<(), String>;
    /// Nothing to delete is not an error.
    fn delete(&self) -> Result<(), String>;
}

/// The system's keychain: service « Mirador », one account per key.
pub struct Keychain {
    service: String,
    account: String,
}

impl Keychain {
    pub const SERVICE: &'static str = "Mirador";
    pub const LINEAR_ACCOUNT: &'static str = "linear";

    /// The item of `account` under the service « Mirador ».
    pub fn new(account: &str) -> Self {
        Self {
            service: Self::SERVICE.into(),
            account: account.into(),
        }
    }

    pub fn linear() -> Self {
        Self::new(Self::LINEAR_ACCOUNT)
    }

    fn entry(&self) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&self.service, &self.account).map_err(keychain_error)
    }
}

impl SecretStore for Keychain {
    fn read(&self) -> Result<Option<String>, String> {
        match self.entry()?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keychain_error(error)),
        }
    }

    fn write(&self, secret: &str) -> Result<(), String> {
        self.entry()?.set_password(secret).map_err(keychain_error)
    }

    fn delete(&self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keychain_error(error)),
        }
    }
}

fn keychain_error(error: keyring::Error) -> String {
    tr!("Le trousseau ne répond pas : {0}", error)
}

/// A key held in memory, for tests and previews.
#[derive(Default)]
pub struct MemorySecret(Mutex<Option<String>>);

impl MemorySecret {
    pub fn with(secret: &str) -> Self {
        Self(Mutex::new(Some(secret.to_string())))
    }
}

impl SecretStore for MemorySecret {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.0.lock().map_err(|e| e.to_string())?.clone())
    }

    fn write(&self, secret: &str) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = Some(secret.to_string());
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }
}

/// Checks what the user pasted: trimmed, one word. The check stays loose (Linear's keys start
/// with `lin_api_`, Anthropic's with `sk-ant-`): the provider itself says whether a key is valid.
pub fn normalize_key(pasted: &str) -> Result<String, String> {
    let key = pasted.trim();
    if key.is_empty() {
        return Err(tr!("La clé est vide.").into());
    }
    if key.chars().any(char::is_whitespace) {
        return Err(tr!("La clé ne doit pas contenir d'espace.").into());
    }
    Ok(key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_secret_round_trip() {
        let store = MemorySecret::default();
        assert_eq!(store.read().unwrap(), None);
        store.write("lin_api_1").unwrap();
        assert_eq!(store.read().unwrap().as_deref(), Some("lin_api_1"));
        store.delete().unwrap();
        store.delete().unwrap();
        assert_eq!(store.read().unwrap(), None);
    }

    #[test]
    fn checks_the_pasted_key() {
        assert_eq!(normalize_key("  lin_api_abc \n").unwrap(), "lin_api_abc");
        assert!(normalize_key("   ").is_err());
        assert!(normalize_key("lin_api abc").is_err());
    }

    #[test]
    fn one_item_per_provider_under_the_same_service() {
        let linear = Keychain::linear();
        let other = Keychain::new("typesafe");
        assert_eq!(linear.service, "Mirador");
        assert_eq!(linear.account, "linear");
        assert_eq!(other.service, "Mirador");
        assert_eq!(other.account, "typesafe");
    }
}
