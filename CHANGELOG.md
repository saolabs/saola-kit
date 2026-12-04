# Changelog

## 0.1.3
- i18n: `ClientCatalogs` now knows the registered contexts (a client receives only the scope named after its context); `FileLanguageStore` also reads `<dir>/<locale>/<group>.json`.
- Context router: `ContextRoutes::declare(name, uri)` records a named route without adding a handler.

## 0.1.2
- Added feature `permission`: route-level permission groups (`module_with`, `require`, `enforce_with`, `route.permission`) enforced and recorded in the permission matrix.
- `laravel-rust` requirement widened to `>=0.1, <0.3`.
