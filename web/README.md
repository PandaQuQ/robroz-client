# robroz-web

Browser client for robroz built with `iced` (wasm32, WebGL + tiny-skia fallback) and `robroz-skin-web`.

## Token storage & security

- Non-sensitive preferences (`robroz.host`, `robroz.lang`, `robroz.theme`) are stored in `window.localStorage`.
- The per-user bearer token (`rbzu_...`) is stored **only** in `window.sessionStorage` (`robroz.token`) so it survives page reloads within the tab and is cleared automatically when the tab closes. It is never written to `localStorage`, URLs, logs, or DOM attributes.
- SSE streams (`GET /api/groups/{id}/stream`) use `fetch()` + `ReadableStream` so `Authorization: Bearer <token>` and `Last-Event-ID` are sent as HTTP headers rather than query parameters.

## Local development

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
cd web && trunk serve --proxy-backend=http://127.0.0.1:8787/api
```

For offline UI preview without a host, open `http://127.0.0.1:18080/?demo=1`.
