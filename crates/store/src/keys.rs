use keyring::{Entry, Error};
use secrecy::{ExposeSecret, SecretString};

use crate::Result;

/// API keys, kept in the macOS Keychain or the Windows Credential Manager.
/// They are never written anywhere else.
pub struct Keys {
    service: String,
}

impl Keys {
    /// `service` is the name the system shows next to each key.
    #[must_use]
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_owned(),
        }
    }

    pub fn save(&self, name: &str, key: &SecretString) -> Result<()> {
        self.entry(name)?.set_password(key.expose_secret())?;
        Ok(())
    }

    /// `None` if there is no key with this name.
    pub fn load(&self, name: &str) -> Result<Option<SecretString>> {
        match self.entry(name)?.get_password() {
            Ok(key) => Ok(Some(key.into())),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Succeeds if there was no key to remove.
    pub fn remove(&self, name: &str) -> Result<()> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn entry(&self, name: &str) -> Result<Entry> {
        Ok(Entry::new(&self.service, name)?)
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_saved_replaced_and_removed_in_the_real_store() {
        let keys = Keys::new(&format!("Sky-Dev test {}", std::process::id()));
        let load = || {
            let key = keys.load("provider").unwrap();
            key.map(|key| key.expose_secret().to_owned())
        };
        assert_eq!(load(), None);
        keys.save("provider", &"first".into()).unwrap();
        keys.save("provider", &"second".into()).unwrap();
        assert_eq!(load().as_deref(), Some("second"));
        keys.remove("provider").unwrap();
        keys.remove("provider").unwrap();
        assert_eq!(load(), None);
    }
}
