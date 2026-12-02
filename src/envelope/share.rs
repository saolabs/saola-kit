use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use laravel::http::Request;
use serde_json::Value;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("Invalid Saola::share key: {key}")]
pub struct InvalidShareKeyError {
    pub key: String,
}

type ShareResolver = Arc<dyn Fn(&Request) -> laravel::Result<Option<Value>> + Send + Sync>;

/// Request-evaluated shared data resolvers (`Saola::share` -> `APP_CONFIGS.shared`).
/// Returning `None` omits the key; returning `Err` logs and skips the key without breaking the page.
#[derive(Clone, Default)]
pub struct ClientShare {
    resolvers: Arc<RwLock<BTreeMap<String, ShareResolver>>>,
}

impl std::fmt::Debug for ClientShare {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self.resolvers.read().map(|r| r.len()).unwrap_or(0);
        f.debug_struct("ClientShare")
            .field("resolver_count", &count)
            .finish()
    }
}

impl ClientShare {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn share<F>(&self, key: impl Into<String>, resolver: F) -> Result<(), InvalidShareKeyError>
    where
        F: Fn(&Request) -> laravel::Result<Option<Value>> + Send + Sync + 'static,
    {
        let key = key.into();
        if !is_valid_share_key(&key) {
            return Err(InvalidShareKeyError { key });
        }
        if let Ok(mut map) = self.resolvers.write() {
            map.insert(key, Arc::new(resolver));
        }
        Ok(())
    }

    pub fn export(&self, request: &Request) -> BTreeMap<String, Value> {
        let snapshot: Vec<(String, ShareResolver)> = self
            .resolvers
            .read()
            .map(|map| map.iter().map(|(k, v)| (k.clone(), Arc::clone(v))).collect())
            .unwrap_or_default();

        let mut shared = BTreeMap::new();
        for (key, resolver) in snapshot {
            match resolver(request) {
                Ok(Some(value)) => {
                    shared.insert(key, value);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::error!(key = %key, error = %error, "Saola shared data resolver failed");
                }
            }
        }
        shared
    }
}

pub fn is_valid_share_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}
