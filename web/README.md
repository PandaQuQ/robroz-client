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


## Same-origin reverse proxy (real host)

The robroz host does not send CORS headers, so a browser page served from another
origin cannot call `/api/...` directly. Serve the web bundle and the host API
from **one origin** through a reverse proxy, and leave the host address blank on
the connect screen (blank means same origin). The host itself needs no change.

Build the bundle:

```sh
cd web && trunk build --release   # output in web/dist
```

### Caddy

```caddyfile
:8080 {
    # SSE must not be buffered.
    handle /api/* {
        reverse_proxy 127.0.0.1:8787 {
            flush_interval -1
        }
    }
    handle {
        root * /srv/robroz-web/dist
        try_files {path} /index.html
        file_server
    }
}
```

### nginx

```nginx
server {
    listen 8080;
    root /srv/robroz-web/dist;

    location /api/ {
        proxy_pass http://127.0.0.1:8787;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header Authorization $http_authorization;
        proxy_buffering off;          # keep SSE streaming
        proxy_cache off;
        proxy_read_timeout 1h;
    }

    location / {
        try_files $uri /index.html;
    }
}
```

Replace `127.0.0.1:8787` with the host's listen address. Put TLS in front for
anything other than localhost: the bearer token travels in the
`Authorization` header. For local development, `trunk serve --proxy-backend=...`
also proxies, but note that its `/api` suffix form forwards only `/api`.


### Precompressed brotli and gzip

The release wasm is about 11 MB uncompressed. Precompress the bundle once at
build time and let the proxy serve the precompressed file when the browser
accepts it:

```sh
cd web/dist
for f in *.wasm *.js *.css index.html; do
  brotli -k -q 11 "$f"
  gzip -k -9 "$f"
done
```

Caddy serves these automatically when you enable precompressed files:

```caddyfile
    handle {
        root * /srv/robroz-web/dist
        try_files {path} /index.html
        file_server {
            precompressed br gzip
        }
    }
```

nginx needs `gzip_static` (built in) and, for brotli, the `ngx_brotli` module:

```nginx
    gzip_static on;
    brotli_static on;
```

Do not compress `/api/` responses that carry SSE; leave streaming unbuffered as above.

### CORS

The web client is **same-origin only by design**. It talks to the host through
the reverse proxy on its own origin, and the host sends no CORS headers. Do not
add `Access-Control-Allow-Origin: *`. If cross-origin access is ever needed, it
would use an explicit allowlist of origins, never `*`.

## Pre-release checks (real devices)

Required before the v0.6.0 release; a failure blocks the release. Run against a
same-origin deployment of the web build that the phone can open, using a test
token (`rbzu_FAKE_*`-style accounts only; never a real user's token).

### iOS Safari (iOS 16.4+, real iPhone or macOS Simulator)

1. Tap the composer in the narrow chat view: the soft keyboard opens on the
   first tap and the page does not auto-zoom.
2. Type Chinese Pinyin (for example `nihao` to `你好`): the preedit shows
   cleanly, Return/confirm during composition commits the candidate without
   sending, and committed text is never duplicated.
3. The composer stays visible above the keyboard while typing; tapping or
   scrolling outside dismisses the keyboard and hides the input overlay.
4. Tap the token field on the connect screen: a password keyboard opens, no
   autofill suggestion leaks the token, and Return submits.
5. Tap search in the narrow conversation list: the keyboard opens and Chinese
   input filters the conversations.

### Android Chrome (current stable, real device or emulator with Gboard or another Pinyin IME)

1. Tap the composer: the soft keyboard opens on the first tap, and the layout
   resizes so the composer sits directly above the keyboard (no gap, no
   overlap).
2. Type Chinese Pinyin with Gboard: candidates commit once, the Enter/send key
   during composition does not send, and backspace during composition edits
   the preedit rather than the committed text.
3. Use voice input and the clipboard paste suggestion in the keyboard strip:
   text lands in the composer exactly once.
4. Rotate to landscape and back with the keyboard open: the composer and the
   input overlay stay aligned.
5. Tap the token field: a password keyboard opens, with no suggestion strip
   showing the token; tap search and confirm Chinese filtering works.
6. Press the system back button with the keyboard open: the keyboard closes
   and the chat stays on screen.
