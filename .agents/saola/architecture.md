# Domains and contexts

Configure the SaolaServiceProvider, contexts, shared services and module registry in the application composition root (typically src/app.rs). Add Cargo features for the capabilities in use. For instance, page enables the Saola page response and SSR support. Follow the existing app's database driver and authentication setup.

Organize src/modules/<domain>/ around business responsibilities. A SaolaModule declares its routes for each supported context. A context describes an audience, URL space, response format and authentication expectations. Start with the surfaces the product needs: app for a signed-in workspace, web for public pages, admin for operators, api for JSON consumers. Several contexts can share one server and one domain model.

- A handler parses and validates input, resolves the actor, checks access, calls the domain service and formats the HTTP response.
- A service owns business invariants, database operations and transaction boundaries. Pass typed inputs and actor identity; keep HTTP requests, redirects, views and context names at the edge.
- Models represent persisted data. Use explicit response DTOs or projections for fields exposed to each client. Keep factories and policies near their model where the project follows this convention.
- Place shared infrastructure such as mail delivery in a system module. Keep rules specific to a domain with that domain. Introduce a repository or adapter when a concrete second implementation or testing boundary justifies it.

Example: submitting a document for review from a web form or a desktop client calls the same service. That service checks ownership and the current revision inside the write operation. The web handler can redirect, the API handler can return JSON, and a worker can use the same rules later.
