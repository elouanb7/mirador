//! The Linear key: the shared keychain module ([`crate::secrets`]), account « linear ».
//! Kept under this name for the Linear code that reads it.

pub use crate::secrets::{Keychain, MemorySecret, SecretStore, normalize_key};
