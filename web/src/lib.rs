//! robroz browser client (`robroz-web`).
//!
//! Built on `iced` (wasm32, WebGL + tiny-skia fallback), `robroz-ui`, and `robroz-skin-web`.

pub mod app;
pub mod fake;
pub mod ime;
pub mod ime_state;
pub mod ime_widget;
pub mod protocol;
pub mod push;
pub mod push_browser;
pub mod push_ui;
pub mod sse;
pub mod storage;
pub mod thread;
