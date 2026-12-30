//! Platform-agnostic key-value storage trait.
//!
//! `robroz-ui` never touches the local filesystem or spawns threads directly.
//! Host applications (desktop file/keychain stores, browser `localStorage` /
//! `sessionStorage`, or in-memory test doubles) implement [`Store`].

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Simple string key-value store implemented by each platform host.
pub trait Store: Send + Sync {
    /// Read a previously stored value for `key`, if any.
    fn get(&self, key: &str) -> Option<String>;

    /// Persist `value` under `key`.
    fn set(&self, key: &str, value: &str) -> Result<(), String>;

    /// Delete `key` if present.
    fn remove(&self, key: &str) -> Result<(), String>;
}

/// In-memory [`Store`] for unit tests and ephemeral sessions.
#[derive(Debug, Clone, Default)]
pub struct MemoryStore {
    inner: Arc<Mutex<BTreeMap<String, String>>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Store for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.inner.lock().ok()?.get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| String::from("memory store lock poisoned"))?;
        guard.insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| String::from("memory store lock poisoned"))?;
        guard.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trip() {
        let store = MemoryStore::new();
        assert_eq!(store.get("lang"), None);
        store.set("lang", "zh").unwrap();
        assert_eq!(store.get("lang").as_deref(), Some("zh"));
        store.remove("lang").unwrap();
        assert_eq!(store.get("lang"), None);
    }

    /// Enforce the architecture rule: `robroz-ui` production code must not
    /// touch `std::fs` or spawn threads directly.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn robroz_ui_has_no_direct_fs_or_thread_spawn() {
        let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src_dir];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                    continue;
                }
                if path.file_name().and_then(|n| n.to_str()) == Some("tests.rs") {
                    continue;
                }
                let content = std::fs::read_to_string(&path).unwrap();
                let prod = content.split("#[cfg(test)]").next().unwrap_or(&content);
                assert!(
                    !prod.contains("std::fs::"),
                    "robroz-ui production code must not use std::fs: {}",
                    path.display()
                );
                assert!(
                    !prod.contains("std::thread::spawn") && !prod.contains("thread::spawn"),
                    "robroz-ui production code must not spawn threads: {}",
                    path.display()
                );
            }
        }
    }
}
