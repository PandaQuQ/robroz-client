//! Async SSE client over browser `fetch()` + `ReadableStream`.
//!
//! Unlike browser `EventSource`, `fetch()` lets us send
//! `Authorization: Bearer <token>` and `Last-Event-ID` as HTTP headers without
//! ever placing the bearer token in a URL, and runs purely on the browser
//! event loop with zero threads.

/// One parsed Server-Sent Events frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseFrame {
    pub id: Option<String>,
    pub event: Option<String>,
    pub data: String,
}

/// Incremental SSE line/frame parser.
#[derive(Debug, Default)]
pub struct SseParser {
    buf: String,
    id: Option<String>,
    event: Option<String>,
    data_lines: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed a UTF-8 chunk from the stream and emit any completed frames.
    pub fn push(&mut self, chunk: &str) -> Vec<SseFrame> {
        self.buf.push_str(chunk);
        let mut frames = Vec::new();
        while let Some(pos) = self.buf.find('\n') {
            let mut line = self.buf.drain(..=pos).collect::<String>();
            if line.ends_with('\n') {
                line.pop();
            }
            if line.ends_with('\r') {
                line.pop();
            }
            if line.is_empty() {
                if !self.data_lines.is_empty() {
                    frames.push(SseFrame {
                        id: self.id.take(),
                        event: self.event.take(),
                        data: self.data_lines.join("\n"),
                    });
                    self.data_lines.clear();
                } else {
                    self.id = None;
                    self.event = None;
                }
                continue;
            }
            if line.starts_with(':') {
                continue;
            }
            let (field, val) = match line.split_once(':') {
                Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
                None => (line.as_str(), ""),
            };
            match field {
                "id" => self.id = Some(val.to_owned()),
                "event" => self.event = Some(val.to_owned()),
                "data" => self.data_lines.push(val.to_owned()),
                _ => {}
            }
        }
        frames
    }
}

/// Items emitted by the live SSE subscription.
#[derive(Debug, Clone)]
pub enum StreamUpdate {
    Connected,
    Event(Box<robroz_contract::Event>),
    Disconnected,
}

/// Connect to `GET /api/groups/{group_id}/stream` via `fetch()` on wasm32.
#[cfg(target_arch = "wasm32")]
pub fn group_stream(
    base_url: String,
    token: crate::protocol::Token,
    group_id: String,
) -> impl futures::Stream<Item = StreamUpdate> {
    use futures::SinkExt;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Headers, ReadableStreamDefaultReader, Request, RequestInit, RequestMode, Response,
    };

    iced::stream::channel(
        32,
        move |mut tx: futures::channel::mpsc::Sender<StreamUpdate>| async move {
            let win = match web_sys::window() {
                Some(w) => w,
                None => {
                    let _ = tx.send(StreamUpdate::Disconnected).await;
                    return;
                }
            };
            let opts = RequestInit::new();
            opts.set_method("GET");
            opts.set_mode(RequestMode::Cors);
            let Ok(headers) = Headers::new() else {
                let _ = tx.send(StreamUpdate::Disconnected).await;
                return;
            };
            let _ = headers.set("Accept", "text/event-stream");
            if let Some(auth) = token.as_bearer_header() {
                let _ = headers.set("Authorization", &auth);
            }
            opts.set_headers(&headers);
            let url = format!("{base_url}/api/groups/{group_id}/stream");
            let Ok(req) = Request::new_with_str_and_init(&url, &opts) else {
                let _ = tx.send(StreamUpdate::Disconnected).await;
                return;
            };
            let Ok(resp_val) = JsFuture::from(win.fetch_with_request(&req)).await else {
                let _ = tx.send(StreamUpdate::Disconnected).await;
                return;
            };
            let Ok(resp) = resp_val.dyn_into::<Response>() else {
                let _ = tx.send(StreamUpdate::Disconnected).await;
                return;
            };
            if !(200..300).contains(&resp.status()) {
                let _ = tx.send(StreamUpdate::Disconnected).await;
                return;
            }
            let Some(body) = resp.body() else {
                let _ = tx.send(StreamUpdate::Disconnected).await;
                return;
            };
            let Ok(reader) = body.get_reader().dyn_into::<ReadableStreamDefaultReader>() else {
                let _ = tx.send(StreamUpdate::Disconnected).await;
                return;
            };
            let _ = tx.send(StreamUpdate::Connected).await;
            let mut parser = SseParser::new();
            loop {
                let Ok(chunk) = JsFuture::from(reader.read()).await else {
                    break;
                };
                let done = js_sys::Reflect::get(&chunk, &wasm_bindgen::JsValue::from_str("done"))
                    .ok()
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if done {
                    break;
                }
                let value =
                    js_sys::Reflect::get(&chunk, &wasm_bindgen::JsValue::from_str("value")).ok();
                if let Some(val) = value {
                    let arr = js_sys::Uint8Array::new(&val);
                    let bytes = arr.to_vec();
                    let text = String::from_utf8_lossy(&bytes);
                    for frame in parser.push(&text) {
                        if let Ok(raw) = serde_json::from_str::<serde_json::Value>(&frame.data) {
                            robroz_ui::cards::v0414::remember_raw(&raw);
                            crate::thread::remember_delivery_root(&raw);
                        }
                        if let Ok(ev) = serde_json::from_str::<robroz_contract::Event>(&frame.data)
                        {
                            if tx.send(StreamUpdate::Event(Box::new(ev))).await.is_err() {
                                return;
                            }
                        }
                    }
                }
            }
            let _ = tx.send(StreamUpdate::Disconnected).await;
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_split_sse_chunks_and_ignores_comments() {
        let mut p = SseParser::new();
        assert!(p
            .push(": keepalive\n\nid: 42\nevent: card\ndata: {\"ok\":")
            .is_empty());
        let frames = p.push("true}\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].id.as_deref(), Some("42"));
        assert_eq!(frames[0].event.as_deref(), Some("card"));
        assert_eq!(frames[0].data, "{\"ok\":true}");
    }
}
