//! MiniJinja phía server cho template SSR do `saola-compiler` sinh ra (`rust-saoc view-ssr`).
//!
//! Danh sách hàm ở đây là **hợp đồng** với `saola_compiler::view::SSR_HELPERS` (SPEC §17.14–17.15):
//! `trans text __ route count sprintf json_encode truthy empty index_of auth_user` luôn có;
//! `site_url site_app_url site_asset site_locale site_languages` có khi ứng dụng cấp [`SsrSite`].
//! (`range` là hàm dựng sẵn của MiniJinja.) Test `ssr_contract` kiểm từng hàm theo hành vi của client.
use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::view::minijinja::value::ValueKind;
use laravel::view::minijinja::{self, Error as JinjaError, ErrorKind, State, Value as JinjaValue};

use crate::context::{SharedRouteIndex, current_href_options};
use crate::i18n::TextResolver;

/// Biến hệ thống mà `PageResponse::ssr` đặt vào dữ liệu render (tên cố định theo hợp đồng).
pub const VAR_VIEW_ID: &str = "__VIEW_ID__";
pub const VAR_AUTH_USER: &str = "__auth_user__";
pub const VAR_LOCALE: &str = "__locale__";
pub const VAR_SITE: &str = "__site";

/// Hàm `site_*` của ứng dụng (mỗi app một `Site` riêng, như `App\Support\Site` ở bản PHP).
pub trait SsrSite: Send + Sync {
    fn url(&self, slug: &str, locale: Option<&str>) -> String;
    fn app_url(&self, path: &str, locale: Option<&str>) -> String;
    fn asset(&self, path: &str, locale: Option<&str>) -> String;
    fn languages(&self) -> serde_json::Value;
}

fn err(msg: impl Into<String>) -> JinjaError {
    JinjaError::new(ErrorKind::InvalidOperation, msg.into())
}

fn locale_of(state: &State) -> Option<String> {
    state
        .lookup(VAR_LOCALE)
        .and_then(|v| v.as_str().map(str::to_owned))
}

/// Truthiness của JS: sai = `false`, none/undefined, `0`, NaN, `''`; đúng = mọi thứ còn lại (kể cả `[]`, `{}`, `'0'`).
fn truthy(v: &JinjaValue) -> bool {
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => false,
        ValueKind::Bool => v.is_true(),
        ValueKind::Number => v
            .as_i64()
            .map(|n| n != 0)
            .or_else(|| f64::try_from(v.clone()).ok().map(|f| f != 0.0 && !f.is_nan()))
            .unwrap_or(true),
        ValueKind::String => v.as_str().is_some_and(|s| !s.is_empty()),
        _ => true,
    }
}

/// `App.Helper.empty` của client: null/false/0/`''`/`'0'`/mảng rỗng/đối tượng rỗng.
fn empty(v: &JinjaValue) -> bool {
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => true,
        ValueKind::Bool => !v.is_true(),
        ValueKind::Number => v.as_i64().map(|n| n == 0).unwrap_or(false),
        ValueKind::String => matches!(v.as_str(), Some("") | Some("0")),
        ValueKind::Seq | ValueKind::Map => v.len() == Some(0),
        _ => false,
    }
}

/// `indexOf` của JS cho chuỗi và mảng; -1 khi vắng. Chuỗi tính theo **đơn vị UTF-16** như JS.
fn index_of(hay: &JinjaValue, needle: &JinjaValue) -> i64 {
    if let Some(s) = hay.as_str() {
        let Some(n) = needle.as_str() else { return -1 };
        return s
            .find(n)
            .map(|byte| s[..byte].encode_utf16().count() as i64)
            .unwrap_or(-1);
    }
    hay.try_iter()
        .ok()
        .and_then(|it| it.into_iter().position(|e| e == *needle))
        .map(|i| i as i64)
        .unwrap_or(-1)
}

fn count(v: &JinjaValue) -> i64 {
    match v.kind() {
        ValueKind::Seq | ValueKind::Map => v.len().unwrap_or(0) as i64,
        _ => 0,
    }
}

/// `sprintf` của PHP, phần template dùng: `%s`, `%d`, `%f`, `%%`, đối số vị trí `%1$s`.
fn sprintf(fmt: &str, args: &[JinjaValue]) -> Result<String, JinjaError> {
    let mut out = String::with_capacity(fmt.len());
    let mut chars = fmt.chars().peekable();
    let mut next = 0usize;
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            out.push('%');
            continue;
        }
        let mut digits = String::new();
        while let Some(&d) = chars.peek() {
            if d.is_ascii_digit() {
                digits.push(d);
                chars.next();
            } else {
                break;
            }
        }
        let idx = if chars.peek() == Some(&'$') {
            chars.next();
            digits.parse::<usize>().ok().and_then(|n| n.checked_sub(1))
        } else {
            // chiều rộng/độ chính xác không được hỗ trợ: dừng thay vì in sai
            if !digits.is_empty() {
                return Err(err("sprintf: chiều rộng không được hỗ trợ"));
            }
            let i = next;
            next += 1;
            Some(i)
        };
        let spec = chars.next().ok_or_else(|| err("sprintf: định dạng cụt"))?;
        let arg = idx
            .and_then(|i| args.get(i))
            .ok_or_else(|| err("sprintf: thiếu đối số"))?;
        match spec {
            's' => out.push_str(&if arg.is_none() || arg.is_undefined() { String::new() } else { arg.to_string() }),
            'd' => out.push_str(&(f64::try_from(arg.clone()).map(|f| f as i64).unwrap_or(0)).to_string()),
            'f' => out.push_str(&format!("{:.6}", f64::try_from(arg.clone()).unwrap_or(0.0))),
            other => return Err(err(format!("sprintf: %{other} không được hỗ trợ"))),
        }
    }
    Ok(out)
}

fn replacements(v: &JinjaValue) -> Result<Vec<(String, String)>, JinjaError> {
    let mut out = Vec::new();
    if v.kind() == ValueKind::Map {
        for key in v.try_iter()? {
            let val = v.get_item(&key)?;
            let s = if val.is_none() || val.is_undefined() { String::new() } else { val.to_string() };
            out.push((key.to_string(), s));
        }
    }
    Ok(out)
}

/// Đăng ký toàn bộ hợp đồng helper SSR (xem tài liệu module).
pub fn register_minijinja_helpers(
    env: &mut minijinja::Environment<'static>,
    resolver: Arc<TextResolver>,
    routes: Option<SharedRouteIndex>,
) {
    register_ssr_helpers(env, resolver, routes, None);
}

pub fn register_ssr_helpers(
    env: &mut minijinja::Environment<'static>,
    resolver: Arc<TextResolver>,
    routes: Option<SharedRouteIndex>,
    site: Option<Arc<dyn SsrSite>>,
) {
    // text(key, {thay thế}, mặc định) — như `App.Helper.text`. Dạng cũ `text(key, 'mặc định')` vẫn nhận.
    let r = Arc::clone(&resolver);
    let text_fn = move |state: &State,
                        key: &str,
                        second: Option<JinjaValue>,
                        third: Option<&str>|
          -> Result<String, JinjaError> {
        let (pairs, default) = match &second {
            Some(v) if v.as_str().is_some() => (Vec::new(), v.as_str()),
            Some(v) => (replacements(v)?, third),
            None => (Vec::new(), third),
        };
        let borrowed: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        Ok(r.text(key, &borrowed, default, locale_of(state).as_deref()))
    };
    env.add_function("text", text_fn.clone());
    env.add_function("trans", text_fn.clone());
    // The framework's mail views call its own `__("English text", name=…)`, translated in `lang/<locale>.json`: a key the
    // catalog does not have is looked up there. A MiniJinja environment outside an application has no such function.
    let framework = env.globals().find(|(name, _)| *name == "__").map(|(_, function)| function);
    env.add_function("__", move |state: &State, key: &str, second: Option<JinjaValue>, third: Option<&str>| -> Result<String, JinjaError> {
        let translated = match &framework {
            Some(function) if third.is_none() => Some(function.call(state, &[JinjaValue::from(key)])?),
            _ => None,
        };
        text_fn(state, key, second, third.or(translated.as_ref().and_then(JinjaValue::as_str)))
    });

    env.add_function("truthy", |v: JinjaValue| truthy(&v));
    env.add_function("empty", |v: JinjaValue| empty(&v));
    env.add_function("index_of", |h: JinjaValue, n: JinjaValue| index_of(&h, &n));
    env.add_function("count", |v: JinjaValue| count(&v));
    env.add_function("sprintf", |fmt: &str, rest: minijinja::value::Rest<JinjaValue>| sprintf(fmt, &rest));
    env.add_function("json_encode", |v: JinjaValue| -> Result<String, JinjaError> {
        serde_json::to_string(&v).map_err(|e| err(e.to_string()))
    });
    env.add_function("auth_user", |state: &State| -> JinjaValue {
        state.lookup(VAR_AUTH_USER).unwrap_or_else(|| JinjaValue::from(()))
    });

    let fallback = resolver.default_locale().to_owned();
    env.add_function("site_locale", move |state: &State| locale_of(state).unwrap_or_else(|| fallback.clone()));

    if let Some(shared) = routes {
        // `route` (tên có tiền tố context) và `href` cùng một ánh xạ.
        let href = move |name: &str, params: Option<JinjaValue>| -> Result<String, JinjaError> {
            let mut string_params = BTreeMap::new();
            if let Some(map) = params.filter(|m| !m.is_none() && !m.is_undefined()) {
                for key in map.try_iter()? {
                    let value = map.get_item(&key)?;
                    string_params.insert(key.to_string(), value.to_string());
                }
            }
            let options = current_href_options();
            let index = shared.index().map_err(|e| err(e.to_string()))?;
            index.href(name, &string_params, &options).map_err(|e| err(e.to_string()))
        };
        env.add_function("href", href.clone());
        env.add_function("route", href);
    }

    if let Some(site) = site {
        let s = Arc::clone(&site);
        env.add_function("site_url", move |state: &State, slug: Option<&str>, locale: Option<&str>| {
            let l = locale.map(str::to_owned).or_else(|| locale_of(state));
            s.url(slug.unwrap_or(""), l.as_deref())
        });
        let s = Arc::clone(&site);
        env.add_function("site_app_url", move |state: &State, path: Option<&str>, locale: Option<&str>| {
            let l = locale.map(str::to_owned).or_else(|| locale_of(state));
            s.app_url(path.unwrap_or("/"), l.as_deref())
        });
        let s = Arc::clone(&site);
        env.add_function("site_asset", move |state: &State, path: &str, locale: Option<&str>| {
            let l = locale.map(str::to_owned).or_else(|| locale_of(state));
            s.asset(path, l.as_deref())
        });
        let s = Arc::clone(&site);
        env.add_function("site_languages", move || JinjaValue::from_serialize(s.languages()));
    }
}
