# saola-kit

Core Saola toolkit for **Laravel for Rust** (`laravel-rust`), providing the Saola-specific conventions and contracts on top of Laravel's native routing, database, auth, and view primitives.

## Features

| Feature | Default | Description |
| --- | --- | --- |
| `context` | yes | Multi-context host normalization (`ContextHosts`), cross-host `RouteIndex::href()`, and `client_links()` |
| `envelope` | yes | Saola `{ data, view?, auth? }` JSON `Envelope`, `PageResponse` (`saola_kit::envelope::render`), `ClientAuthProjection`, and `ClientShare` |
| `i18n` | yes | Strict `LanguageTree`/`LanguageJson`, `TextResolver` (`:name`/`:Name`/`:NAME`), and scoped `ClientCatalogs` (`X-Saola-Language`) |
| `masks` | yes | `Mask<T>` projection trait and `PiiMask` helpers |
| `module` | yes | Ordered `SaolaModule` & `ModuleRegistry` |
| `tokens` | no | Laravel Sanctum-compatible `personal_access_tokens` store and `SanctumGuard<U>` (`Authenticate::via`) |
| `repository` | no | `PageParams`, `PageResult`, and `CursorParams` pagination helpers |
| `smtp` | no | SMTP delivery through Laravel mail, using STARTTLS or implicit TLS |
| `view` | no | MiniJinja `text`, `trans`, and `href` helpers |
| `full` | no | Enables all library features above |

Pass-through database driver features (`database-postgres`, `database-mysql`, `database-sqlite`) are also exposed for standalone builds when needed, without forcing a driver on consuming applications.

## Setup

```rust
use laravel::Application;
use saola_kit::SaolaServiceProvider;
use saola_kit::context::{ContextSpec, RouteEntry};

let provider = SaolaServiceProvider::new()
    .with_context(ContextSpec::new("web").with_hosts(["vn360plus.com"]))
    .with_route(RouteEntry::new("web.home", "/"));

Application::configure()
    .with_providers(move |providers| {
        providers.add(provider);
    });
```

## Sanctum-Compatible Bearer Auth (`tokens` feature)

```rust
use laravel::auth::Authenticate;
use saola_kit::tokens::{SanctumGuard, require_ability};

// In src/app.rs (.with_services):
app.instance(
    SanctumGuard::<User>::new(|id| async move { User::find(id).await })
        .with_tokenable_type("App\\Modules\\User\\Models\\User"),
);

// In src/routes/api.rs:
route.middleware(Authenticate::via::<SanctumGuard<User>>()).group(|route| {
    route.get("/chat/me", chat::me);
});
```

## SMTP mail (`smtp` feature)

Enable `smtp` on the `saola-kit` Cargo dependency and register
`SaolaServiceProvider` as shown above. Select the SMTP mailer in the
application's environment:

```dotenv
MAIL_MAILER=smtp
MAIL_HOST=smtp.example.com
MAIL_SCHEME=smtp
MAIL_PORT=587
MAIL_USERNAME=mailer
MAIL_PASSWORD=replace-with-your-smtp-password
MAIL_FROM_ADDRESS=notifications@example.com
MAIL_FROM_NAME="Example"
```

| `MAIL_SCHEME` | Connection | Default port |
| --- | --- | --- |
| `smtp` or omitted | Requires STARTTLS | 587 |
| `smtps` | TLS from connection start | 465 |
| `none` | Plaintext for loopback relays without credentials | 25 |

Set both credential variables for authenticated servers. Omit both for an
unauthenticated relay. Use Laravel's usual `mail::to(...).send(...)` and
`mail::to(...).queue(...)` APIs. The transport sends Laravel's MIME unchanged,
including attachments, and passes Bcc recipients only in the SMTP envelope.
