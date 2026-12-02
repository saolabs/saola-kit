use std::sync::Arc;

use laravel::container::Registrar;
use laravel::prelude::Router;
use serde::Serialize;

/// Modular registration unit mirroring Saola's `ModuleServiceProvider` / `ModuleService`.
pub trait SaolaModule: Send + Sync + 'static {
    fn name(&self) -> &'static str;

    fn context(&self) -> &'static str {
        "web"
    }

    fn priority(&self) -> i32 {
        0
    }

    fn register(&self, _app: &mut Registrar) {}

    fn web_routes(&self, _route: &mut Router) {}

    fn api_routes(&self, _route: &mut Router) {}
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleMeta {
    pub name: &'static str,
    pub context: &'static str,
    pub priority: i32,
}

/// Ordered registry of [`SaolaModule`]s executed during provider registration.
#[derive(Clone, Default)]
pub struct ModuleRegistry {
    modules: Vec<Arc<dyn SaolaModule>>,
}

impl std::fmt::Debug for ModuleRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleRegistry")
            .field("modules", &self.metadata())
            .finish()
    }
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add<M: SaolaModule>(&mut self, module: M) -> &mut Self {
        self.modules.push(Arc::new(module));
        self
    }

    pub fn add_arc(&mut self, module: Arc<dyn SaolaModule>) -> &mut Self {
        self.modules.push(module);
        self
    }

    pub fn ordered(&self) -> Vec<Arc<dyn SaolaModule>> {
        let mut ordered = self.modules.clone();
        ordered.sort_by(|a, b| {
            b.priority()
                .cmp(&a.priority())
                .then_with(|| a.name().cmp(b.name()))
        });
        ordered
    }

    pub fn metadata(&self) -> Vec<ModuleMeta> {
        self.ordered()
            .into_iter()
            .map(|m| ModuleMeta {
                name: m.name(),
                context: m.context(),
                priority: m.priority(),
            })
            .collect()
    }

    pub fn register_all(&self, app: &mut Registrar) {
        let ordered = self.ordered();

        for module in &ordered {
            module.register(app);
        }

        let web_modules = ordered.clone();
        app.routing().web(move |route| {
            for module in &web_modules {
                module.web_routes(route);
            }
        });

        app.routing().api(move |route| {
            for module in &ordered {
                module.api_routes(route);
            }
        });
    }
}
