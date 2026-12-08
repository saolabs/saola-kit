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


/// An access token with its refresh token: the pair a short-lived bearer session is made of.
#[derive(Debug, Clone, Serialize)]
pub struct TokenPair {
    /// Sent as `Authorization: Bearer`; lives minutes.
    pub access_token: String,
    /// Seconds until `access_token` expires.
    pub expires_in: i64,
    /// Exchanged once for the next pair (see [`TokenStore::rotate`]); lives days, never authenticates a request.
    pub refresh_token: String,
}

/// Outcome of [`TokenStore::rotate`].
#[derive(Debug, Clone)]
pub enum Rotation {
    /// The refresh token was valid and is now spent; use the new pair for `tokenable_id`.
    Rotated { pair: TokenPair, tokenable_id: Uuid },
    /// Unknown, malformed, expired or wrong-type token.
    Invalid,
    /// A spent token was presented again long after it was used: someone holds a copy. The whole family is revoked.
    Reuse,
    /// A spent token was presented moments after use (two tabs racing); nothing is revoked, retry with the newest token.
    Concurrent,
}

/// A refresh token that is spent stays recognisable this long so a replay can be told from garbage.
const SPENT_WINDOW_SECS: i64 = 24 * 3600;
/// A replay inside this window is treated as a race between two requests of one client, not as theft.
const RACE_GRACE_SECS: i64 = 10;
const REFRESH_ABILITY: &str = r#"["refresh"]"#;
const SPENT_ABILITY: &str = r#"["spent"]"#;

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

    /// Issue an access token (`access_ttl_secs`) and its refresh token (`refresh_ttl_secs`) for one device.
    ///
    /// Both rows share one `name` (`<device>#<family>`), the family. The refresh row has `tokenable_type` `"<type>:refresh"`, so a
    /// [`SanctumGuard`] restricted to `<type>` never accepts it as a bearer credential.
    pub async fn issue_pair(
        tokenable_type: &str,
        tokenable_id: Uuid,
        device: &str,
        abilities: &[&str],
        access_ttl_secs: i64,
        refresh_ttl_secs: i64,
    ) -> laravel::Result<TokenPair> {
        let family = format!("{device}#{}", Self::generate_secret());
        Self::issue_family(tokenable_type, tokenable_id, &family, abilities, access_ttl_secs, refresh_ttl_secs).await
    }

    async fn issue_family(
        tokenable_type: &str,
        tokenable_id: Uuid,
        family: &str,
        abilities: &[&str],
        access_ttl_secs: i64,
        refresh_ttl_secs: i64,
    ) -> laravel::Result<TokenPair> {
        let access = Self::create_token(
            tokenable_type,
            tokenable_id,
            family,
            abilities,
            Some(in_seconds(access_ttl_secs)),
        )
        .await?;
        let refresh = Self::create_token(
            &format!("{tokenable_type}:refresh"),
            tokenable_id,
            family,
            &["refresh"],
            Some(in_seconds(refresh_ttl_secs)),
        )
        .await?;
        Ok(TokenPair {
            access_token: access.plain_text_token,
            expires_in: access_ttl_secs,
            refresh_token: refresh.plain_text_token,
        })
    }

    /// Exchange a refresh token for a new pair and spend the old one. A spent token presented again after the race grace
    /// revokes its whole family (access and refresh rows of that device).
    pub async fn rotate(
        tokenable_type: &str,
        refresh_plain: &str,
        abilities: &[&str],
        access_ttl_secs: i64,
        refresh_ttl_secs: i64,
    ) -> laravel::Result<Rotation> {
        let refresh_type = format!("{tokenable_type}:refresh");
        let Some((id_str, secret)) = refresh_plain.split_once('|') else { return Ok(Rotation::Invalid) };
        let Ok(id) = id_str.parse::<i64>() else { return Ok(Rotation::Invalid) };
        if secret.is_empty() {
            return Ok(Rotation::Invalid);
        }
        let Some(row) = db::table("personal_access_tokens").find::<PersonalAccessToken>(id).await? else {
            return Ok(Rotation::Invalid);
        };
        if row.tokenable_type != refresh_type || !constant_time_eq_hex(&row.token, &Self::hash_token(secret)) {
            return Ok(Rotation::Invalid);
        }
        let now = laravel::now();
        if row.abilities.as_deref() == Some(SPENT_ABILITY) {
            if row.is_expired() {
                return Ok(Rotation::Invalid);
            }
            let used = row.last_used_at.map_or(0, |t| t.as_second());
            if now.timestamp().as_second() - used <= RACE_GRACE_SECS {
                return Ok(Rotation::Concurrent);
            }
            Self::revoke_family(tokenable_type, row.tokenable_id, &row.name).await?;
            return Ok(Rotation::Reuse);
        }
        if row.is_expired() {
            Self::revoke_by_id(row.id).await?;
            return Ok(Rotation::Invalid);
        }
        // Spend it atomically: only one of two racing requests changes a row that is still `refresh`.
        let spent = db::table("personal_access_tokens")
            .filter(col("id").eq(row.id) & col("abilities").eq(REFRESH_ABILITY))
            .update(values! {
                abilities: SPENT_ABILITY,
                last_used_at: &now,
                expires_at: in_seconds(SPENT_WINDOW_SECS),
            })
            .await?;
        if spent == 0 {
            return Ok(Rotation::Concurrent);
        }
        let pair = Self::issue_family(tokenable_type, row.tokenable_id, &row.name, abilities, access_ttl_secs, refresh_ttl_secs).await?;
        Self::prune_expired().await?;
        Ok(Rotation::Rotated { pair, tokenable_id: row.tokenable_id })
    }

    /// Delete every token of one device login (its access and refresh rows) by family name.
    pub async fn revoke_family(tokenable_type: &str, tokenable_id: Uuid, family: &str) -> laravel::Result<u64> {
        let a = Self::revoke_by_name(tokenable_type, tokenable_id, family).await?;
        let b = Self::revoke_by_name(&format!("{tokenable_type}:refresh"), tokenable_id, family).await?;
        Ok(a + b)
    }

    /// Drop rows past their expiry (expired access tokens, spent refresh tokens beyond their detection window).
    pub async fn prune_expired() -> laravel::Result<u64> {
        let now = laravel::now();
        db::table("personal_access_tokens").filter(col("expires_at").lt(&now)).delete().await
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

/// The instant `secs` from now.
fn in_seconds(secs: i64) -> Timestamp {
    Timestamp::from_second(laravel::now().timestamp().as_second() + secs).expect("token expiry within the supported range")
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
