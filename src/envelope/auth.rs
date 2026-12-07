use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

/// Projected authenticated user sent to the Saola client (`auth.guards.<name>.user`).
/// Never serializes a whole database model; callers project only safe public fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClientAuthUser {
    pub id: Value,
    #[serde(flatten)]
    pub fields: BTreeMap<String, Value>,
}

impl ClientAuthUser {
    pub fn new(id: impl Into<Value>) -> Self {
        Self {
            id: id.into(),
            fields: BTreeMap::new(),
        }
    }

    pub fn with_field(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.fields.insert(key.into(), value.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClientGuardState {
    pub user: Option<ClientAuthUser>,
}

/// Request-scoped authentication projection matching `ClientAuth::export` (`version: 1`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClientAuthProjection {
    pub version: u8,
    #[serde(rename = "defaultGuard")]
    pub default_guard: String,
    pub guards: BTreeMap<String, ClientGuardState>,
}

impl ClientAuthProjection {
    pub fn guest(default_guard: impl Into<String>) -> Self {
        let guard = default_guard.into();
        let mut guards = BTreeMap::new();
        guards.insert(guard.clone(), ClientGuardState { user: None });
        Self {
            version: 1,
            default_guard: guard,
            guards,
        }
    }

    pub fn authenticated(default_guard: impl Into<String>, user: ClientAuthUser) -> Self {
        let guard = default_guard.into();
        let mut guards = BTreeMap::new();
        guards.insert(guard.clone(), ClientGuardState { user: Some(user) });
        Self {
            version: 1,
            default_guard: guard,
            guards,
        }
    }

    pub fn with_guard(mut self, name: impl Into<String>, user: Option<ClientAuthUser>) -> Self {
        self.guards.insert(name.into(), ClientGuardState { user });
        self
    }
}

/// A sign-in provider offered to the client (`authClient.providers`): a same-origin redirect URL, never a credential.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AuthProviderInfo {
    pub name: String,
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AuthEndpoints {
    pub session: String,
    /// `None` when password sign-in is disabled.
    pub login: Option<String>,
    pub logout: String,
}

/// `authClient` of the Standard Auth API (client `AuthClient`, version 1): where `App.Auth.client` signs in and out,
/// with the session's current CSRF token. Sent in `APP_CONFIGS.shared.authClient` and in every auth response.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AuthClientConfig {
    pub version: u8,
    pub guard: String,
    #[serde(rename = "csrfToken")]
    pub csrf_token: Option<String>,
    #[serde(rename = "usernameField")]
    pub username_field: String,
    pub endpoints: AuthEndpoints,
    pub providers: Vec<AuthProviderInfo>,
}

impl AuthClientConfig {
    pub fn new(guard: impl Into<String>, csrf_token: Option<String>, endpoints: AuthEndpoints) -> Self {
        Self { version: 1, guard: guard.into(), csrf_token, username_field: "email".to_owned(), endpoints, providers: Vec::new() }
    }

    pub fn username_field(mut self, field: impl Into<String>) -> Self {
        self.username_field = field.into();
        self
    }

    pub fn provider(mut self, name: impl Into<String>, label: impl Into<String>, url: impl Into<String>) -> Self {
        self.providers.push(AuthProviderInfo { name: name.into(), label: label.into(), url: url.into() });
        self
    }
}

/// Body of a successful session/login/logout answer: the client commits `auth` and the rotated CSRF in `authClient`
/// together. Extra keys (`data`) are ignored by the client, so an app can keep its own payload alongside.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AuthState {
    pub auth: ClientAuthProjection,
    #[serde(rename = "authClient")]
    pub auth_client: AuthClientConfig,
}
