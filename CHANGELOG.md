# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Fluent skin `robroz-skin-fluent` ([#67](https://github.com/PandaQuQ/robroz-client/pull/67)): the default on Windows, selectable with `--skin fluent` or `ROBROZ_SKIN`. Primary buttons use `#b84d1b` with white text at 4.5:1 or better; the brand color `#c8551f` is used only for the selection bar, radio buttons, switches and icons. The double Fluent focus ring and the font choices are approximated, because iced draws only a single 2px focus border.
- Adwaita skin `robroz-skin-adwaita` ([#70](https://github.com/PandaQuQ/robroz-client/pull/70)): selectable with `--skin adwaita` (or `gnome`) or `ROBROZ_SKIN`, and the default on Linux when `XDG_CURRENT_DESKTOP` contains GNOME. Boxed lists for conversations and routines, a flat bold chat title and no system blue.
- Admin users and tokens page (`contract-v0.4.9`; [#68](https://github.com/PandaQuQ/robroz-client/pull/68)): create users (409 `user_name_taken` shown under the name field), issue tokens, list them by `last4`, and revoke with a confirmation. The plaintext token is shown once in a dialog that only closes with 「我已保存」, is masked in `Debug` output and is zeroed when the dialog closes.
- My tokens page (`contract-v0.4.10`; [#69](https://github.com/PandaQuQ/robroz-client/pull/69)): every signed-in user can list, create and revoke their own tokens. The token in use on this client is tagged 「本机」, revoking it asks for confirmation and signs the client out, and the page shows 「有效令牌 N / 20」 and disables creation at the limit (409 `token_limit_reached`).
- Bro contacts (`contract-v0.4.11` / `contract-v0.4.12`; [#71](https://github.com/PandaQuQ/robroz-client/pull/71)): bro detail page with description, groups, routine count and runtime; per-user pin and hide preferences loaded in one request from `GET /api/bros/prefs`; owner-only pause and resume, pause or resume all of the owner's bros, copy and delete. A 409 `bro_paused` shows a banner with a resume button for the owner, and tasks closed with `canceledReason: "bro_deleted"` show as 「已取消（bot 已删除）」.
- Delegation UI (`contract-v0.4.13`; [#73](https://github.com/PandaQuQ/robroz-client/pull/73)): parent task cards list their delegated child tasks with links to each child card and back, live from the group `delegation` events; a refused delegation (`delegation_not_accepted`) is shown in grey and not counted. The bro detail page has an owner-only switch for `acceptDelegationsFromOthers`, off by default.
- Web client and `robroz-skin-web` ([#77](https://github.com/PandaQuQ/robroz-client/pull/77)): the shared `robroz-ui` compiled to WebAssembly with iced, using `fetch` and a streamed SSE reader with no threads. The token is kept in `sessionStorage` and sent only in a header; the host address, theme and language are kept in `localStorage`. Chinese is the default, with a Noto Sans CJK SC subset built in. Same-origin deployment only (no CORS); `web/README.md` has Caddy and nginx reverse-proxy and brotli/gzip pre-compression examples.
- Soft keyboard bridge for the web client ([#79](https://github.com/PandaQuQ/robroz-client/pull/79)): an invisible DOM input over the composer, search box and connect fields opens the system keyboard on touch devices, with IME composition handling (Enter during composition does not send, no double commit) and keyboard-aware layout on iOS and Android. Adds a Medium (500) font subset for titles and sender names on the web client. Real-device IME checks on iOS Safari and Android Chrome are a release gate listed in `web/README.md`.
- Gallery and option board cards (`contract-v0.4.14`; [#80](https://github.com/PandaQuQ/robroz-client/pull/80)): galleries of 1 to 9 images loaded with the auth header, with alt text and a failure placeholder; single- and multiple-choice option boards that are replaced in place by id after an answer, are read-only for anyone but the bro's owner, refetch the card after a 409, and show when a follow-up was skipped because the bro is paused. Cards also appear in the desktop thread drawer.
- Installable PWA and Web Push (`contract-v0.4.15`; [#82](https://github.com/PandaQuQ/robroz-client/pull/82)): a standalone web app manifest with theme color `#b84d1b` and 192, 512 and maskable icons; a service worker registered at `/` that caches only the app shell and never caches `/api/*` or requests carrying a token. Push notifications are merged per group and kind, and tapping one opens the group or thread at `/?group=&event=`, highlighting the reply. Settings gain a Notifications section to turn push on for this device and list or remove registered devices by browser name. On iOS the switch is replaced by a hint to add the app to the Home Screen first. The web client also gets a thread panel: a 360px drawer on wide screens, full screen on narrow ones.

### Changed

- The token-rejected message now reads 「令牌无效或已被吊销，请检查后重试」 on the web, desktop and mobile connect screens ([#77](https://github.com/PandaQuQ/robroz-client/pull/77)).
- Thread replies (`ThreadEvents`) are decoded one event at a time, so an unknown event type or a single bad event is skipped instead of failing the whole thread ([#73](https://github.com/PandaQuQ/robroz-client/pull/73)).
- In Chinese, queued tasks are labelled 「排队中」 instead of 「排队」 ([#73](https://github.com/PandaQuQ/robroz-client/pull/73)).

### Fixed

- Pull requests that change only documentation were blocked by the required Windows and macOS checks, because a skipped matrix job does not report its matrix names. A summary job `cross-check-ok` is now the required check; it fails if the checks fail or are cancelled and passes when they succeed or are skipped ([#83](https://github.com/PandaQuQ/robroz-client/pull/83)).
- Windows and macOS builds failed with E0308 in `theme.rs` after the Adwaita skin landed ([#72](https://github.com/PandaQuQ/robroz-client/pull/72)).

## [0.5.0] - 2026-12-29

### Added

- macOS skin `robroz-skin-macos` and the `SkinId` selector ([#62](https://github.com/PandaQuQ/robroz-client/pull/62)): the macOS skin is the default on macOS and can be selected on other platforms with `--skin macos` or the `ROBROZ_SKIN` environment variable.
- Wave 5 UI (`contract-v0.4.8`; [#63](https://github.com/PandaQuQ/robroz-client/pull/63)): group settings for shared instructions, relative working folder and reply policy; draft cards that only the bro's owner can send or discard, sent once with no automatic retry, with a refresh prompt when a draft is out of date; per-bro runtime isolation; and a bro 「资料」 page.

## [0.4.0] - 2026-12-29

### Added

- Wave 4 UI (`contract-v0.4.7`; [#60](https://github.com/PandaQuQ/robroz-client/pull/60)): paginated routine run history, run a routine once now, edit routines, rerun an interrupted task, edit or answer routine proposal cards, and manage webhook triggers. A trigger's signing secret is shown once in a card with a Copy button.

### Changed

- The composer microphone button uses a primary-color outline instead of blue ([#60](https://github.com/PandaQuQ/robroz-client/pull/60)).

## [0.3.0] - 2026-12-29

### Added

- Wave 1 (`contract-v0.4.4`): group read watermarks and leader controls, conversation-scoped memory filter, skill scripts UI and approval summary, and the global task overview drawer ([#52](https://github.com/PandaQuQ/robroz-client/pull/52), [#53](https://github.com/PandaQuQ/robroz-client/pull/53), [#54](https://github.com/PandaQuQ/robroz-client/pull/54), [#55](https://github.com/PandaQuQ/robroz-client/pull/55)).
- Wave 2 (`contract-v0.4.5`): in-group threads, grouped image attachments and a lightbox viewer ([#56](https://github.com/PandaQuQ/robroz-client/pull/56), [#57](https://github.com/PandaQuQ/robroz-client/pull/57)).
- Wave 3 (`contract-v0.4.6`): in-chat secret request and MCP proposal cards, voice transcription, and compact approval cards on narrow screens ([#58](https://github.com/PandaQuQ/robroz-client/pull/58)).

## [0.2.2] - 2026-12-24

### Added

- 「关于我」 page (v0.3, host robroz#247), Settings, Bros, About me: 「我的资料」 (`scope: user` + `kind: profile`, kept and pending share 1000 characters, usage bar counted in Unicode scalar values, 「快满了」 from 90%) and 「所有 bro 都记得」 (`scope: shared`, one copy, 2000 characters per entry, a count instead of a bar). Add, edit and delete (asks once, cannot be undone) in each section; pending pre-#247 profile rows are answered through their confirm card. Host refusals `profile_memory_full`, `profile_scope_kind` and `memory_too_long` show the page's own Chinese or English copy. A scope the client does not know is shown as its raw tag with 「bro 暂时读不到这条」, still editable and deletable, never dropped. The Memories page now lists a bro's own memories only. The client stays on `contract-v0.3.1`; the scope is read from the wire string until a tag that has `MemoryScope::Shared` is adopted.

## [0.2.1] - 2026-12-24

### Added

- contract-v0.3.1: the client reads optional `Status.startedAt`, handles the stream `resync` frame, and shows `too_many_streams` in the chat top-bar status slot (same capsule as Reconnecting, `status.blocked` yellow dot). When the host sends `startedAt`, duration is exact: 「用了 38 秒」 / "Worked for 38s". Without it (an older host, or after a reconnect with no field) the 「约」 / "~" prefix stays. Under 1s is still 「用了不到 1 秒」 / "Worked for under 1s". On `resync`, existing cards stay on screen and are swapped all at once when the snapshot is complete (the id-carrying last frame). An empty group has no such frame, so the client completes after 300ms of silence; 「同步中…」 / "Syncing…" appears only if the snapshot is still incomplete after 300ms, so a reconnecting empty group does not flash. `too_many_streams` (host SSE cap, 503 + `Retry-After: 5`) auto-reconnects after `Retry-After` (default 5s) and shows 「连接太多了，稍后自动重试」 / "Too many connections. Retrying shortly." The contract crate is on `contract-v0.3.1` (robroz#208, merge `dd74e0c`). The host dev-dependency stays on `contract-v0.3.0` so the `against_host` tests do not pick up the unrelated host 0.2.0 / only_bro routing on the same tag.

- Home list, floating chat top bar, group menu and group profile: the home list has a `+` on top, 64px rows (group avatars stacked like the title capsule, no empty line under a name without preview) with an 8px unread dot, a floating search capsule and a self-row (Settings, and Sign out on this device, which deletes the token stored on this device only). The chat top bar is floating, with a back button that carries the unread count and a ••• menu that opens 4px under the button. View profile, Find in chat, Rename, Members and Delete group talk to the contract-v0.3.0 group APIs from robroz#195. Rename, Members and Delete group are shown together, and only when the chat is not a DM and the user is an admin or created the group; otherwise the entries are omitted. Delete confirms with: "Messages, tasks and routines are deleted, and running tasks are stopped. Bros are kept." / 「聊天记录、任务和例行任务会删掉，正在跑的任务会停掉。bro 不会删。」 `HostNotGroupCreator` and `HostGroupIsDm` use the already-approved copy. iced has no backdrop-blur, so floating buttons use a translucent surface fill.

- Host Docker image and compose example ([#170](https://github.com/PandaQuQ/robroz/pull/170)): `host/Dockerfile` (`debian:bookworm-slim`, Docker CLI, no Node), `deploy/compose.host.yml`, and [docs/docker-host.md](https://github.com/PandaQuQ/robroz/blob/main/docs/docker-host.md). The host binary release is unchanged.

- Release builds push `ghcr.io/pandaquq/robroz-host:<tag>` next to the runner image ([#171](https://github.com/PandaQuQ/robroz/pull/171)): linux/amd64 only, version tags only, no `latest` tag.

- Bro owners and owner-only approvals (v0.2 accounts, first part): a `users` table with a bootstrap admin (the env token and no-token loopback act as it), `GET /api/me`, `Bro.ownerUserId`, one DM per (user, bro), `ownerUserId` / `ownerName` on approval cards, and `authorUserId` / `authorName` on `message` events. Approval cards stay in the group they were raised in; the owner's DM gets a new `approval_reminder` event. See [docs/permissions.md](https://github.com/PandaQuQ/robroz/blob/main/docs/permissions.md).

- Stable machine codes for what the host used to send only as Chinese text, so the host no longer depends on `robroz-card` and that crate can move to the client repo. Additive: no field is removed or changed. `status` events get `statusCode` (`queued` / `running` / `blocked` / `done` / `no_result`), `failureCode` and `failureDetail` (the raw reason without a prefix, so the client adds exactly one 「没做成：」); `delivery` events get `badge` (`briefing`), `failureCode` and `failureDetail`. Every 4xx/5xx JSON error body has a `code` (`robroz_contract::error_codes`); `error` and `message` are for logs only. The legacy Chinese card copy moved to `robroz_contract::legacy` (deprecated). See [docs/api.md](https://github.com/PandaQuQ/robroz/blob/main/docs/api.md#error-codes-v02).

### Changed

- Settings page: grouped cards (radius 16, surface fill, 24px between groups, 12px text3 group titles 8px above the card), 44px rows with 1px border dividers and 16px side padding, the current value in text2 followed by `›`. Groups: General (Language, Appearance), Bros (Model, Search, MCP, Skills, Memories, Routines, Review rules) and Connection (host address). Language and Appearance open a list with a tick on the current choice; Connection opens the existing host form. Sign out on this device sits in its own red card (44px, text centred), with the version in 12px text3 centred under it and 24px (plus a safe-area inset on a phone) below. Mobile gets the same General group, sign-out card and version line. Every settings sub-page, including on a wide desktop, uses the round back button and a 20px title, at most 720px wide and centred. The Allow rules page has no outer card; its input matches the Connection fields. The Model page now shows only the model; Language, Appearance and Connection moved to Settings.

- MCP page: Connect turns a server on and tests it (a stdio server whose command is not yet approved opens the approval panel); Disconnect is `PATCH` `{"enabled":false}` in the expanded row, with Edit and an outline Delete in `danger` text. Connected is muted text with a 6px `status.done` green dot, not a greyed-out button. Groups that use the server are listed one per row with the switch on the right. Transport capsules (All / stdio / HTTP) show when both transports are present; the icon is the name's first letter, because `contract-v0.3.0` has no category or icon field (real categories wait for v0.3). The "{0} connected" count is 13px muted text, not a capsule. The page uses the same 720px centred chrome, round back button and 20px title as other Settings sub-pages. On a phone there is no Add, Edit or Disconnect; the page opens from a Settings row when MCP is available.

- Chat process line: one collapsed line per round with a wall-clock timer. A local timer starts when this session sees a transition into a live run and is exact. Otherwise the fallback is always marked approximate: a live card uses `now − createdAt`, a finished card uses `updatedAt − createdAt`. After a follow-up re-queue, `createdAt` is not reset, so from the second round on the fallback is cumulative. Blocked and queued cards show no timer; a finished card shows the total. A "working" row lists the live bros above the composer. The SSE stream reconnects after 45s with no bytes; the reconnecting banner appears only after more than 30s of continuous failure. A host max-age close reconnects immediately and does not count as a failure. `Last-Event-ID` is sent back verbatim. The contract crate stays on `contract-v0.3.0`. Host `startedAt` is not read in this change; that moves to the small PR after `contract-v0.3.1`.

- Client on `contract-v0.3.0`: failure, progress and approval-reason lines are drawn from `failureCode` + `failureDetail`, `progressCode` + `progressParams` and `reasonCode` with the client's own zh/en copy; host text is never shown. Raw details such as `response_not_json` sit on a monospace detail line under the failure (the old "Show details" toggle is gone). Unknown codes show 「出错了」/ "Something went wrong" (progress: 「进行中」/ "In progress") and are logged.

- `POST /api/approvals/{id}/approve` and `/deny` return 403 `{"code":"approval_forbidden","reason":"not_owner"|"decided"|"expired"}` instead of 409 for an answered or expired card, and for a caller who is not the bro's owner. Renaming a bro, opening its DM or adding it to a group by someone else is 403 `not_bro_owner`. `GET /api/bros` lists the caller's bros. The host no longer writes 「已发到主人私聊」.

### Fixed

- Chat top-bar status capsule (Reconnecting, Syncing…, too many connections): floats over the feed 4px under the title bar and does not reserve layout space, so appearing or disappearing no longer shifts the content.

- MCP title row: the "{0} connected" count and Add sit on the right of ‹ MCP instead of on a second empty-left row. An expanded server uses 16px gaps between the tool list, the group list and the buttons. On a phone the page is read-only (no Add, Edit, Disconnect or Delete). The Slint Connected dot is vertically centred with its label and the group is right-aligned with Connect. The `#MadeWithSlint` badge is removed from Settings (the client is AGPL-3.0-only; Slint is used under GPLv3, which does not require the badge).

- Approve / Reject follow who may answer on the host (`may_answer`): rule and settings cards on the review-rules page show the buttons only to an admin from `/api/me`, and anyone else sees "Waiting for an admin" / 「等管理员确认」 and the rule text, with no "Confirm to add this allow rule" / 「确认后加入放行规则」 line and no buttons; a bro's approval card in a DM shows the buttons only to the bro's owner. If `/api/me` has not loaded, no buttons are shown. No contract change.

- Approval, process and find-in-chat follow-ups from the PR4 review: a non-owner sees "Waiting for this bro's owner" / 「等这个 bro 的主人审批」 (not the owner's account name); a duration under 1s reads "Worked for under 1s" / 「用了不到 1 秒」 (live: "Working under 1s" / 「处理中不到 1 秒」); a task blocked on an approval keeps the `status.blocked` yellow dot; find-in-chat uses the same search capsule as the home list. A truncated sidebar name shows the full name on hover. The sidebar stays 220px.

## [0.1.1] - 2026-11-25

Published as a pre-release.

### Changed

- Release notes are written in English and Chinese, from `.github/release-notes/<tag>.md` or a template, and `v0.*` releases are marked as pre-releases ([#166](https://github.com/PandaQuQ/robroz/pull/166)).

### Fixed

- The Linux client's X11 window icon (`_NET_WM_ICON`) is now 128×128 instead of 512×512, so window managers and taskbars that use it show the robroz icon instead of a generic one. The 512×512 property was about 1 MiB, larger than many X11 clients read ([#167](https://github.com/PandaQuQ/robroz/pull/167)).
- The Windows client no longer opens an extra command-line window on start ([#165](https://github.com/PandaQuQ/robroz/pull/165)). Release builds use the Windows GUI subsystem. Debug builds keep the console. When the client is started from Explorer, stderr output such as a failed preference save or a panic message is not shown; start it from a shell to see it.

## [0.1.0] - 2026-11-25

Published as a pre-release. First release of robroz: a single-user, self-hosted multi-agent workspace with a Rust host and a native desktop client.

### Added

- Window icon for the desktop client, and a Windows exe icon ([#150](https://github.com/PandaQuQ/robroz/pull/150)).
- App icons in release packages ([#161](https://github.com/PandaQuQ/robroz/pull/161)): `robroz.app` ships `icon.icns` (`CFBundleIconFile`); the Linux client tarball ships `robroz.desktop` and `robroz.png`. The same PR adds a `workflow_dispatch` dry run: it builds and packages the binaries, and builds the runner image without pushing it or logging in to GHCR. It does not create a release.
- Release packaging when a `v*` tag is pushed ([#149](https://github.com/PandaQuQ/robroz/pull/149)): draft GitHub Release assets, unsigned, with `SHA256SUMS.txt`. Client archives are Linux x86_64 (`.tar.gz`), Windows x86_64 (`.zip` with the `.exe`), and macOS aarch64 only (`.zip` containing `robroz.app`). The host ships for Linux x86_64 only. Intel Macs are not covered.
- Runner image `ghcr.io/pandaquq/robroz-runner:<tag>` on `v*` tags ([#151](https://github.com/PandaQuQ/robroz/pull/151)): `linux/amd64` only, tagged with the git tag, no `latest` tag. Example: `ROBROZ_IMAGE=ghcr.io/pandaquq/robroz-runner:v0.1.0`.
- Manual platform screenshot workflow for Windows and macOS ([#153](https://github.com/PandaQuQ/robroz/pull/153), [#154](https://github.com/PandaQuQ/robroz/pull/154)).
- Client HTTPS via rustls, and persisted connection settings ([#152](https://github.com/PandaQuQ/robroz/pull/152)). The host address is stored in a `host` file next to `lang`. The token is stored in the OS keyring (macOS Keychain, Windows Credential Manager, Secret Service on Linux), falling back to a `token` file next to `lang` with mode `0600` on Unix. `ROBROZ_HOST` and `ROBROZ_TOKEN` override saved values for the current run and are never written back.
- In-app connection form with Host, Token, and Connect, on the offline pane and in Settings ([#159](https://github.com/PandaQuQ/robroz/pull/159)). A field set by the environment is read-only (`Set by ROBROZ_HOST` / `Set by ROBROZ_TOKEN`). When both are set by the environment, Connect is disabled. A non-local `http://` host shows `Unencrypted. Use HTTPS for remote hosts.` A 401 is titled `Token rejected` (「令牌被拒绝」), with the reason `The host rejected the token. Check ROBROZ_TOKEN.` An unreachable host is titled `Can't reach the host` (「连不上宿主」); the reason line is `Can't reach host.` (「连不上宿主。」) plus the detail.
- Chat feed rendered as bubbles ([#155](https://github.com/PandaQuQ/robroz/pull/155)). Your messages sit on the right; bro status, approval, choice, and confirm cards sit on the left. A delivery with `bot_name` is attached to that bro and follows the usual 2-minute grouping; a delivery without `bot_name` stands alone, with no avatar or name. On macOS the UI font is Hiragino Sans GB; on Windows it is Microsoft YaHei UI.
- Optional `taskId`, `botId`, and `botName` on `Event::Delivery` ([#158](https://github.com/PandaQuQ/robroz/pull/158)). The fields are omitted when absent, so older JSON serializes unchanged.
- Appearance setting ([#160](https://github.com/PandaQuQ/robroz/pull/160)): a Settings row Appearance / 「外观」 under Language, also on the Can't reach the host page, with System / 「跟随系统」, Light / 「浅色」, and Dark / 「深色」. The default is System, which follows the OS live (`iced::system::theme_changes()`). The choice is saved as one line (`system`, `light`, or `dark`) in a `theme` file next to `lang`; no file means System. The footer Dark toggle is removed. `ROBROZ_THEME=light|dark` is honoured only in fake and gallery runs; a fake run with no variable defaults to Light.

### Fixed

- Dark-mode segmented controls show the selected option more clearly ([#162](https://github.com/PandaQuQ/robroz/pull/162)).
- Linux release builds run on older distributions ([#164](https://github.com/PandaQuQ/robroz/pull/164)). They are built on Ubuntu 22.04, and the release job fails if a binary needs glibc newer than 2.35. The client needs glibc 2.35 or newer; the host needs 2.34 or newer. The Linux icon is renamed to `robroz.png` to match `Icon=robroz` in `robroz.desktop`.

### Known issues

- Windows: an extra command-line window opens when the client starts. Leave it open; closing it also quits the client. Fixed in the next release.

[Unreleased]: https://github.com/PandaQuQ/robroz-client/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/PandaQuQ/robroz-client/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/PandaQuQ/robroz-client/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/PandaQuQ/robroz-client/compare/v0.2.2...v0.3.0
[0.2.2]: https://github.com/PandaQuQ/robroz-client/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/PandaQuQ/robroz-client/releases/tag/v0.2.1
[0.1.1]: https://github.com/PandaQuQ/robroz/releases/tag/v0.1.1
[0.1.0]: https://github.com/PandaQuQ/robroz/releases/tag/v0.1.0
