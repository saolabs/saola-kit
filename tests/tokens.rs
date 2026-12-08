#![cfg(feature = "tokens")]

mod common;

use laravel::auth::{Authenticatable, Authenticate, Authenticated, RememberToken};
use laravel::db::{self, values};
use laravel::hash::PasswordHash;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use saola_kit::envelope::Envelope;
use saola_kit::tokens::{
    Rotation, SanctumGuard, TokenStore, create_personal_access_tokens_table, current_access_token,
    require_ability,
};
use serde_json::json;

#[model(table = "users")]
#[derive(Authenticatable)]
pub struct TestUser {
    pub id: laravel::str::Uuid,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

async fn chat_me(
    Authenticated(user): Authenticated<TestUser>,
) -> laravel::Result<Envelope<serde_json::Value>> {
    require_ability("chat")?;
    let token = current_access_token();
    Ok(Envelope::ok(json!({
        "id": user.id,
        "name": user.name,
        "token_name": token.as_ref().map(|t| t.name.clone()),
        "has_last_used": token.as_ref().is_some_and(|t| t.last_used_at.is_some()),
    })))
}

async fn admin_only(_user: Authenticated<TestUser>) -> laravel::Result<&'static str> {
    require_ability("admin")?;
    Ok("admin")
}

fn build_app(builder: laravel::foundation::ApplicationBuilder) -> Application {
    builder
        .with_services(|app| {
            let guard = SanctumGuard::<TestUser>::new(|id| async move { TestUser::find(id).await })
                .with_tokenable_type("TestUser")
                .with_tokenable_type("App\\Modules\\User\\Models\\User");
            app.instance(guard);
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route
                    .middleware(Authenticate::via::<SanctumGuard<TestUser>>())
                    .group(|route| {
                        route.get("/chat/me", chat_me);
                        route.get("/admin", admin_only);
                    });
            });
        })
        .create()
}

fn app() -> Application {
    build_app(common::configure())
}

async fn setup_with_user(app: &Application) -> laravel::Result<TestUser> {
    app.scope(async || {
        db::transaction(async |tx| {
            tx.schema()
                .create("users", |table| {
                    table.uuid("id").primary();
                    table.string("name");
                    table.string("email").unique();
                    table.string("password");
                    table.remember_token();
                    table.timestamps();
                })
                .await?;
            create_personal_access_tokens_table(tx).await?;
            Ok(())
        })
        .await?;

        create!(TestUser {
            name: "Alice",
            email: "alice@example.com",
            password: "secret",
        })
        .await
    })
    .await
}

async fn verify_sanctum_contract(app: &Application) -> laravel::Result<()> {
    let user = setup_with_user(app).await?;

    let issued = app
        .scope(async || {
            let expires = laravel::now().plus(90.days()).timestamp();
            TokenStore::create_token("TestUser", user.id, "Buzz MacBook", &["chat"], Some(expires))
                .await
        })
        .await?;

    let (id_part, secret_part) = issued.plain_text_token.split_once('|').unwrap();
    assert_eq!(id_part, issued.access_token.id.to_string());
    assert_eq!(secret_part.len(), 40);
    assert_eq!(
        issued.access_token.token,
        TokenStore::hash_token(secret_part)
    );

    // Valid bearer + chat ability -> 200 and last_used_at populated
    app.get("/api/chat/me")
        .header("authorization", &format!("Bearer {}", issued.plain_text_token))
        .await
        .assert_ok()
        .assert_json(json!({
            "data": {
                "id": user.id,
                "name": "Alice",
                "token_name": "Buzz MacBook",
                "has_last_used": true
            }
        }));

    // Missing ability -> 403
    app.get("/api/admin")
        .header("authorization", &format!("Bearer {}", issued.plain_text_token))
        .await
        .assert_forbidden();

    // Invalid secret -> 401
    app.get("/api/chat/me")
        .header("authorization", &format!("Bearer {id_part}|wrong-secret"))
        .await
        .assert_unauthorized();

    // Missing header -> 401
    app.get("/api/chat/me").await.assert_unauthorized();

    // PHP Sanctum 4.x 48-char token (40-char entropy + 8-char crc32b) + nullable timestamps in DB
    let sanctum4_plain = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789abcd1a2b3c4d";
    let sanctum4_hash = TokenStore::hash_token(sanctum4_plain);
    let legacy_id = app
        .scope(async || {
            db::table("personal_access_tokens")
                .insert_get_id(
                    values! {
                        tokenable_type: "App\\Modules\\User\\Models\\User",
                        tokenable_id: user.id,
                        name: "Old PHP Buzz",
                        token: &sanctum4_hash,
                        abilities: "[\"chat\"]",
                        last_used_at: Option::<Timestamp>::None,
                        expires_at: Option::<Timestamp>::None,
                        created_at: Option::<Timestamp>::None,
                        updated_at: Option::<Timestamp>::None,
                    },
                    "id",
                )
                .await
        })
        .await?;

    // With <id>|<plain>
    app.get("/api/chat/me")
        .header("authorization", &format!("Bearer {legacy_id}|{sanctum4_plain}"))
        .await
        .assert_ok();

    // Raw token fallback (without id|)
    app.get("/api/chat/me")
        .header("authorization", &format!("Bearer {sanctum4_plain}"))
        .await
        .assert_ok();

    // Wildcard ["*"] grants both chat and admin
    let wildcard = app
        .scope(async || {
            TokenStore::create_token("TestUser", user.id, "Root", &["*"], None).await
        })
        .await?;
    app.get("/api/admin")
        .header("authorization", &format!("Bearer {}", wildcard.plain_text_token))
        .await
        .assert_ok();

    // abilities: NULL must deny
    let null_plain = "NullAbilitySecret0123456789abcdefghijklm";
    let null_hash = TokenStore::hash_token(null_plain);
    let null_id = app
        .scope(async || {
            let now = laravel::now();
            db::table("personal_access_tokens")
                .insert_get_id(
                    values! {
                        tokenable_type: "TestUser",
                        tokenable_id: user.id,
                        name: "No Abilities",
                        token: &null_hash,
                        abilities: Option::<String>::None,
                        last_used_at: Option::<Timestamp>::None,
                        expires_at: Option::<Timestamp>::None,
                        created_at: &now,
                        updated_at: &now,
                    },
                    "id",
                )
                .await
        })
        .await?;
    app.get("/api/chat/me")
        .header("authorization", &format!("Bearer {null_id}|{null_plain}"))
        .await
        .assert_forbidden();

    // Revoke by device name (simulating re-login on Buzz MacBook)
    app.scope(async || TokenStore::revoke_by_name("TestUser", user.id, "Buzz MacBook").await)
        .await?;
    app.get("/api/chat/me")
        .header("authorization", &format!("Bearer {}", issued.plain_text_token))
        .await
        .assert_unauthorized();

    // Expiry via time travel
    let short_lived = app
        .scope(async || {
            let expires = laravel::now().plus(2.hours()).timestamp();
            TokenStore::create_token("TestUser", user.id, "Short", &["chat"], Some(expires)).await
        })
        .await?;

    app.travel(3.hours());
    app.get("/api/chat/me")
        .header("authorization", &format!("Bearer {}", short_lived.plain_text_token))
        .await
        .assert_unauthorized();

    Ok(())
}

#[tokio::test]
async fn sanctum_token_creation_verification_abilities_expiry_and_revocation() -> laravel::Result<()> {
    let app = app();
    verify_sanctum_contract(&app).await
}

#[cfg(feature = "database-postgres")]
#[tokio::test]
#[ignore = "requires SAOLA_TEST_PG_URL pointing to a disposable PostgreSQL database with CREATEDB"]
async fn sanctum_tokens_work_on_real_postgres() -> laravel::Result<()> {
    let pg_url = std::env::var("SAOLA_TEST_PG_URL")
        .expect("SAOLA_TEST_PG_URL must be set for Postgres compatibility test");
    let app = build_app(
        laravel::Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([("DATABASE_URL", pg_url.as_str())])
            .refresh_database(),
    );
    verify_sanctum_contract(&app).await
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

const ACCESS_TTL: i64 = 15 * 60;
const REFRESH_TTL: i64 = 30 * 86400;

async fn rotate(app: &Application, token: &str) -> laravel::Result<Rotation> {
    app.scope(async || TokenStore::rotate("TestUser", token, &["chat"], ACCESS_TTL, REFRESH_TTL).await).await
}

#[tokio::test]
async fn refresh_tokens_rotate_expire_and_detect_replay() -> laravel::Result<()> {
    let app = app();
    let user = setup_with_user(&app).await?;
    let pair = app
        .scope(async || TokenStore::issue_pair("TestUser", user.id, "Laptop", &["chat"], ACCESS_TTL, REFRESH_TTL).await)
        .await?;

    app.get("/api/chat/me").header("authorization", &bearer(&pair.access_token)).await.assert_ok();
    // A refresh token is not a credential: it never authenticates a request.
    app.get("/api/chat/me").header("authorization", &bearer(&pair.refresh_token)).await.assert_unauthorized();

    // The access token dies on schedule; the refresh token still works and yields a new pair.
    app.travel(16.minutes());
    app.get("/api/chat/me").header("authorization", &bearer(&pair.access_token)).await.assert_unauthorized();
    let next = match rotate(&app, &pair.refresh_token).await? {
        Rotation::Rotated { pair, tokenable_id } => {
            assert_eq!(tokenable_id, user.id);
            pair
        }
        other => panic!("expected a rotation, got {other:?}"),
    };
    app.get("/api/chat/me").header("authorization", &bearer(&next.access_token)).await.assert_ok();

    // The same refresh token a moment later is a race between two requests, not theft: nothing is revoked.
    let again = rotate(&app, &pair.refresh_token).await?;
    assert!(matches!(again, Rotation::Concurrent), "{again:?}");
    app.get("/api/chat/me").header("authorization", &bearer(&next.access_token)).await.assert_ok();

    // Replayed well after it was spent: someone kept a copy, so the whole device login is revoked.
    app.travel(1.minute());
    let stolen = rotate(&app, &pair.refresh_token).await?;
    assert!(matches!(stolen, Rotation::Reuse), "{stolen:?}");
    app.get("/api/chat/me").header("authorization", &bearer(&next.access_token)).await.assert_unauthorized();
    let after = rotate(&app, &next.refresh_token).await?;
    assert!(matches!(after, Rotation::Invalid), "{after:?}");

    // Garbage, and an access token offered as a refresh token, are plain invalid.
    for junk in ["", "nope", "1|", "x|y", pair.access_token.as_str()] {
        let r = rotate(&app, junk).await?;
        assert!(matches!(r, Rotation::Invalid), "{junk}: {r:?}");
    }
    Ok(())
}
