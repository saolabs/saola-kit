# Changelog

## 0.1.4
- smtp: runtime mailer `saola` (`use_runtime_mailer`, `set_mail_mode`, `set_mail_mode_provider`, `MailMode`, `SmtpSettings`, `SmtpTls`): SMTP host, port, TLS mode, credentials and sender can come from stored settings and are read on every send; `.env` stays the fallback. `lettre` gains the `builder` feature. `smtp` module is now public.

## 0.1.3
- i18n: `ClientCatalogs` now knows the registered contexts (a client receives only the scope named after its context); `FileLanguageStore` also reads `<dir>/<locale>/<group>.json`.
- Context router: `ContextRoutes::declare(name, uri)` records a named route without adding a handler.

## 0.1.2
- Added feature `permission`: route-level permission groups (`module_with`, `require`, `enforce_with`, `route.permission`) enforced and recorded in the permission matrix.
- `laravel-rust` requirement widened to `>=0.1, <0.3`.
