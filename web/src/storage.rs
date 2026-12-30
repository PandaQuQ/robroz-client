//! Browser storage adapters implementing `robroz_ui::storage::Store`.
//!
//! - `localStorage`: non-sensitive preferences (`robroz.host`, `robroz.lang`, `robroz.theme`).
//! - `sessionStorage`: bearer token (`robroz.token`), scoped to the current tab and
//!   cleared automatically when the tab closes. Never logged.

#[cfg(not(target_arch = "wasm32"))]
use robroz_ui::storage::MemoryStore;
use robroz_ui::storage::Store;

pub const KEY_HOST: &str = "robroz.host";
pub const KEY_LANG: &str = "robroz.lang";
pub const KEY_THEME: &str = "robroz.theme";
pub const KEY_TOKEN: &str = "robroz.token";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebStorageKind {
    Local,
    Session,
}

/// Storage handle backed by browser `localStorage`/`sessionStorage` on wasm32
/// and an in-memory store on native targets (for unit tests).
#[derive(Debug, Clone)]
pub struct BrowserStore {
    #[allow(dead_code)]
    kind: WebStorageKind,
    #[cfg(not(target_arch = "wasm32"))]
    fallback: MemoryStore,
}

impl BrowserStore {
    pub fn local() -> Self {
        Self {
            kind: WebStorageKind::Local,
            #[cfg(not(target_arch = "wasm32"))]
            fallback: MemoryStore::new(),
        }
    }

    pub fn session() -> Self {
        Self {
            kind: WebStorageKind::Session,
            #[cfg(not(target_arch = "wasm32"))]
            fallback: MemoryStore::new(),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn web_storage(&self) -> Option<web_sys::Storage> {
        let win = web_sys::window()?;
        match self.kind {
            WebStorageKind::Local => win.local_storage().ok().flatten(),
            WebStorageKind::Session => win.session_storage().ok().flatten(),
        }
    }
}

impl Store for BrowserStore {
    fn get(&self, key: &str) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            self.web_storage()?.get_item(key).ok().flatten()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.fallback.get(key)
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            let storage = self
                .web_storage()
                .ok_or_else(|| String::from("browser storage unavailable"))?;
            storage
                .set_item(key, value)
                .map_err(|_| String::from("browser storage write failed"))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.fallback.set(key, value)
        }
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            let storage = self
                .web_storage()
                .ok_or_else(|| String::from("browser storage unavailable"))?;
            storage
                .remove_item(key)
                .map_err(|_| String::from("browser storage remove failed"))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.fallback.remove(key)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_and_local_stores_are_isolated() {
        let local = BrowserStore::local();
        let session = BrowserStore::session();
        local.set(KEY_HOST, "https://host.example").unwrap();
        session.set(KEY_TOKEN, "rbzu_FAKE_TEST_TOKEN").unwrap();
        assert_eq!(local.get(KEY_HOST).as_deref(), Some("https://host.example"));
        assert_eq!(local.get(KEY_TOKEN), None);
        assert_eq!(
            session.get(KEY_TOKEN).as_deref(),
            Some("rbzu_FAKE_TEST_TOKEN")
        );
        session.remove(KEY_TOKEN).unwrap();
        assert_eq!(session.get(KEY_TOKEN), None);
    }
}
