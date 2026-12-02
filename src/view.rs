use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::view::minijinja::{self, Error as JinjaError, ErrorKind, Value as JinjaValue};

use crate::context::{HrefOptions, SharedRouteIndex, current_context};
use crate::i18n::TextResolver;

/// Registers Saola MiniJinja helper functions (`text`, `trans`, and `href`) on `env`.
pub fn register_minijinja_helpers(
    env: &mut minijinja::Environment<'static>,
    resolver: Arc<TextResolver>,
    routes: Option<SharedRouteIndex>,
) {
    let resolver_text = Arc::clone(&resolver);
    let text_fn = move |key: &str, default: Option<&str>| -> String {
        resolver_text.text(key, &[], default, None)
    };
    env.add_function("text", text_fn.clone());
    env.add_function("trans", text_fn);

    if let Some(shared) = routes {
        env.add_function(
            "href",
            move |name: &str, params: Option<JinjaValue>| -> Result<String, JinjaError> {
                let mut string_params = BTreeMap::new();
                if let Some(map) = params
                    && !map.is_none()
                    && !map.is_undefined()
                {
                    let iter = map.try_iter()?;
                    for key in iter {
                        let value = map.get_item(&key)?;
                        string_params.insert(key.to_string(), value.to_string());
                    }
                }
                let mut options = HrefOptions::default();
                if let Some(ctx) = current_context() {
                    options.context = Some(ctx);
                }
                let index = shared
                    .index()
                    .map_err(|err| JinjaError::new(ErrorKind::InvalidOperation, err.to_string()))?;
                index.href(name, &string_params, &options).map_err(|err| {
                    JinjaError::new(ErrorKind::InvalidOperation, err.to_string())
                })
            },
        );
    }
}
