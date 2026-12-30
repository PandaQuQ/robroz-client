//! Browser side of Web Push: environment detection and the Push API.
//!
//! Same-origin only. The host token is sent as the usual bearer header and is
//! never written anywhere by this module.

use crate::protocol::{ApiError, Token, WebApi};
use crate::push::{
    decode_base64url, is_ios, map_subscription_error, parse_permission, push_support, Permission,
    PushFailure, PushSupport,
};
use robroz_contract::v0415::{
    PushSubscriptionInfo, PushSubscriptions, VapidPublicKey, PUSH_SUBSCRIPTIONS_PATH,
    PUSH_VAPID_PUBLIC_KEY_PATH,
};

/// Local record of the subscription id registered for this browser, so the
/// device list can mark 「此设备」. Not a secret.
pub const KEY_PUSH_ID: &str = "robroz.push.deviceId";

#[derive(Debug, Clone)]
pub struct BrowserEnv {
    pub support: PushSupport,
    pub permission: Permission,
}

#[cfg(target_arch = "wasm32")]
fn get(obj: &wasm_bindgen::JsValue, key: &str) -> wasm_bindgen::JsValue {
    js_sys::Reflect::get(obj, &key.into()).unwrap_or(wasm_bindgen::JsValue::UNDEFINED)
}

#[cfg(target_arch = "wasm32")]
fn has_fn(obj: &wasm_bindgen::JsValue, key: &str) -> bool {
    get(obj, key).is_function()
}

#[cfg(target_arch = "wasm32")]
pub fn browser_env() -> BrowserEnv {
    use wasm_bindgen::JsValue;
    let Some(win) = web_sys::window() else {
        return BrowserEnv {
            support: PushSupport::Unsupported,
            permission: Permission::Default,
        };
    };
    let nav: JsValue = win.navigator().into();
    let ua = win.navigator().user_agent().unwrap_or_default();
    let platform = get(&nav, "platform").as_string().unwrap_or_default();
    let touch = get(&nav, "maxTouchPoints").as_f64().unwrap_or(0.0) as u32;
    let ios = is_ios(&ua, &platform, touch);
    let nav_standalone = get(&nav, "standalone").as_bool().unwrap_or(false);
    let display_standalone = win
        .match_media("(display-mode: standalone)")
        .ok()
        .flatten()
        .map(|m| m.matches())
        .unwrap_or(false);
    let standalone = nav_standalone || display_standalone;
    let win_js: JsValue = win.clone().into();
    let secure = get(&win_js, "isSecureContext").as_bool().unwrap_or(false);
    let sw = get(&nav, "serviceWorker");
    let apis = secure
        && !sw.is_undefined()
        && !sw.is_null()
        && has_fn(&win_js, "PushManager")
        && has_fn(&win_js, "Notification");
    let permission = js_sys::Reflect::get(&win_js, &"Notification".into())
        .ok()
        .map(|n| get(&n, "permission").as_string().unwrap_or_default())
        .map(|p| parse_permission(&p))
        .unwrap_or(Permission::Default);
    BrowserEnv {
        support: push_support(ios, standalone, apis),
        permission,
    }
}

#[cfg(target_arch = "wasm32")]
pub fn current_os() -> Option<&'static str> {
    let win = web_sys::window()?;
    let nav: wasm_bindgen::JsValue = win.navigator().into();
    let ua = win.navigator().user_agent().unwrap_or_default();
    let platform = get(&nav, "platform").as_string().unwrap_or_default();
    let touch = get(&nav, "maxTouchPoints").as_f64().unwrap_or(0.0) as u32;
    crate::push::os_from_navigator(&ua, &platform, touch)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn current_os() -> Option<&'static str> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn browser_env() -> BrowserEnv {
    let _ = (
        is_ios("", "", 0),
        push_support(false, false, false),
        parse_permission(""),
    );
    BrowserEnv {
        support: PushSupport::Unsupported,
        permission: Permission::Default,
    }
}

fn failure_of(err: &ApiError) -> PushFailure {
    match err {
        ApiError::Unauthorized => PushFailure::SignedOut,
        ApiError::Forbidden { code } => map_subscription_error(Some(403), code.as_deref()),
        ApiError::Http { status, code } => map_subscription_error(Some(*status), code.as_deref()),
        ApiError::Network(_) => PushFailure::Network,
        ApiError::Decode(_) => PushFailure::Rejected,
    }
}

pub async fn list_subscriptions(api: &WebApi) -> Result<Vec<PushSubscriptionInfo>, PushFailure> {
    let body = api
        .push_request("GET", PUSH_SUBSCRIPTIONS_PATH, None)
        .await
        .map_err(|e| failure_of(&e))?;
    serde_json::from_str::<PushSubscriptions>(&body)
        .map(|s| s.subscriptions)
        .map_err(|_| PushFailure::Rejected)
}

pub async fn delete_subscription(api: &WebApi, id: &str) -> Result<(), PushFailure> {
    let path = format!("{PUSH_SUBSCRIPTIONS_PATH}/{}", encode_path(id));
    api.push_request("DELETE", &path, None)
        .await
        .map(|_| ())
        .map_err(|e| failure_of(&e))
}

fn encode_path(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn vapid_key(api: &WebApi) -> Result<Vec<u8>, PushFailure> {
    let body = api
        .push_request("GET", PUSH_VAPID_PUBLIC_KEY_PATH, None)
        .await
        .map_err(|e| failure_of(&e))?;
    let key: VapidPublicKey = serde_json::from_str(&body).map_err(|_| PushFailure::Rejected)?;
    decode_base64url(&key.public_key).ok_or(PushFailure::Rejected)
}

/// Result of enabling push on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enabled {
    pub id: String,
    pub endpoint: String,
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    fn promise(v: JsValue) -> Result<js_sys::Promise, PushFailure> {
        v.dyn_into::<js_sys::Promise>()
            .map_err(|_| PushFailure::Browser)
    }

    async fn await_js(v: JsValue) -> Result<JsValue, PushFailure> {
        JsFuture::from(promise(v)?)
            .await
            .map_err(|_| PushFailure::Browser)
    }

    fn call(obj: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, PushFailure> {
        let f = get(obj, name)
            .dyn_into::<js_sys::Function>()
            .map_err(|_| PushFailure::Browser)?;
        let argv = js_sys::Array::new();
        for a in args {
            argv.push(a);
        }
        f.apply(obj, &argv).map_err(|_| PushFailure::Browser)
    }

    pub async fn request_permission() -> Permission {
        let Some(win) = web_sys::window() else {
            return Permission::Default;
        };
        let win_js: JsValue = win.into();
        let Ok(notification) = js_sys::Reflect::get(&win_js, &"Notification".into()) else {
            return Permission::Default;
        };
        match call(&notification, "requestPermission", &[]) {
            Ok(p) => await_js(p)
                .await
                .ok()
                .and_then(|v| v.as_string())
                .map(|s| parse_permission(&s))
                .unwrap_or(Permission::Default),
            Err(_) => Permission::Default,
        }
    }

    async fn registration() -> Result<JsValue, PushFailure> {
        let win = web_sys::window().ok_or(PushFailure::Browser)?;
        let nav: JsValue = win.navigator().into();
        let sw = get(&nav, "serviceWorker");
        let reg = await_js(super::get(&sw, "ready")).await?;
        Ok(reg)
    }

    async fn push_manager() -> Result<JsValue, PushFailure> {
        let reg = registration().await?;
        let pm = get(&reg, "pushManager");
        if pm.is_undefined() || pm.is_null() {
            return Err(PushFailure::Browser);
        }
        Ok(pm)
    }

    /// Current browser subscription as (subscription object, endpoint).
    pub async fn current_subscription() -> Result<Option<(JsValue, String)>, PushFailure> {
        let pm = push_manager().await?;
        let sub = await_js(call(&pm, "getSubscription", &[])?).await?;
        if sub.is_null() || sub.is_undefined() {
            return Ok(None);
        }
        let endpoint = get(&sub, "endpoint").as_string().unwrap_or_default();
        Ok(Some((sub, endpoint)))
    }

    async fn subscribe(key: &[u8]) -> Result<JsValue, PushFailure> {
        let pm = push_manager().await?;
        let opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&opts, &"userVisibleOnly".into(), &JsValue::TRUE);
        let bytes = js_sys::Uint8Array::from(key);
        let _ = js_sys::Reflect::set(&opts, &"applicationServerKey".into(), &bytes);
        await_js(call(&pm, "subscribe", &[opts.into()])?).await
    }

    pub async fn unsubscribe(sub: &JsValue) -> Result<(), PushFailure> {
        await_js(call(sub, "unsubscribe", &[])?).await.map(|_| ())
    }

    fn subscription_json(sub: &JsValue) -> Result<String, PushFailure> {
        let json = call(sub, "toJSON", &[])?;
        js_sys::JSON::stringify(&json)
            .ok()
            .and_then(|s| s.as_string())
            .ok_or(PushFailure::Browser)
    }

    pub async fn enable(api: &WebApi) -> Result<Enabled, PushFailure> {
        if request_permission().await != Permission::Granted {
            return Err(PushFailure::Browser);
        }
        let key = vapid_key(api).await?;
        let mut sub = match current_subscription().await? {
            Some((sub, _)) => sub,
            None => subscribe(&key).await?,
        };
        let mut body = subscription_json(&sub)?;
        let mut result = api
            .push_request("POST", PUSH_SUBSCRIPTIONS_PATH, Some(&body))
            .await;
        if let Err(ApiError::Http { status: 409, code }) = &result {
            if code.as_deref() == Some("push_subscription_conflict") {
                // Contract: unsubscribe, create a new subscription, register it.
                let _ = unsubscribe(&sub).await;
                sub = subscribe(&key).await?;
                body = subscription_json(&sub)?;
                result = api
                    .push_request("POST", PUSH_SUBSCRIPTIONS_PATH, Some(&body))
                    .await;
            }
        }
        let text = match result {
            Ok(t) => t,
            Err(e) => {
                // Don't leave a browser subscription the host doesn't know.
                let _ = unsubscribe(&sub).await;
                return Err(failure_of(&e));
            }
        };
        let info: PushSubscriptionInfo =
            serde_json::from_str(&text).map_err(|_| PushFailure::Rejected)?;
        let endpoint = get(&sub, "endpoint").as_string().unwrap_or_default();
        Ok(Enabled {
            id: info.id,
            endpoint,
        })
    }

    /// Turn push off on this device: unsubscribe in the browser and delete the
    /// host record when known.
    pub async fn disable(api: &WebApi, id: Option<&str>) -> Result<(), PushFailure> {
        if let Ok(Some((sub, _))) = current_subscription().await {
            let _ = unsubscribe(&sub).await;
        }
        if let Some(id) = id {
            delete_subscription(api, id).await?;
        }
        Ok(())
    }

    /// Endpoint of this browser's subscription, if any.
    pub async fn current_endpoint() -> Option<String> {
        current_subscription().await.ok().flatten().map(|(_, e)| e)
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::{current_endpoint, disable, enable, request_permission};

#[cfg(not(target_arch = "wasm32"))]
pub async fn enable(_api: &WebApi) -> Result<Enabled, PushFailure> {
    let _ = vapid_key;
    Err(PushFailure::Browser)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn disable(_api: &WebApi, _id: Option<&str>) -> Result<(), PushFailure> {
    Err(PushFailure::Browser)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn current_endpoint() -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn request_permission() -> Permission {
    Permission::Default
}

#[allow(dead_code)]
fn _token_marker(_: &Token) {}

/// Re-register this browser's current subscription with the host (the page has
/// the bearer token). Used on start and after `pushsubscriptionchange`.
/// Returns `None` when this browser has no subscription.
#[cfg(target_arch = "wasm32")]
pub async fn register_current(api: &WebApi) -> Result<Option<Enabled>, PushFailure> {
    use wasm_bindgen::JsValue;
    let Some((sub, endpoint)) = browser::current_subscription().await? else {
        return Ok(None);
    };
    let json = {
        use wasm_bindgen::JsCast;
        let f = js_sys::Reflect::get(&sub, &"toJSON".into())
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
            .ok_or(PushFailure::Browser)?;
        let json: JsValue = f.call0(&sub).map_err(|_| PushFailure::Browser)?;
        js_sys::JSON::stringify(&json)
            .ok()
            .and_then(|s| s.as_string())
            .ok_or(PushFailure::Browser)?
    };
    let text = api
        .push_request("POST", PUSH_SUBSCRIPTIONS_PATH, Some(&json))
        .await
        .map_err(|e| failure_of(&e))?;
    let info: PushSubscriptionInfo =
        serde_json::from_str(&text).map_err(|_| PushFailure::Rejected)?;
    Ok(Some(Enabled {
        id: info.id,
        endpoint,
    }))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn register_current(_api: &WebApi) -> Result<Option<Enabled>, PushFailure> {
    Ok(None)
}

/// How long a deep-linked thread reply stays highlighted.
pub const THREAD_HIGHLIGHT_MS: i32 = 1500;

#[cfg(target_arch = "wasm32")]
pub async fn delay(ms: i32) {
    use wasm_bindgen::{JsCast, JsValue};
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(win) = web_sys::window() {
            let win: JsValue = win.into();
            if let Ok(timeout) = get(&win, "setTimeout").dyn_into::<js_sys::Function>() {
                if timeout.call2(&win, &resolve, &JsValue::from(ms)).is_ok() {
                    return;
                }
            }
        }
        let _ = resolve.call0(&JsValue::NULL);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn delay(_ms: i32) {}
