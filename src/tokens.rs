use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::auth::{Authenticatable, RequestGuard};
use laravel::db::{self, AnyTransaction, FromRow, col, values};
use laravel::prelude::Request;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

const CURRENT_TOKEN_CONTEXT_KEY: &str = "saola.current_access_token";

/// Creates Laravel Sanctum's `personal_access_tokens` table on the given transaction.
pub async fn create_personal_access_tokens_table(
    tx: &mut AnyTransaction<'_>,
) -> laravel::Result<()> {
    tx.schema()
        .create("personal_access_tokens", |table| {
            table.id();
            table.uuid_morphs("tokenable");
            table.text("name");
            table.string("token").length(64).unique();
            table.text("abilities").nullable();
            table.timestamp("last_used_at").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamps();
        })
        .await
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PersonalAccessToken {
    pub id: i64,
    pub tokenable_type: String,
    pub tokenable_id: Uuid,
    pub name: String,
    #[serde(skip_serializing)]
    pub token: String,
    pub abilities: Option<String>,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl PersonalAccessToken {
    pub fn abilities_list(&self) -> Vec<String> {
        let Some(raw) = &self.abilities else {
            return Vec::new();
        };
        serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
    }

    pub fn can(&self, ability: &str) -> bool {
        let abilities = self.abilities_list();
        abilities
            .iter()
            .any(|item| item == "*" || item == ability)
    }

    pub fn is_expired(&self) -> bool {
        self.expires_at
            .is_some_and(|exp| exp <= laravel::now().timestamp())
    }

    pub fn to_current(&self) -> CurrentAccessToken {
        CurrentAccessToken {
            id: self.id,
            tokenable_type: self.tokenable_type.clone(),
            tokenable_id: self.tokenable_id,
            name: self.name.clone(),
            abilities: self.abilities_list(),
            last_used_at: self.last_used_at,
            expires_at: self.expires_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentAccessToken {
    pub id: i64,
    pub tokenable_type: String,
    pub tokenable_id: Uuid,
    pub name: String,
    pub abilities: Vec<String>,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
}

impl CurrentAccessToken {
    pub fn can(&self, ability: &str) -> bool {
        self.abilities
            .iter()
            .any(|item| item == "*" || item == ability)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NewAccessToken {
    pub plain_text_token: String,
    pub access_token: PersonalAccessToken,
}

/// Sanctum-compatible personal access token store backed by `personal_access_tokens`.
pub struct TokenStore;

impl TokenStore {
    pub fn hash_token(plain: &str) -> String {
        hex::encode(Sha256::digest(plain.as_bytes()))
    }

    pub fn generate_secret() -> String {
        const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
        const SECRET_LEN: usize = 40;
        // 248 = 62 * 4: reject 248..=255 so every character in ALPHABET is equally likely.
        const UNBIASED_LIMIT: u8 = (256 - (256 % ALPHABET.len())) as u8;

        let mut out = String::with_capacity(SECRET_LEN);
        let mut buf = [0u8; 64];
        while out.len() < SECRET_LEN {
            getrandom::fill(&mut buf).expect("OS CSPRNG should supply random bytes");
            for &b in &buf {
                if b < UNBIASED_LIMIT {
                    out.push(ALPHABET[(b as usize) % ALPHABET.len()] as char);
                    if out.len() == SECRET_LEN {
                        break;
                    }
                }
            }
        }
        out
    }

    pub async fn create_token(
        tokenable_type: &str,
        tokenable_id: Uuid,
        name: &str,
        abilities: &[&str],
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<NewAccessToken> {
        let secret = Self::generate_secret();
        let hash = Self::hash_token(&secret);
        let abilities_json =
            serde_json::to_string(&abilities).unwrap_or_else(|_| "[]".to_owned());
        let now = laravel::now();

        let id = db::table("personal_access_tokens")
            .insert_get_id(
                values! {
                    tokenable_type: tokenable_type,
                    tokenable_id: tokenable_id,
                    name: name,
                    token: &hash,
                    abilities: &abilities_json,
                    last_used_at: Option::<Timestamp>::None,
                    expires_at: expires_at,
                    created_at: &now,
                    updated_at: &now,
                },
                "id",
            )
            .await?;

        let access_token = db::table("personal_access_tokens")
            .find::<PersonalAccessToken>(id)
            .await?
            .ok_or_else(|| laravel::Error::msg("Inserted personal access token could not be loaded"))?;

        Ok(NewAccessToken {
            plain_text_token: format!("{id}|{secret}"),
            access_token,
        })
    }

    pub async fn find_valid_token(bearer: &str) -> laravel::Result<Option<PersonalAccessToken>> {
        let mut token = if let Some((id_str, plain)) = bearer.split_once('|') {
            let Ok(id) = id_str.parse::<i64>() else {
                return Ok(None);
            };
            if plain.is_empty() {
                return Ok(None);
            }
            let Some(record) = db::table("personal_access_tokens")
                .find::<PersonalAccessToken>(id)
                .await?
            else {
                return Ok(None);
            };
            let expected = Self::hash_token(plain);
            if !constant_time_eq_hex(&record.token, &expected) {
                return Ok(None);
            }
            record
        } else {
            if bearer.is_empty() {
                return Ok(None);
            }
            let expected = Self::hash_token(bearer);
            let Some(record) = db::table("personal_access_tokens")
                .filter(col("token").eq(&expected))
                .first::<PersonalAccessToken>()
                .await?
            else {
                return Ok(None);
            };
            if !constant_time_eq_hex(&record.token, &expected) {
                return Ok(None);
            }
            record
        };

        if token.is_expired() {
            return Ok(None);
        }

        let now = laravel::now();
        db::table("personal_access_tokens")
            .filter(col("id").eq(token.id))
            .update(values! { last_used_at: &now })
            .await?;
        token.last_used_at = Some(now.timestamp());

        Ok(Some(token))
    }

    pub async fn revoke_by_id(id: i64) -> laravel::Result<u64> {
        db::table("personal_access_tokens")
            .filter(col("id").eq(id))
            .delete()
            .await
    }

    pub async fn revoke_by_name(
        tokenable_type: &str,
        tokenable_id: Uuid,
        name: &str,
    ) -> laravel::Result<u64> {
        db::table("personal_access_tokens")
            .filter(
                col("tokenable_type").eq(tokenable_type)
                    & col("tokenable_id").eq(tokenable_id)
                    & col("name").eq(name),
            )
            .delete()
            .await
    }

    pub async fn revoke_all(tokenable_type: &str, tokenable_id: Uuid) -> laravel::Result<u64> {
        db::table("personal_access_tokens")
            .filter(
                col("tokenable_type").eq(tokenable_type)
                    & col("tokenable_id").eq(tokenable_id),
            )
            .delete()
            .await
    }
}

fn constant_time_eq_hex(a: &str, b: &str) -> bool {
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

type UserLoader<U> =
    Arc<dyn Fn(Uuid) -> Pin<Box<dyn Future<Output = laravel::Result<Option<U>>> + Send>> + Send + Sync>;

/// Bearer `RequestGuard` compatible with Laravel Sanctum tokens in `personal_access_tokens`.
pub struct SanctumGuard<U: Authenticatable> {
    loader: UserLoader<U>,
    tokenable_types: Option<Vec<String>>,
}

impl<U: Authenticatable> Clone for SanctumGuard<U> {
    fn clone(&self) -> Self {
        Self {
            loader: Arc::clone(&self.loader),
            tokenable_types: self.tokenable_types.clone(),
        }
    }
}

impl<U: Authenticatable> std::fmt::Debug for SanctumGuard<U> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SanctumGuard")
            .field("tokenable_types", &self.tokenable_types)
            .finish()
    }
}

impl<U: Authenticatable> SanctumGuard<U> {
    pub fn new<F, Fut>(loader: F) -> Self
    where
        F: Fn(Uuid) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<U>>> + Send + 'static,
    {
        Self {
            loader: Arc::new(move |id| Box::pin(loader(id))),
            tokenable_types: None,
        }
    }

    /// Restricts accepted tokens to one `tokenable_type` (or call repeatedly to accept both legacy
    /// PHP and Rust model names during strangler migration).
    pub fn with_tokenable_type(mut self, tokenable_type: impl Into<String>) -> Self {
        self.tokenable_types
            .get_or_insert_with(Vec::new)
            .push(tokenable_type.into());
        self
    }
}

impl<U: Authenticatable> RequestGuard for SanctumGuard<U> {
    type User = U;

    async fn user(&self, request: &Request) -> laravel::Result<Option<U>> {
        let Some(bearer) = request.bearer_token() else {
            return Ok(None);
        };
        let Some(token) = TokenStore::find_valid_token(bearer).await? else {
            return Ok(None);
        };
        if let Some(allowed) = &self.tokenable_types
            && !allowed.iter().any(|t| t == &token.tokenable_type)
        {
            return Ok(None);
        }
        let Some(user) = (self.loader)(token.tokenable_id).await? else {
            return Ok(None);
        };

        laravel::context::add_hidden(CURRENT_TOKEN_CONTEXT_KEY, token.to_current());
        Ok(Some(user))
    }
}

/// Returns the active [`CurrentAccessToken`] for the current request if authenticated via [`SanctumGuard`].
pub fn current_access_token() -> Option<CurrentAccessToken> {
    laravel::context::get_hidden::<CurrentAccessToken>(CURRENT_TOKEN_CONTEXT_KEY)
}

/// Returns `true` when there is no bearer token (e.g. web session) OR when the active token grants `ability`.
pub fn token_can(ability: &str) -> bool {
    match current_access_token() {
        Some(token) => token.can(ability),
        None => true,
    }
}

/// Returns `true` only when authenticated via a bearer token that grants `ability`.
pub fn has_token_ability(ability: &str) -> bool {
    current_access_token().is_some_and(|token| token.can(ability))
}

/// Aborts with `403` when authenticated via an access token that does not grant `ability`.
pub fn require_ability(ability: &str) -> laravel::Result<()> {
    if !token_can(ability) {
        return Err(laravel::abort_with(
            403,
            format!("Token lacks required ability `{ability}`."),
        ));
    }
    Ok(())
}
