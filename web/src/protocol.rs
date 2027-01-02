//! HTTP protocol helpers for the browser client.
//!
//! - [`Token`] redacts itself in `Debug` and `Display` so plaintext tokens
//!   can never leak into logs or panic messages.
//! - [`decode_events_lenient`] decodes `GET /api/groups/{id}/events` one
//!   element at a time so one unknown or malformed event never drops the page.
//! - On `wasm32`, [`WebApi`] uses `window.fetch()` with `Authorization: Bearer`.

use std::fmt;

use robroz_contract::{Event, Group, Me, Said};
use serde::Deserialize;

/// Wrapper around a bearer token that never prints its plaintext value.
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct Token(String);

impl Token {
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into().trim().to_owned())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Raw token value, used only when constructing the `Authorization` header.
    pub fn as_bearer_header(&self) -> Option<String> {
        if self.0.is_empty() {
            None
        } else {
            Some(format!("Bearer {}", self.0))
        }
    }

    /// Raw token value for persisting into `sessionStorage`.
    pub fn as_secret_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// API error classified for the UI (never includes the token).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    Unauthorized,
    Forbidden { code: Option<String> },
    Http { status: u16, code: Option<String> },
    Network(String),
    Decode(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unauthorized => f.write_str("token_rejected"),
            Self::Forbidden { code } => {
                write!(f, "forbidden: {}", code.as_deref().unwrap_or("unknown"))
            }
            Self::Http { status, code } => {
                write!(f, "http {status}: {}", code.as_deref().unwrap_or("error"))
            }
            Self::Network(msg) => write!(f, "network: {msg}"),
            Self::Decode(msg) => write!(f, "decode: {msg}"),
        }
    }
}

/// Normalize a user-supplied host URL.
/// Empty or `/` means same-origin relative `/api/...`.
pub fn normalize_base_url(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    }
}

/// Whether `url` is plain `http://` to a non-loopback host.
pub fn is_unencrypted_remote(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("http://") else {
        return false;
    };
    let host = rest
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    !matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

#[derive(Debug, Deserialize)]
struct RawEventsEnvelope {
    #[serde(default)]
    events: Vec<serde_json::Value>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Debug, Deserialize)]
struct ErrorBody {
    code: Option<String>,
}

/// Decode `/api/groups/{id}/events` response one item at a time.
/// Unknown or malformed items are skipped so a newer host never breaks the page.
pub fn decode_events_lenient(body: &str) -> Result<Vec<Event>, ApiError> {
    let env: RawEventsEnvelope =
        serde_json::from_str(body).map_err(|e| ApiError::Decode(e.to_string()))?;
    let mut out = Vec::with_capacity(env.events.len());
    for item in env.events {
        robroz_ui::cards::v0414::remember_raw(&item);
        crate::thread::remember_delivery_root(&item);
        if let Ok(ev) = serde_json::from_value::<Event>(item) {
            out.push(ev);
        }
    }
    Ok(out)
}

/// Minimal group summary returned by `GET /api/groups`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSummary {
    pub id: String,
    pub name: String,
    pub dm: bool,
    pub unread: u32,
}

impl From<Group> for GroupSummary {
    fn from(g: Group) -> Self {
        Self {
            id: g.id,
            name: g.name,
            dm: g.dm,
            unread: 0,
        }
    }
}

/// Async HTTP client for robroz host.
#[derive(Debug, Clone)]
pub struct WebApi {
    pub base_url: String,
    pub token: Token,
}

impl WebApi {
    pub fn new(base_url: impl Into<String>, token: Token) -> Self {
        Self {
            base_url: normalize_base_url(&base_url.into()),
            token,
        }
    }

    pub fn url(&self, path: &str) -> String {
        if self.base_url.is_empty() {
            path.to_owned()
        } else {
            format!("{}{path}", self.base_url)
        }
    }

    #[cfg(target_arch = "wasm32")]
    async fn request_text(
        &self,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<String, ApiError> {
        use wasm_bindgen::JsCast;
        use wasm_bindgen_futures::JsFuture;
        use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

        let win = web_sys::window()
            .ok_or_else(|| ApiError::Network(String::from("no browser window")))?;
        let opts = RequestInit::new();
        opts.set_method(method);
        opts.set_mode(RequestMode::Cors);

        let headers = Headers::new()
            .map_err(|_| ApiError::Network(String::from("failed to create headers")))?;
        let _ = headers.set("Accept", "application/json");
        if let Some(auth) = self.token.as_bearer_header() {
            let _ = headers.set("Authorization", &auth);
        }
        if let Some(json_body) = body {
            let _ = headers.set("Content-Type", "application/json");
            opts.set_body(&wasm_bindgen::JsValue::from_str(json_body));
        }
        opts.set_headers(&headers);

        let url = self.url(path);
        let req = Request::new_with_str_and_init(&url, &opts)
            .map_err(|_| ApiError::Network(String::from("failed to build request")))?;
        let resp_val = JsFuture::from(win.fetch_with_request(&req))
            .await
            .map_err(|_| ApiError::Network(String::from("fetch failed")))?;
        let resp: Response = resp_val
            .dyn_into()
            .map_err(|_| ApiError::Network(String::from("invalid response")))?;
        let status = resp.status();
        let text = JsFuture::from(
            resp.text()
                .map_err(|_| ApiError::Network(String::from("failed reading body")))?,
        )
        .await
        .map_err(|_| ApiError::Network(String::from("failed reading body")))?
        .as_string()
        .unwrap_or_default();

        if status == 401 {
            return Err(ApiError::Unauthorized);
        }
        if status == 403 {
            let code = serde_json::from_str::<ErrorBody>(&text)
                .ok()
                .and_then(|e| e.code);
            return Err(ApiError::Forbidden { code });
        }
        if !(200..300).contains(&status) {
            let code = serde_json::from_str::<ErrorBody>(&text)
                .ok()
                .and_then(|e| e.code);
            return Err(ApiError::Http { status, code });
        }
        Ok(text)
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn request_text(
        &self,
        _method: &str,
        _path: &str,
        _body: Option<&str>,
    ) -> Result<String, ApiError> {
        Err(ApiError::Network(String::from("wasm32 only")))
    }

    /// v0.4.15: same-origin push subscription request. Returns the body.
    pub async fn push_request(
        &self,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<String, ApiError> {
        self.request_text(method, path, body).await
    }

    /// v0.4.14: answer an option board. Returns the raw card event JSON.
    pub async fn answer_option_board(
        &self,
        id: &str,
        answer: &[String],
    ) -> Result<String, ApiError> {
        let path = format!("/api/option-boards/{id}/answer");
        let payload = serde_json::json!({ "answer": answer }).to_string();
        self.request_text("POST", &path, Some(&payload)).await
    }

    /// v0.4.14: bros visible to the caller, with their owner user ids.
    pub async fn get_bros(&self) -> Result<Vec<robroz_contract::Bro>, ApiError> {
        let body = self.request_text("GET", "/api/bros", None).await?;
        let parsed: robroz_contract::Bros =
            serde_json::from_str(&body).map_err(|e| ApiError::Decode(e.to_string()))?;
        Ok(parsed.bros)
    }

    /// v0.4.14: cards on the group's event list, to refetch a board after 409.
    pub async fn get_cards(
        &self,
        group_id: &str,
    ) -> Result<Vec<robroz_ui::cards::v0414::ComponentCard>, ApiError> {
        let path = format!("/api/groups/{group_id}/events");
        let body = self.request_text("GET", &path, None).await?;
        let env: RawEventsEnvelope =
            serde_json::from_str(&body).map_err(|e| ApiError::Decode(e.to_string()))?;
        Ok(env
            .events
            .iter()
            .filter_map(robroz_ui::cards::v0414::read_card)
            .collect())
    }

    /// v0.4.14: fetch a gallery image with the Authorization header, never
    /// putting the token in the URL.
    pub async fn fetch_image_bytes(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        self.request_bytes(path).await
    }

    #[cfg(target_arch = "wasm32")]
    async fn request_bytes(&self, path: &str) -> Result<Vec<u8>, ApiError> {
        use wasm_bindgen::JsCast;
        use wasm_bindgen_futures::JsFuture;
        use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

        let win = web_sys::window()
            .ok_or_else(|| ApiError::Network(String::from("no browser window")))?;
        let opts = RequestInit::new();
        opts.set_method("GET");
        opts.set_mode(RequestMode::Cors);
        let headers = Headers::new()
            .map_err(|_| ApiError::Network(String::from("failed to create headers")))?;
        if let Some(auth) = self.token.as_bearer_header() {
            let _ = headers.set("Authorization", &auth);
        }
        opts.set_headers(&headers);
        let url = self.url(path);
        let req = Request::new_with_str_and_init(&url, &opts)
            .map_err(|_| ApiError::Network(String::from("failed to build request")))?;
        let resp: Response = JsFuture::from(win.fetch_with_request(&req))
            .await
            .map_err(|_| ApiError::Network(String::from("fetch failed")))?
            .dyn_into()
            .map_err(|_| ApiError::Network(String::from("invalid response")))?;
        let status = resp.status();
        if !(200..300).contains(&status) {
            return Err(ApiError::Http { status, code: None });
        }
        let blob = JsFuture::from(
            resp.blob()
                .map_err(|_| ApiError::Network(String::from("failed reading body")))?,
        )
        .await
        .map_err(|_| ApiError::Network(String::from("failed reading body")))?
        .dyn_into::<web_sys::Blob>()
        .map_err(|_| ApiError::Network(String::from("invalid body")))?;
        let buf = JsFuture::from(blob.array_buffer())
            .await
            .map_err(|_| ApiError::Network(String::from("failed reading body")))?;
        Ok(js_sys::Uint8Array::new(&buf).to_vec())
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn request_bytes(&self, _path: &str) -> Result<Vec<u8>, ApiError> {
        Err(ApiError::Network(String::from("wasm32 only")))
    }

    pub async fn get_me(&self) -> Result<Option<Me>, ApiError> {
        match self.request_text("GET", "/api/me", None).await {
            Ok(body) => {
                let me: Me =
                    serde_json::from_str(&body).map_err(|e| ApiError::Decode(e.to_string()))?;
                Ok(Some(me))
            }
            Err(ApiError::Http { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn get_groups(&self) -> Result<Vec<GroupSummary>, ApiError> {
        let body = self.request_text("GET", "/api/groups", None).await?;
        #[derive(Deserialize)]
        struct GroupsResp {
            groups: Vec<Group>,
        }
        let parsed: GroupsResp =
            serde_json::from_str(&body).map_err(|e| ApiError::Decode(e.to_string()))?;
        Ok(parsed.groups.into_iter().map(GroupSummary::from).collect())
    }

    pub async fn get_events(&self, group_id: &str) -> Result<Vec<Event>, ApiError> {
        let path = format!("/api/groups/{group_id}/events");
        let body = self.request_text("GET", &path, None).await?;
        decode_events_lenient(&body)
    }

    pub async fn get_events_with_threads(&self, group_id: &str) -> Result<Vec<Event>, ApiError> {
        let path = format!("/api/groups/{group_id}/events?includeThreadReplies=true");
        let body = self.request_text("GET", &path, None).await?;
        decode_events_lenient(&body)
    }

    pub async fn say(&self, group_id: &str, text: &str) -> Result<Said, ApiError> {
        let path = format!("/api/groups/{group_id}/say");
        let payload = serde_json::json!({ "body": text }).to_string();
        let body = self.request_text("POST", &path, Some(&payload)).await?;
        serde_json::from_str(&body).map_err(|e| ApiError::Decode(e.to_string()))
    }

    pub async fn decide_approval(&self, approval_id: &str, approve: bool) -> Result<(), ApiError> {
        let action = if approve { "approve" } else { "deny" };
        let path = format!("/api/approvals/{approval_id}/{action}");
        let _ = self.request_text("POST", &path, Some("{}")).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_debug_and_display_are_always_redacted() {
        let tok = Token::new("rbzu_FAKE_SUPER_SECRET_12345");
        assert_eq!(format!("{tok:?}"), "[REDACTED]");
        assert_eq!(format!("{tok}"), "[REDACTED]");
        assert!(!format!("{tok:?}").contains("rbzu_"));
        assert_eq!(
            tok.as_bearer_header().as_deref(),
            Some("Bearer rbzu_FAKE_SUPER_SECRET_12345")
        );
    }

    #[test]
    fn normalize_url_and_unencrypted_check() {
        assert_eq!(normalize_base_url(""), "");
        assert_eq!(normalize_base_url("  /  "), "");
        assert_eq!(
            normalize_base_url("https://a.example/"),
            "https://a.example"
        );
        assert_eq!(
            normalize_base_url("host.local:8787"),
            "https://host.local:8787"
        );
        assert!(is_unencrypted_remote("http://10.0.0.5:8787"));
        assert!(!is_unencrypted_remote("http://127.0.0.1:8787"));
        assert!(!is_unencrypted_remote("http://localhost:8787"));
        assert!(!is_unencrypted_remote("https://host.example"));
    }

    #[test]
    fn lenient_event_decoder_skips_unknown_items() {
        let valid = Event::Message {
            id: String::from("m1"),
            kind: robroz_contract::MessageKind::Text,
            body: String::from("hello"),
            created_at: String::from("2026-12-30T05:00:00Z"),
            images: None,
            author_user_id: None,
            author_name: None,
            thread_root_id: None,
            thread_reply_count: None,
            thread_last_reply_at: None,
        };
        let valid_json = serde_json::to_string(&valid).unwrap();
        let raw =
            format!(r#"{{"events":[{{"type":"unknown_future_card","id":"x1"}},{valid_json}]}}"#);
        let events = decode_events_lenient(&raw).unwrap();
        assert_eq!(events.len(), 1);
    }
}

/// Thread page with decoded gallery and option-board cards.
#[derive(Debug, Clone)]
pub struct WebThreadPage {
    pub page: robroz_contract::ThreadEvents,
    pub components: Vec<robroz_ui::cards::v0414::ComponentCard>,
}

pub fn decode_thread_page(body: &str) -> Result<WebThreadPage, ApiError> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        group_id: String,
        root_message: robroz_contract::Message,
        #[serde(default)]
        events: Vec<serde_json::Value>,
        #[serde(default)]
        reply_count: u32,
        #[serde(default)]
        next_cursor: Option<String>,
    }
    let raw: Raw = serde_json::from_str(body).map_err(|e| ApiError::Decode(e.to_string()))?;
    let mut events = Vec::with_capacity(raw.events.len());
    let mut components = Vec::new();
    for value in raw.events {
        robroz_ui::cards::v0414::remember_raw(&value);
        crate::thread::remember_delivery_root(&value);
        if let Some(card) = robroz_ui::cards::v0414::read_card(&value) {
            components.push(card);
        }
        if let Ok(ev) = serde_json::from_value::<Event>(value) {
            events.push(ev);
        }
    }
    Ok(WebThreadPage {
        page: robroz_contract::ThreadEvents {
            group_id: raw.group_id,
            root_message: raw.root_message,
            events,
            reply_count: raw.reply_count,
            next_cursor: raw.next_cursor,
        },
        components,
    })
}

impl WebApi {
    pub async fn get_thread_page(
        &self,
        group_id: &str,
        root_message_id: &str,
    ) -> Result<WebThreadPage, ApiError> {
        let path = format!(
            "/api/groups/{group_id}/threads/{root_message_id}?limit={}",
            robroz_contract::THREAD_EVENTS_DEFAULT_LIMIT
        );
        let body = self.request_text("GET", &path, None).await?;
        decode_thread_page(&body)
    }

    pub async fn say_in_thread(
        &self,
        group_id: &str,
        root_message_id: &str,
        text: &str,
    ) -> Result<Said, ApiError> {
        let path = format!("/api/groups/{group_id}/say");
        let payload =
            serde_json::json!({ "body": text, "threadRootId": root_message_id }).to_string();
        let body = self.request_text("POST", &path, Some(&payload)).await?;
        serde_json::from_str(&body).map_err(|e| ApiError::Decode(e.to_string()))
    }
}
