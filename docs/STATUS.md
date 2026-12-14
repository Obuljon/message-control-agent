# Implementation status

- State: `TELEGRAM_AUTH_SESSION_LIFECYCLE_IMPLEMENTATION`
- Date: 2026-12-10
- Branch: `feat/telegram-auth-session-lifecycle`
- Native verification baseline: `801723a`
- Working tree: lifecycle implementation committed on the feature branch; `learning/` is git-ignored local experimentation
- Local `main`: `cb53c9b` — reviewed AI provider foundation fast-forward
- Protected runtime: integrated and Linux-verified

## Telegram client MVP

Branch `feat/telegram-client-mvp` now bridges the existing official TDLib
transport into the normal Chats page. The client path includes account
switching, protected account metadata, chat discovery, search, unread counts,
message history, incoming refresh, text composition, replies, logout and local
account removal. Photo/document messages are represented with typed metadata;
binary media transfer remains disabled until a secure file-picker contract is
approved. Real Telegram data is never sent to the AI engine.

The account, chat and message persistence path uses the existing protected
SQLite repository boundary and transactional inbound-event deduplication.
Synthetic fixtures remain in Developer Tools and automated tests only.

See [ADR-0022](adr/0022-telegram-client-mvp-boundary.md) for the MVP boundary.

Verification for this work:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — 87 passed, 2 environment tests intentionally ignored |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — 91 passed, 2 environment-dependent tests intentionally ignored |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS |
| Linux `bun run tauri dev` startup | PASS at process level — Vite bound port 1420, desktop binary launched and remained alive until bounded timeout; no panic observed |
| Linux GUI click-level verification | NOT RUN — no GUI automation/display evidence available |
| `bun run test` | PASS — 5 frontend tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS |
| Source-built TDLib readiness test without authentication | PASS |
| Linux desktop startup smoke | PARTIAL — the built binary and bounded `bun run tauri dev` process remained alive until timeout with no panic or port error; interactive GUI verification was unavailable |

## Telegram client MVP acceptance review

The acceptance review found and fixed a concrete isolation defect: history and
manual-send commands now verify that the requested chat belongs to the
selected account in protected SQLite before making a TDLib request. A
cross-account regression test covers the rejection path. Chat discovery,
history, search, unread counts, switching, replies and manual text sending
remain account-scoped; synthetic accounts and developer configuration remain
inside Developer Tools and tests.

The login page now exposes an explicit `Open Chats` action after the backend
reports `authorizationStateReady`, completing the UI transition without
assuming authorization from an intermediate state.

## Telegram authentication and session lifecycle

The authentication/session implementation now includes typed `getMe` account
information, TDLib connection-state observation, idempotent account
initialization, explicit-gate-only persisted-session recovery, and a bounded
Rust lifecycle supervisor. TDLib 1.8.71 remains the single authoritative
runtime. No real account login or real-message exchange was performed.

The default-deny gate remains closed during ordinary startup. Recovery is only
constructed when the separately controlled debug gate is explicitly enabled;
missing vault keys or failed recovery are reported as sanitized recoverable
account states. Remaining gaps are media/client operations, durable update
cursors, interactive GUI acceptance, live authorization, and Windows/macOS
native evidence. See [the architecture](TELEGRAM_CLIENT_ARCHITECTURE.md) and
[the login flow](TELEGRAM_LOGIN_FLOW.md).

Implementation verification so far:

| Check | Result |
|---|---|
| `git diff --check` | PASS |
| `bash scripts/check-no-secrets.sh` | PASS |
| `cargo test --workspace --locked --quiet` | PASS; one Linux Secret Service environment test intentionally ignored |
| `bun run test` | PASS — 5 frontend tests |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS — 25 tests; 1 source-built TDLib test intentionally ignored |
| `cargo test -p wall-e-desktop --locked` | PASS — 13 tests |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |

The credential incident remains contained but not fully remediated: the secret
guard passes, the current tree and scanned build artifacts/logs contain no
matching assignments, and the only matching historical file is the known
`.env.example` content in `14fbc77`. The owner must revoke or replace the
application through Telegram's official application-management surface before
any live authorization. No history rewrite was performed because explicit
owner approval is still required.

Acceptance verification:

| Check | Result |
|---|---|
| Cross-account history boundary regression | PASS — desktop test suite: 13 passed |
| Telegram adapter contract tests | PASS — 22 passed; native TDLib test intentionally ignored without the source-built library |
| Workspace tests | PASS — 88 passed; 2 environment-dependent tests intentionally ignored |
| Source-built TDLib readiness without authentication | PASS |
| Frontend lint, typecheck, tests and build | PASS — 5 frontend tests |
| Tauri debug build | PASS |
| `bun run tauri dev` startup | PARTIAL — desktop process remained alive until bounded timeout with no panic, port error or secret-pattern output; GUI interaction was unavailable |

## AI provider errors show the real reason (2026-12-12)

Owner report: testing a Google Gemini connection showed only "AI provider
returned an invalid response".

**Cause.** `ensure_success` mapped every HTTP status except 401/403/429 and
408/502/503/504 to `InvalidResponse` without reading the body. Gemini's
OpenAI-compatible endpoint answers a bad or missing API key with **HTTP 400**,
not 401, and wraps the error in a JSON array.
- Checked with an unauthenticated request and an obviously fake key: no owner
  data and no real key were sent. Results: `/models` gives 400 "Please pass a
  valid API key", and `/chat/completions` gives 400 with an array body.
- A wrong model gives 404, which was hidden the same way.
- An empty `content` (e.g. Gemini 2.5 `finish_reason: length`) was also
  reported as an invalid response.

**Fix in `adapters/ai`:**
- The error body is now read (bounded to 64 KiB) and classified. A 400 that
  mentions the API key or the authorization header maps to `Unauthorized`.
- Other rejections map to a new `Rejected { status, reason }` error. The
  provider's message is sanitized: control characters are removed,
  key-like tokens are redacted, and it is capped at 200 characters.
- A completion with no text reports its finish reason.
- `Rejected` falls back to the next connection, like `InvalidResponse` did.
- Tests:
  - `gemini_style_failures_map_to_specific_errors`
  - `provider_reasons_are_sanitized_redacted_and_capped`
  - `empty_completion_reports_the_finish_reason`

**Checks:**

| Command | Result |
|---|---|
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo test --workspace --locked --quiet` | 178 passed, 2 ignored |
| `scripts/check-no-secrets.sh` | exit 0 |
| Startup smoke test (isolated `dbus-run-session`, `timeout 60`) | exit 124 (alive), no panic |

**Follow-up (same day).** With the real reason now visible, the owner saw:
`HTTP 400: GenerateContentRequest.model: unexpected model name format`. The
key was accepted; the model value was not a model ID.
- Whitespace inside a model ID is now rejected in two places: on save
  (`normalize_input`) and in `AiProviderConfig::validate`, before any
  request. The message points to "Load models".
- Test: `model_display_names_with_spaces_are_rejected_before_any_request`.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0.
- `cargo test --workspace --locked --quiet`: 179 passed, 2 ignored.
- Validation-only change (no init, lifecycle or IPC wiring), so no new
  startup smoke test was run.

**Follow-up 2.** With a valid model ID, Gemini returned `HTTP 404: This
model models/gemini-2.5-flash is no longer available to new users`, and
recommended `gemini-3.5-flash-lite`.
- The Gemini preset now suggests `gemini-3.5-flash-lite`.
- The provider-reason cap was raised from 200 to 320 characters, because
  Gemini's recommendation was cut off.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0.
- `cargo test --workspace --locked --quiet`: 179 passed, 2 ignored.

## Window fits small screens; transparent app icon (2026-12-12)

Owner report: on a 1280x720 screen the UI was taller than the screen and
showed a scrollbar on the right. The tray and dock icon showed a dark square.

- Cause: the configured window is 1100x760. GNOME's usable area on that
  screen is 1280x693, and the title bar adds about 37px. The window-state
  plugin can also restore an oversized size.
- Fix: at startup, `fit_window_to_work_area` shrinks the main window to the
  monitor's work area and centers it.
  - On Wayland the work area equals the full monitor (panels are not
    reported) and `outer_size` is 0 during setup. In that case it reserves
    48px for panels and 40px for the title bar.
  - If no monitor is known yet, it falls back to the primary monitor.
  - Test: `window_is_shrunk_to_fit_a_small_screen_work_area`.
- Verified on a real start (isolated profile, debug resize log): 1100x760 was
  fitted to 1100x632, then GNOME maximized it to 1280x693, the work area.
- At 1280x656 content size (headless Chrome, stubbed IPC, every page), the
  document no longer overflows (656/656). Only page bodies and the chat panes
  scroll internally.
- Icon: `public/icon.svg` no longer draws a background square, and the
  bubble is enlarged.
  - Regenerated with `bunx tauri icon public/icon.svg -o src-tauri/icons`.
    PNG corners are now alpha 0. `public/favicon.ico` was regenerated too.
  - The Linux desktop entry installs the new icon on the next start. GNOME
    may need the icon cache refreshed or a re-login.
- Noted, not caused by this change: two `Gtk-CRITICAL
  gtk_widget_get_scale_factor` lines appear right after setup with or without
  the fit, likely from tray creation.
- In an isolated `dbus-run-session`, setup starts only after a ~25s
  `org.freedesktop.portal.Desktop` activation timeout. Smoke tests there must
  run longer than 30s.

| Command | Result |
|---|---|
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo test --workspace --locked --quiet` | 175 passed, 2 ignored |
| `cargo test -p wall-e-desktop --locked` | 50 passed |
| `bun run build`, `scripts/check-no-secrets.sh` | exit 0 |
| Startup smoke test: `dbus-run-session`, sign-in gate off, scratch `XDG_*`, `timeout 60 target/debug/wall-e-desktop` | exit 124 (alive), no panic; installed icon is transparent |

## Telegram media display: metadata slice (2026-12-11)

This is a scope change. The MVP excluded media. See ADR-0025, which is
proposed.

**Implemented:**
- The adapter maps photo, voice, audio, video, video-note, GIF, sticker and
  document messages to typed, bounded `TelegramMedia` metadata: file ID, size,
  dimensions, duration, MIME type, audio title and performer, TDLib inline
  minithumbnail, decoded 5-bit waveform, and `has_caption`.
- Malformed media degrades to a labeled placeholder. It never fails a message
  or its history page.
- The IPC payload gains `media`, which never contains a local path.
- Chats renders:
  - a blurred, aspect-correct photo preview from the minithumbnail (a `data:`
    URL; no CSP change)
  - a compact voice/audio player with the TDLib waveform, duration and size;
    play is disabled
  - labeled placeholders for video, stickers and the other out-of-scope kinds

**Not implemented (owner decision pending):** `downloadFile`, full-size photos
and audio playback.
- TDLib writes downloaded files **unencrypted** to `files_directory`; its
  database key does not cover them. ADR-0025 lists the options and recommends
  copying into SQLCipher and deleting TDLib's copy.
- The storage migration for media metadata is held for the same decision,
  because the schema depends on it.
- A live download test needs explicit owner approval.

TDLib schema facts were verified against `.native/tdlib-src` `td_api.tl` at
`d18edaa`. The UI was checked in headless Chrome against Vite with a stubbed
IPC and synthetic media (generated gradient JPEG thumbnail, synthetic waveform);
no console errors.

**Checks:**

| Command | Result |
|---|---|
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo clippy -p wall-e-adapter-telegram --features native-tdlib --all-targets --locked -- -D warnings` | exit 0 |
| `cargo test --workspace --locked --quiet` | 127 passed, 2 ignored |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | 46 passed, 1 ignored |
| `cargo test -p wall-e-desktop --locked` | 24 passed |
| `bun run lint` / `typecheck` / `build` | exit 0 |
| `bun run test` | 70 passed |
| `scripts/check-no-secrets.sh`, `git diff --check` | exit 0 |

**Startup smoke test** (the IPC payload changed):
- Command: `dbus-run-session -- env WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0` with
  empty API variables and scratch `XDG_*` directories, then
  `timeout 45 target/debug/wall-e-desktop`.
- Result: exit 124 (alive at timeout), no panic.
- Protected storage failed closed (no Secret Service in the isolated D-Bus
  session), as before.

## Telegram message delivery fix (2026-12-10)

Symptom (owner report): accounts and chats listed, but chat history never
loaded, sent messages did not appear, and incoming messages never showed.

Root cause: nothing in the desktop app drained TDLib `updateNewMessage`,
contrary to ADR-0024. After 32 new messages on the account (any chat,
including the owner's own sends), `push_update` failed whichever request
read the 33rd. That request's response was left unread, so the next request
failed on the correlation mismatch. Every history load and send then
failed, all reported with the misleading text "Telegram returned an invalid
authorization response". Separately, `MessageBody` rejected `\n`, so any
multi-line message failed its whole history page.

| Commit | Change |
|---|---|
| `0e483fe` | A full queue evicts the oldest message update instead of failing; responses to abandoned requests are skipped as stale; `poll_updates` holds the request lock, drains only message updates, and skips unparseable messages |
| `2e521e0` | `MessageBody` accepts `\n`, `\r` and `\t` and still rejects other control characters; incoming Telegram text replaces any other control character with U+FFFD; bubbles preserve line breaks |
| `c4f5f71` | Transport errors shared with chat commands carry `TELEGRAM_*` codes and no longer say "authorization" |
| `875e850` | The lifecycle's 250 ms tick drains message updates for Ready accounts. A desktop consumer persists them through the history path and emits `telegram:messages`. ChatsPage merges them, keeps a 10 s history poll as fallback, and shows messages oldest-first |
| `6288c42` | Sent messages show at once as "Sending…" until Telegram's echo replaces them; failed sends show "Not sent"; the list sticks to the newest message |

Boundary (owner reviewed): the native transport is still not registered with
the runtime `ConnectionManager` or `Supervisor`. Incoming messages go to
protected storage and the UI only, never automation, AI or an outbound path.
`incoming_telegram_messages_stay_out_of_automation_and_outbound_paths`
guards this. AGENTS.md's "the live transport remains unregistered and has no
live authentication" sentence predates the owner-approved debug sign-in; the
"no live authentication" half is out of date. That wording is left for the
owner to update.

| Check | Result |
|---|---|
| `cargo fmt --all --check` | PASS — exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS — exit 0 |
| `cargo test --workspace --locked --quiet` | PASS — 121 passed, 2 environment-dependent tests ignored |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS — 41 passed; 1 source-built TDLib test ignored |
| Mutation check | Restoring the old error-on-full `push_update` fails `full_queue_evicts_oldest_message_update_instead_of_failing` |
| `bun run lint` / `typecheck` / `build` | PASS — exit 0 |
| `bun run test` | PASS — 63 passed |
| `scripts/check-no-secrets.sh`, `git diff --check` | PASS — exit 0 |
| UI check | PASS — headless Chrome with a synthetic IPC stub that records listeners and fires `telegram:messages`. A live message appears in the open chat and another chat's is ignored. "Sending…" is replaced by the echo; a failed send shows "Not sent" and the error banner. The list stays at the bottom, and stays put after scrolling up |
| Startup smoke (owner instance) | PASS at process level — the owner's `tauri dev` rebuilt on the fix-1 source and its desktop process (started 22:11:26, after the last Rust edit at 22:09:53) stayed running |
| Startup smoke (isolated, by agent) | PASS at process level — same binary in a fresh D-Bus session with scratch XDG dirs, gate closed and API values blanked. Running at the 45 s timeout (exit 124), no panic; protected storage failed closed (no Secret Service), so the drain path did not execute in this run |
| Live verification | PENDING — owner to open a chat with history, send a message and receive one in the live session |

## Collapsible workspace sidebar (2026-12-10)

Presentation-only: navigation logic, routes and IPC are unchanged.

- A chevron toggle on the sidebar edge collapses the sidebar to a 64px
  icon-only rail. The active item keeps its accent fill. Each icon shows its
  label in a hover/focus tooltip and keeps it as its accessible name.
- Width and padding animate over 180ms; labels fade without reflowing.
  Reduced motion disables the animation. Below 820px the existing compact
  layout applies and the toggle is hidden.
- The preference persists in WebView `localStorage` (`walle-sidebar-collapsed`)
  next to the theme preference. Unavailable storage falls back to expanded.

| Check | Result |
|---|---|
| `bun run lint` / `typecheck` / `build` | PASS — exit 0 |
| `bun run test` | PASS — 53 passed (4 new preference tests) |
| `scripts/check-no-secrets.sh`, `git diff --check` | PASS — exit 0 |
| Visual check | PASS — headless Chrome with a synthetic IPC stub. Collapsed rail measured at 64px and expanded at 250px. Width 108px at 90ms confirms the animation. Icons are centred within 1px. A Tasks hover tooltip renders. The preference survives a reload. |
| Desktop startup smoke test | NOT RUN — no initialization, lifecycle, IPC or background-runtime code changed |

## Chats screen structure and token refinement (2026-12-10)

Presentation-only pass on top of `a9377ef`: no Tauri command, IPC payload,
storage or runtime code changed.

- `@theme` tokens now match the owner-supplied set exactly (background,
  chrome, surface, avatar, border/hairline, three text levels, accent and its
  translucent fills/borders, status colours, Inter/JetBrains Mono stacks).
  Font weights are normalized to 400/500/600/700.
- Chats screen: the page heading has been removed, and the explanatory text
  now appears as the header info button's tooltip. The screen has a 56px
  breadcrumb top bar, a 34px account avatar strip with a dashed "+", a
  340px chat-list column with search and status-bar rows, and a conversation
  pane with a 56px header and incoming/manual/AI bubble variants. It also has
  an AI-suggestion panel and a composer.
- The AI-sent bubble always renders the "WALL-E AI" disclosure label.
- Data gaps: the IPC does not expose these fields, and no wiring was added
  to provide them. Every row shows automation "off", because policy is
  default-deny and the per-chat state is not exposed. The kind label stands in
  for the last-message preview and the unread count for the timestamp.
  Outgoing messages render as manual, because authorship is not exposed. The
  AI suggestion panel and "Suggest AI reply" are inert, because AI is disabled
  for Telegram data.
- Inter and JetBrains Mono are not bundled (CSP `default-src 'self'`; adding
  `@fontsource` packages is a pending dependency decision), so system fallbacks
  render.

| Check | Result |
|---|---|
| `bun run lint` | PASS — exit 0 |
| `bun run typecheck` | PASS — exit 0 |
| `bun run test` | PASS — 49 passed |
| `bun run build` | PASS — exit 0 |
| `scripts/check-no-secrets.sh` | PASS — exit 0 |
| `git diff --check` | PASS — exit 0 |
| Visual check | PASS — headless Chrome against the Vite dev server with a synthetic in-page IPC stub (no backend, no Telegram); dark and light themes at 1440×900 and 1024×760; AI bubble and suggestion panel checked via injected replica markup |
| Desktop startup smoke test | NOT RUN — no initialization, lifecycle, IPC or background-runtime code changed |

## Telegram initialization queue-overflow fix (2026-12-10)

Owner live attempt failed at the phone step with "TDLib parameters are
required" and `TELEGRAM_CLIENT_NOT_REGISTERED`.

Root cause, reproduced offline against the source-built TDLib with synthetic
API values inside a network namespace with no interfaces (`unshare -rn`):
`setTdlibParameters` was sent, but every TDLib update (options, users, chats,
reactions…) was pushed onto the 32-slot per-session queue although only
`updateAuthorizationState` and `updateNewMessage` are ever read. TDLib's
startup burst filled the queue before the `ok` response; the next push failed
with `NativeProtocol`, so initialization stopped at `WaitTdlibParameters`.

| Probe (real TDLib, no network) | Result |
|---|---|
| queue 32, before fix | `initialize` → `Err(NativeProtocol)` after ~46 ms; last stage `authorization_state_received` (`WaitTdlibParameters`) |
| queue 4096, before fix | `initialize` → `Ok(WaitPhoneNumber)` |
| queue 32, after fix | `initialize` → `Ok(WaitPhoneNumber)` after ~68 ms |

Fix: `TdSession::push_update` queues only consumed update kinds. Regression
test `startup_update_burst_does_not_fill_the_session_queue` (fails without
the fix). The temporary probe was removed.

Known follow-ups (not changed here):
- RESOLVED in `0e483fe`/`875e850` (see "Telegram message delivery fix"):
  `updateNewMessage` overflowing the 32-slot queue failed the in-flight
  request with `NativeProtocol`.
- A failed `initialize` leaves its TDLib session registered; a retry reuses
  it and repeats `setTdlibParameters` on an already-parameterized client.
  Until disposed-on-failure is implemented, restart WALL-E after an
  initialization failure.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check`, `cargo check --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS (exit 0 each) |
| `cargo test --workspace --locked` | PASS (exit 0) — 114 passed, 0 failed, 2 ignored |
| `cargo clippy`/`cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS (exit 0) — 38 passed, 1 ignored |
| `bun run lint`, `typecheck`, `build`; `bun run test` (7 tests) | PASS (exit 0 each) |
| `bash scripts/check-no-secrets.sh`, `git diff --check` | PASS (exit 0) |
| Startup smoke by agent | NOT RUN — the owner's `tauri dev` instance was running (single-instance); it rebuilt and restarted on the fixed source at 20:39:33 and stayed alive |
| Live phone / QR sign-in | PENDING — owner re-run |

## Telegram sign-in offline coverage (2026-12-10)

Synthetic, network-free tests for both sign-in methods. TDLib remains the only
runtime (ADR-0023); no live sign-in was performed.

- Mock transport now behaves like TDLib where it matters: optional expected
  code (wrong code → `TdlibErrorResponse`, state stays at code entry),
  optional two-step password (wrong password likewise), registration-required
  accounts move to `WaitRegistration`, QR confirmation via the other device,
  and `list_chats` before sign-in returns `AuthRequired` (TDLib 401). Defaults
  are unchanged.
- Adapter tests: phone → code → 2FA → signed in → chats; phone → code without
  2FA; wrong code and wrong password do not advance; registration state is
  never completed or treated as signed in; a source guard fails if the native
  boundary ever sends `registerUser` (verified by mutation); QR → confirm →
  signed in → chats.
- Native test: `parse_chat` maps private/secret/basic group/supergroup/
  channel/unknown, numeric and string IDs, unread counts, and rejects
  malformed chats.
- Desktop test: after phone and QR sign-in on two accounts, chats map to the
  IPC chat shape and to account-scoped stored `Chat` rows
  (`telegram:<account>:<remote>`), account state becomes `connected` and
  `credential_ref` is set.
- Live verification is owner-run: see
  [TELEGRAM_LIVE_SIGNIN_CHECKLIST.md](TELEGRAM_LIVE_SIGNIN_CHECKLIST.md).
  Results: PENDING.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS (exit 0) |
| `cargo check --workspace --locked` | PASS (exit 0) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS (exit 0) |
| `cargo test --workspace --locked` | PASS (exit 0) — 113 passed, 0 failed, 2 ignored |
| `cargo clippy -p wall-e-adapter-telegram --features native-tdlib --all-targets --locked -- -D warnings` | PASS (exit 0) |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS (exit 0) — 37 passed, 1 ignored |
| `bun install --frozen-lockfile`, `bun run lint`, `bun run typecheck`, `bun run build` | PASS (exit 0 each) |
| `bun run test` | PASS (exit 0) — 7 tests |
| `bash scripts/check-no-secrets.sh`, `git diff --check` | PASS (exit 0) |
| Linux `bun run tauri dev` startup smoke (150 s bound, gate closed, API values blanked) | PASS at process level — running at timeout (exit 124), no panic, no connection activity, processes cleaned up |
| Live phone / QR sign-in | NOT RUN — owner-run per checklist |

## Authentication lifecycle pre-commit review (2026-12-10)

Owner-directed cleanup and verification before committing the lifecycle work:

- A local grammers prototype under `learning/` held a live session file. The
  owner terminated the session in Telegram (Settings → Devices); the file was
  then deleted. `learning/` is now git-ignored and is not part of WALL-E
  (ADR-0023 keeps TDLib as the only runtime).
- `WALLE_ENABLE_TELEGRAM_AUTHORIZATION` was removed from the local root `.env`,
  so the debug authorization gate needs an explicit per-launch process
  variable; the `.env` file can no longer open it.
- `format_enum` now persists serde `snake_case` values. Audit of all 11
  persisted enums: only `AccountState::AuthRequired` and
  `AutomationMode::BoundedAuto` are multi-word; both keep legacy aliases.
  New storage tests load rows written with the legacy spellings
  (`authrequired`, `boundedauto`); both fail when the alias is removed.

Known limitations of ADR-0021 debug `.env` loading (accepted, not blocking):

- Debug binaries embed the absolute `CARGO_MANIFEST_DIR` path used to locate
  `.env`, exposing the build machine's username and directory layout, and load
  any `.env` found at that path on another machine. `tauri build --debug`
  (used in CI) produces such binaries; they must not be distributed.
- The loader is compiled only under `debug_assertions`. Enabling
  `debug-assertions` in a release profile or via `RUSTFLAGS` would silently
  re-enable it. No profile or `.cargo` config currently does so.
- The `.env` file is never bundled or embedded; values are read at runtime only.

Verification on this tree:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS (exit 0) |
| `cargo check --workspace --locked` | PASS (exit 0) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS (exit 0) |
| `cargo test --workspace --locked` | PASS (exit 0) — 105 passed, 0 failed, 2 ignored |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS (exit 0) — 30 passed, 1 ignored |
| `bun install --frozen-lockfile`, `bun run lint`, `bun run typecheck`, `bun run build` | PASS (exit 0 each) |
| `bun run test` | PASS (exit 0) — 7 tests in 3 files |
| `bash scripts/check-no-secrets.sh`, `git diff --check` | PASS (exit 0) |
| Linux `bun run tauri dev` startup smoke (150 s bound; gate forced closed, API values blanked) | PASS at process level — still running at timeout (exit 124), TDLib client created locally without parameters, no panic, no connection activity in log, all processes cleaned up |
| GUI click-level verification | NOT RUN — no GUI automation available |

## Telegram credential security incident

Commit `14fbc77` contained real Telegram application credentials in the tracked
`.env.example`. The working tree is now sanitized in `94b7cc0`; `.env` remains
untracked and ignored. A non-disclosing guard is enforced locally and in CI.
The credentials still exist in local Git history, so rotation and history
cleanup remain pending explicit owner approval. No remote push has occurred.

See [the incident report](TELEGRAM_CREDENTIAL_INCIDENT.md) for the scan results,
official management links, and the safe cleanup procedure.

## Historical application-level Telegram API configuration

The earlier implementation loaded `TG_API_ID` and `TG_API_HASH` from an
untracked repository-root `.env` file. That mode has been removed. The current
desktop process uses the build-time application-owned provider documented in
[ADR-0021](adr/0021-telegram-application-configuration.md), reports
`configuration_unavailable` when it is not provisioned, and keeps the default
authorization gate closed.

The historical `.env.example` template is no longer part of the current tree.
The credential incident remains reachable in local Git history and is tracked
in [the incident report](TELEGRAM_CREDENTIAL_INCIDENT.md); rotation and any
history cleanup still require owner action.

See [ADR-0021](adr/0021-telegram-application-configuration.md) for the
boundary and account-session isolation decision.

Verification for this change:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — synthetic configuration tests; native/Secret-Service tests intentionally ignored |
| `bun run lint`, `bun run typecheck`, `bun run test`, `bun run build` | PASS — 5 frontend tests |
| `bun run tauri build --debug` | PASS |
| Linux `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1 bun run tauri dev` | Process startup PASS — local `.env` path loaded by Rust; TDLib initialized; bounded shutdown, no panic |
| Linux GUI click verification | INCOMPLETE — `wmctrl` and `xdotool` unavailable |

Additional native checks executed separately with synthetic/disposable data:

- Linux Secret Service encrypted-storage test: PASS.
- Source-built TDLib readiness test without authentication: PASS.

## Telegram authorization readiness follow-up

The remaining `Authorization is disabled` state is an expected default-deny
result when the debug process was started without
`WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1`. The page now distinguishes unavailable
runtime status from a known disabled gate, and Developer Tools exposes the
authorization-gate state alongside protected storage, credential-vault and
native TDLib readiness.

The phone method now performs the same account-scoped initialization as QR
before submitting a phone number. The existing synthetic TDLib fixtures cover
phone/code/password, QR refresh, cancellation and logout transitions. Missing
or invalid application configuration now produces an actionable `.env` error
without exposing a secret.

Verification for this follow-up:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo test -p wall-e-desktop --locked` | PASS — 10 tests |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — native/Secret-Service tests intentionally ignored |
| `bun run lint`, `bun run typecheck`, `bun run test` | PASS — 5 frontend tests |
| `bun run build` | PASS |
| Linux `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1 bun run tauri dev` | Process startup PASS — Vite and WALL-E launched without panic; bounded shutdown completed |
| Linux GUI click verification | INCOMPLETE — `wmctrl` and `xdotool` are unavailable in this environment |

The owner-approved live procedure is documented in
[`docs/TELEGRAM_AUTHORIZATION.md`](TELEGRAM_AUTHORIZATION.md). It remains
unexecuted: no real account, credentials, QR token or personal messages were
used.

## Telegram authorization runtime and UX fix

Root cause: the readiness probe was successful, but the live authorization
gate was not enabled. `authorization_enabled` requires a debug build plus
`WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1`; TDLib `getOption(version)` readiness
does not authorize an account or open the live gate. The UI now receives
separate typed `authorization_ready` and `authorization_blocked_reason` values
covering the gate, protected storage, credential vault, verified native client
and managed runtime state.

The authorization page polls only when the backend reports readiness. QR and
phone controls remain disabled with an explicit explanation until the backend
is ready, and API ID/hash setup is required before starting an account session.
TDLib internal verbosity is set to fatal-only through the native execute
boundary before normal requests. WALL-E does not log authentication secrets,
QR links or session credentials.

Verification:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — workspace tests; environment/native tests intentionally ignored |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS — 21 tests; 1 real-TDLib test intentionally ignored |
| `bun run lint`, `bun run typecheck`, `bun run test`, `bun run build` | PASS — 5 frontend tests |
| Linux `bun run tauri dev` | STARTUP PASS — Vite and Tauri reached the desktop process without panic; no observable window for click-level verification |

Live authentication remains disabled and no account credentials, messages or
real authorization token were used. An eligible, separately approved live
test still requires the owner to set the debug gate explicitly and confirm
API configuration, Secret Service/vault availability and protected storage.

## Telegram debug-flow diagnosis

The “Authorization is unavailable” page was not caused by missing React or
Tauri handlers. The QR and phone method controls already invoke the shared
authorization start path; the Rust gate correctly returned unavailable because
the launch did not set `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1`. The disposable
TDLib readiness probe is intentionally separate from the managed account login
gate.

The local root `.env` is ignored and contains `TG_API_ID`/`TG_API_HASH` names,
while the current build-time application configuration expects
`WALLE_TELEGRAM_API_ID`/`WALLE_TELEGRAM_API_HASH`. Rust does not automatically
load that file. The documented debug command maps values only in the process
environment and requires freshly rotated application credentials; no credential
value is committed, returned through IPC, or logged.

The frontend now shows the exact backend blocking reason when either method is
selected while unavailable, maps QR and phone controls to distinct start
actions, and renders sanitized IPC failures. It still renders QR data only
after TDLib returns a validated link and only treats `authorizationStateReady`
as success.

Current debug-flow status: `PARTIALLY_READY`. Automated synthetic transitions,
default-deny tests, secret guard, frontend checks and process-level Linux
startup passed. No live login or personal-message access was performed. A
manual owner-approved GUI login remains required; GUI click automation is not
available in this environment.

## Telegram authorization gate propagation audit

The Rust gate reads `WALLE_ENABLE_TELEGRAM_AUTHORIZATION` at runtime with
`std::env::var` whenever status or authorization commands are evaluated. It is
not a compile-time `option_env!` value and is not loaded from `.env` by Tauri.
The API ID/hash remain separate build-time `option_env!` values named
`WALLE_TELEGRAM_API_ID` and `WALLE_TELEGRAM_API_HASH`.

The running stale development tree was identified as:

- PID 64061: `bun run tauri dev` root;
- PID 64063: Tauri CLI child;
- PID 64179: `wall-e-desktop` backend;
- associated Vite child on port 1420.

The backend process had none of the gate or application configuration variable
names in its environment, so its closed-gate response was correct. The tree
was handled only through a graceful WALL-E-specific restart attempt; no
unrelated process was terminated. A fresh launch must be performed from the
same shell that exports the mapped variables, before opening the UI.

The status IPC now reports only `debug_build`,
`authorization_opt_in_present`, `authorization_enabled`, and the existing
sanitized prerequisite states. The Developer Tools page presents these as
debug/release, present/absent, open/closed, and available/unavailable. No
credential value is serialized or logged.

The duplicate blocker message came from the frontend showing the gate notice
and then repeating the same locally selected blocker in the authorization
status paragraph. The status paragraph is now omitted while the gate is
closed, leaving one actionable error without hiding distinct operation errors.

Latest verification:

| Check | Result |
|---|---|
| Rust format/check/clippy | PASS |
| `cargo test -p wall-e-desktop --locked` | PASS — 14 tests |
| Frontend lint/typecheck/tests/build | PASS — 7 tests |
| `bash scripts/check-no-secrets.sh` | PASS |
| Environment gate matrix | PASS — absent/`0`/release rejected; debug `1` accepted; diagnostics expose booleans only |
| Linux Tauri debug startup with explicit mapped environment | PASS at process level — isolated `wall-e-desktop` process inherited the three `WALLE_*` names, initialized TDLib, and was stopped before any login; no interactive GUI or live authorization performed |

## Telegram account-loading storage failure

Exact failing operation: `start_telegram_authorization` called
`ensure_telegram_account`, whose `load_account(account_id)` returned
`PortError::Internal` while converting a persisted account row. The root cause
was the storage helper serializing `AccountState::AuthRequired` as
`authrequired` from its Rust debug name, while the reader expected
`auth_required`. This happened before TDLib `getMe`; it was not a TDLib, vault,
session-key or network error.

The fix uses Serde serialization for all persisted enum values and accepts the
legacy multiword spellings during reads. Existing database and TDLib session
files were not deleted, recreated, migrated destructively or re-keyed. The
actual Linux data directory was inspected read-only: the protected database,
WAL/SHM files and account-scoped TDLib files exist with the owner account. A
standard `sqlite3` CLI is unavailable in the environment, and the encrypted
database was not opened with an untrusted/plaintext fallback; no integrity
claim beyond application-level repository tests is made. Available free disk
was approximately 4.8 GB (96% used), recorded as an operational warning rather
than evidence for this failure.

Account persistence errors now report safe categories such as
`TELEGRAM_ACCOUNT_PERSISTENCE_FAILED`, a stage, and a random diagnostic ID.
The frontend also surfaces sanitized `getMe` failures and does not silently
claim account information was loaded.

Verification:

| Check | Result |
|---|---|
| Storage account `AuthRequired` round-trip regression | PASS |
| Desktop storage error category/redaction regression | PASS — 15 desktop tests |
| Existing encrypted database/session data | PRESERVED — no writes or destructive operations performed |
| Live Telegram account retest | NOT RUN — requires owner-controlled interactive retest |

## Telegram native authorization UX

The current branch adds a dedicated Telegram authorization workspace rather
than placing technical setup in the normal account page. QR authorization is
the preferred presentation with an explicitly non-scannable development
placeholder; phone authorization provides country selection and the existing
TDLib phone/code/password path. Confirmation, additional verification,
loading, cancellation, error, unsupported and backend-confirmed ready states
are rendered from the typed authorization status. API ID/hash setup remains in
Developer Tools, in memory only, and live authorization remains default-deny.

The UI change does not add QR IPC or generate live tokens. A future backend
change must expose the TDLib QR link through the existing authorization
boundary before a real QR can be displayed. No live account, credential,
personal message or external provider was used.

Verification for this change:

| Check | Result |
|---|---|
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 3 files, 5 tests |
| `bun run build` | PASS |
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — workspace tests; 2 environment/native tests intentionally ignored |
| Linux desktop startup | BLOCKED — the current `bun run tauri dev` attempt hit the occupied Vite port 1420; no GUI pass is claimed |

The QR cancellation presentation regression was covered by a frontend
regression test. Native Windows/macOS verification and live authorization
remain outstanding.

## Telegram QR authorization completion

The existing Telegram boundary now carries an account-scoped authorization
snapshot with an optional validated TDLib QR link. Native TDLib requests QR
authorization with `requestQrCodeAuthentication`; status polling observes
TDLib's frequently refreshed `authorizationStateWaitOtherDeviceConfirmation`
link and clears it on expiration, cancellation, logout or another state. The
frontend generates QR pixels locally only for a backend-supplied link. Missing
links remain explicitly non-scannable synthetic previews.

Verification for this change:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS — 21 tests; 1 real-TDLib test intentionally ignored |
| `cargo test --workspace --locked --quiet` | PASS — workspace tests; environment/native tests intentionally ignored |
| `bun run lint`, `bun run typecheck`, `bun run test`, `bun run build` | PASS — 5 frontend tests |
| `bun run tauri dev` | STARTUP PASS — port conflict resolved, Vite and Tauri launched, desktop process remained alive without panic; no click-level GUI evidence available |

The prior stale project-local Vite listener on port 1420 was identified and
stopped by explicit PID after inspection. No live Telegram authentication,
personal messages or real QR token was used. See ADR
`docs/adr/0020-telegram-qr-authorization-contract.md`.

## Product UI/UX redesign

The `feat/product-ui-redesign` branch replaces the single diagnostic dashboard
with a persistent sidebar and dedicated Overview, Accounts, Chats, AI Models,
Tasks, Automation, Workflows, Activity, Settings and Developer Tools pages.
The redesign is presentation-only: existing typed Tauri commands, storage,
scheduler, Telegram authorization gates, vault boundaries and AI exclusion
rules are preserved. Lucide icons, semantic light/dark theme variables,
accessible focus states, explicit empty/error states and dark-mode select
styling are included.

Messenger cards reflect actual support boundaries. Telegram continues to report
real TDLib status and the default-deny authorization form; MAX retains its
vault-backed bot credential flow; WhatsApp, Instagram and Viber link to their
official documentation without creating unsupported connections. Synthetic
chat fixtures and native readiness diagnostics are isolated under Developer
Tools.

UI verification on this branch:

| Check | Result |
|---|---|
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 3 tests in 2 files |
| `bun run build` | PASS |
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked` | PASS — existing workspace suite; 2 environment/native tests intentionally ignored |
| `bun run tauri build --debug` | INCOMPLETE — frontend build passed; observation window ended during the unchanged Rust desktop compile |
| Linux GUI startup | BLOCKED — `bun run tauri dev` could not start because port 1420 was already in use; direct built binary exited 0 without observable GUI output |

No live messenger authentication, personal messages or external AI provider
requests were used. Click-level GUI verification and native Windows/macOS
verification remain owner/platform checks.

## AI provider MVP

The messenger-independent AI engine is implemented on
`feat/ai-provider-engine`. `adapters/ai` provides a common provider contract
with deterministic Mock, OpenAI-compatible and Ollama implementations. The
desktop stores provider keys only through the OS credential vault, requires an
explicit enable flag before connection tests or playground requests, bounds
HTTP requests with timeouts and cancellation, and returns sanitized typed
errors. The standalone playground accepts only user-entered or synthetic text;
Telegram and other messenger data are not part of the AI request path.

The current implementation uses the documented OpenAI-compatible Chat
Completions shape and Ollama `/api/chat` plus `/api/tags` endpoints. No external
provider call has been made during automated verification.

AI provider verification on this branch:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked --all-features --offline` | PASS |
| `cargo clippy --workspace --all-targets --locked --all-features --offline -- -D warnings` | PASS |
| `cargo test --workspace --locked --all-features --offline` | PASS — 75 non-ignored tests; 2 environment/native tests intentionally ignored |
| `bun run lint`, `bun run typecheck`, `bun run test`, `bun run build` | PASS — 2 frontend tests |
| `CARGO_BUILD_JOBS=2 bun run tauri build --debug` | PASS |
| Real Linux `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1 bun run tauri dev` | PASS — process remained alive, TDLib 1.8.71 initialized, clean Ctrl-C shutdown |

No external AI provider request was made. The real desktop smoke test verified
process startup and native TDLib readiness; provider interaction remains an
explicit user action in the desktop UI.

## Task Scheduler MVP

The scheduler persists standalone task definitions and execution history in
the protected SQLite database. It supports one-time, interval, daily and
weekly schedules, enable/disable/cancel/delete/edit operations, run-now, safe
restart recovery, duplicate claim prevention and missed-occurrence skipping.
Actions are limited to desktop notifications, explicitly configured standalone
AI prompts and the existing authorized synthetic messenger state. Telegram and
other private messenger data are not passed to AI. The scheduler runs inside
the existing background runtime and rechecks the lifecycle pause/emergency-stop
gate before every action.

The architecture and UTC/timezone behavior are documented in
`docs/adr/0019-task-scheduler.md`. No separate daemon, hosted queue, live
messenger action or external AI call was added.

Task Scheduler verification on this branch:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked --all-features --offline` | PASS |
| `cargo clippy --workspace --all-targets --locked --all-features --offline -- -D warnings` | PASS |
| `cargo test --workspace --locked --all-features --offline` | PASS — 81 non-ignored tests; 2 native/environment tests intentionally ignored |
| `bun run lint`, `bun run typecheck`, `bun run test`, `bun run build` | PASS — 2 frontend tests |
| `CARGO_BUILD_JOBS=2 bun run tauri build --debug` | PASS — `target/debug/wall-e-desktop` |
| Real Linux `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1 bun run tauri dev` | PASS for process startup — Vite and Tauri launched, TDLib 1.8.71 initialized, process remained alive without panic; stopped with SIGINT |

The first full test attempt was blocked by the repository-local `target/`
directory consuming 16 GiB. Only Cargo build artifacts were removed with
`cargo clean`; the full test command then completed successfully. Native
Windows/macOS tests and live integrations remain unclaimed.

## Telegram MVP acceptance review

Owner GUI evidence identified stale synthetic chats remaining visible after the
selected account left the authorized state. The Rust synthetic boundary now
denies chat/message reads for unauthorized accounts, and the React workspace
clears stale chat selection and messages when account authorization changes.
The authorization gate remains debug-only and default-deny; unsupported TDLib
states remain sanitized and fail closed.

Latest verification after the fix:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked --all-features --offline` | PASS |
| `cargo clippy --workspace --all-targets --locked --all-features --offline -- -D warnings` | PASS |
| `cargo test --workspace --locked --all-features --offline` | PASS — 72 non-ignored tests; 2 environment/native tests intentionally ignored |
| `bun run lint`, `bun run typecheck`, `bun run test`, `bun run build` | PASS — 2 frontend tests |
| `bun run tauri build --debug` | PASS |
| Real Linux `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1 bun run tauri dev` | PASS — process stayed alive, TDLib 1.8.71 readiness observed, clean shutdown |

No live Telegram authentication, credentials, personal messages or AI
processing were used. Direct GUI interaction remains owner/manual evidence;
native Windows/macOS verification is not claimed.

## Completed

Phase -1 and Phase 0 are preserved. Phase 1 provides typed domain identifiers,
repository ports, SQLx SQLite migrations, default-deny policy enforcement,
account/chat/recipient isolation, transactional event persistence, idempotent
outbox operations and synthetic tests.

Phase 2 provides adapter contracts, stable platform identifiers for Telegram,
WhatsApp, Instagram, Viber, MAX and Mock, capability and connection state,
bounded async supervision, cancellation, normalized inbound processing,
authorized outbox-backed outbound processing and a synthetic Mock adapter. The
Phase 2 review covered `8421271`, the SRP split in `882bf97` and the final
review commit `c3a2c5f`; no critical or high-severity issues remained, and
Phase 2 was fast-forwarded into local `main`.

Phase 3 provides a Rust-owned Always Active desktop lifecycle: lifecycle state
machine, managed background task, cancellation and join, opt-in autostart,
single-instance registration, tray controls, close-to-tray, window restoration
plugin wiring, status notifications, persistent non-secret runtime state,
pause/resume, emergency stop and typed Tauri commands. The runtime remains
Mock-only with no real accounts, live adapters, external AI or automatic sends.

Final review found no critical or high-severity issues. Regression fixes in
`0b2ee35` prevent autostart/settings desynchronization, project live background
health into status, and centralize typed frontend runtime commands.

Phase 4 adds a core `CredentialStore` port, redacted and zeroizing secret
values, native OS-vault storage through `keyring`, and an unavailable-store
mock. MAX is implemented as a restricted bot adapter with `/me`, authorized
text send, typed rate/network/auth errors, development-only update polling,
synthetic update normalization and explicit `RemoteTarget` binding. The
desktop exposes a minimal write-only MAX credential setup and connection-test
surface; token values never return through IPC or frontend state.

Phase 4 finalization reviewed the complete Phase 4 diff and the runtime startup
incident fix. No critical or high-severity issues remained, so the branch was
fast-forwarded into local `main` at `8dd676f`. The owner-reported Linux GUI
checklist is retained as manual evidence, not automated test evidence.

Telegram preparation selects official TDLib behind a WALL-E-owned transport
port. `adapters/telegram` now provides typed authorization states, native-vault
credential-key derivation, normalized synthetic updates, explicit remote-target
sends, conservative error mapping and a deterministic mock transport. Native
TDLib FFI, live authentication, real personal messages and external AI remain
disabled. The desktop reports this state explicitly and does not expose fake
connect or disconnect success.

Native Telegram preparation adds an opt-in `native-tdlib` feature with a direct
FFI boundary for the official `td_json_client_*` API. The native module owns
library/client lifetimes, copies returned strings before the next native call,
correlates `@extra`, bounds update queues, creates account-scoped directories,
and exposes async shutdown. The desktop composition layer now owns a managed
transport task that waits for protected storage, verifies TDLib, and retains
the transport without authenticating. The pinned official TDLib source was
built on Linux x86_64 and the real `tdjson` ABI was verified through client
creation, `getOption(version)`, close and destruction without credentials.

## Runtime startup incident

The first real Linux `RUST_BACKTRACE=full bun run tauri dev` smoke test exposed
a critical startup panic: `tokio::spawn` was called from the synchronous Tauri
setup hook without a Tokio reactor. The exact root cause, introducing commits,
backtrace, fix and limitations are documented in
`docs/RUNTIME_STARTUP_INCIDENT.md`.

The fix injects Tauri's existing runtime handle into the Tauri-independent
background supervisor. It adds typed startup errors, readiness state and
outside-context, inside-context, cancellation, repeated-shutdown and desktop
supervisor-ownership tests. The post-fix process-launch smoke test reached the
desktop executable and remained alive without the panic. Automated GUI
interaction was unavailable because no native app surface was exposed. The
final run also emitted two GTK scale-factor critical warnings without
terminating. The owner separately completed the full Linux GUI checklist; the
results are recorded as manual evidence in `docs/PHASE_4_REPORT.md`, not as
automated test passes.

## Database schema

Phase 4 does not change the Phase 1 schema. Migration `0001_initial.sql`
defines accounts, chats, contacts, contact_identities, messages, consents,
chat_policies, providers, sync_cursors, inbound_events, tasks, task_runs,
outbox, notifications, ai_runs, audit_events and settings. Foreign keys are
enabled; file databases use WAL and a five-second busy timeout. Composite
constraints and repository checks preserve account/chat/recipient isolation.

## Runtime state and persistence

The Tauri process owns one `RuntimeService` and one `BackgroundRuntime`. The
background task uses a Tokio cancellation token and owned join handle; it is
never detached. Close-to-tray hides the window without stopping the process.
Explicit quit and OS exit requests cancel and join the task before exit.

Autostart is disabled by default and is enabled only through the Rust command
that configures the platform launcher. Autostart launches with `--autostart`
and hides the window. The single-instance plugin is registered before the other
desktop plugins and focuses the existing window on a second launch.

Only autostart, close-to-tray, notification preference and `automation_paused`
are persisted in the platform application-data directory. Writes use a
temporary file followed by atomic replacement. Missing or invalid settings
fall back to safe defaults; paused automation is restored paused. No secrets,
session credentials or message content are written by Phase 3.

The encrypted-storage implementation is now present on the owner-review
branch `feat/encrypted-storage`, but real personal messages and sensitive
account metadata remain blocked by ADR-0010 until cross-platform evidence and
owner review complete. MAX inbound production delivery remains disabled
because the official API requires a public HTTPS webhook; local development
polling is explicitly capability-gated.

## Verification evidence

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo test --workspace --locked` | PASS — 64 non-ignored Rust tests; native TDLib and Linux vault tests ignored by design |
| `cargo check --workspace --locked --all-features --offline` | PASS — feature-gated native boundary and desktop readiness compile |
| `cargo test --workspace --locked --all-features --offline` | PASS — 64 non-ignored tests; 2 ignored environment/native tests |
| `cargo clippy --workspace --all-targets --locked --all-features --offline -- -D warnings` | PASS |
| `bun install --frozen-lockfile` | PASS — no changes |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS — Linux debug executable with absolute target path |
| `RUST_BACKTRACE=full bun run tauri dev` | BLOCKED before launch by Vite `EPERM` binding 127.0.0.1:1420; no owning process was visible afterward |
| Temporary-port Linux Tauri launch (`--config`, port 1421) | BLOCKED — Vite also received `EPERM` binding 127.0.0.1:1421 |
| Pinned TDLib source build | PASS — commit `d18edaa2992e9caf2968d44b5fb8bec52ebd1e66`, version 1.8.71, Linux x86_64 |
| Real native TDLib FFI probe | PASS — 1 ignored integration test; version request, correlation, close and destruction verified |
| Final native probe baseline | PASS — repeated source-built TDLib probe at the native foundation baseline; no live authorization |
| Linux native credential-vault test | BLOCKED — Secret Service provider unavailable in the current user D-Bus session |
| Direct built desktop executable | BLOCKED — GTK initialization failed in this execution environment; no GUI interaction available |
| Native Windows/macOS desktop smoke tests | NOT RUN — requires native runners |
| `cargo audit`, `cargo deny`, Gitleaks, Trivy, OSV Scanner | NOT AVAILABLE — not installed |

The Linux Tauri build produced `.native/cargo-target/debug/wall-e-desktop`. The default-port
smoke attempt was blocked by Vite `EPERM` while binding 127.0.0.1:1420; the
temporary-port launch reached
the desktop executable and exited only when the bounded smoke-test timeout
terminated the dev process. No unavailable security scanner or native platform
test is represented as a pass.

## Architecture and security review

No critical or high-severity issues remain in the reviewed Phase 3 scope or in
the implemented Phase 4 code review. A Phase 4 regression check added explicit
outbox account/chat binding before adapter dispatch.
Dependency direction remains inward: core contracts are UI-independent,
runtime owns policy and lifecycle behavior, and Tauri owns composition and OS
integration. The frontend is presentation only and cannot authorize arbitrary
paths, recipients, secrets or commands.

The default-deny policy and Phase 1 account/chat/recipient isolation remain
unchanged. Phase 2 outbox behavior still avoids unsafe automatic retries for
ambiguous delivery. Phase 3 rechecks the lifecycle state at command boundaries.
Phase 4 keeps credential values in native OS stores, uses sanitized IPC
responses, never logs tokens, requires an explicit remote target, and maps
MAX errors without returning response bodies. Tauri capabilities contain only
the existing core set; the frontend does not receive shell, filesystem, HTTP
or credential plugin permissions. The OS-backed connection-test command is
user-invoked and is not run by default.

The official Tauri desktop plugins require Rust 1.94; the workspace MSRV was
updated from 1.85 to 1.94 and the installed Rust 1.99 toolchain was verified.

## Disk management

The earlier full-gate failure was caused by Cargo build artifacts exhausting
the workspace filesystem, not by application data. A scoped `cargo clean` was
used against this repository's manifest and removed 18.1 GiB of generated
artifacts. The native build then used an absolute `.native/cargo-target` path;
a relative target path accidentally created a nested generated target and was
removed after confirming it contained only build output. Safe cleanup is
`cargo clean --manifest-path /path/to/repository/Cargo.toml` from outside the
target directory, followed by the required gates. Do not
remove project files, user data, databases, credentials, or unrelated caches.

## Remaining blockers

- Native Windows and macOS lifecycle smoke tests remain outstanding.
- Linux tray, notification permissions and autostart behavior still need manual
  desktop-environment smoke coverage.
- Phase 4 task scheduling, durable run recovery and real notification flows are
  not implemented.
- MAX production inbound webhooks, chat discovery, message-to-local-chat
  materialization, media and personal-account access remain unsupported.
- Real personal message persistence is blocked until the selected encrypted
  SQLite implementation passes cross-platform review and ADR-0010 is closed.
- Native Windows/macOS/Linux credential-vault and desktop smoke tests remain
  outstanding; no native platform test is claimed as passing.
- Dependency/advisory scanners listed above are unavailable in this session.
- Linux x86_64 native TDLib source build and ABI smoke test are complete; Linux
  ARM64, Windows and macOS native builds remain unavailable.
- Cross-platform packaging, signing, loader-path review, encrypted-storage
  owner review and native vault evidence remain required before live
  authentication.

## Phase 4 readiness

Phase 4 final review passed and was fast-forwarded into local `main`.
Telegram integration preparation and native TDLib verification are active on
the current feature branch. Phase 5
remains explicitly blocked. The next roadmap decision must preserve the
native-vault, default-deny, pause/kill-switch, remote-target and
real-startup-smoke-test boundaries.

## MVP course correction: protected runtime and Telegram preparation

The current `feat/encrypted-storage` branch now integrates the protected
database into the Tauri application lifecycle. A managed task opens
`walle.db` through the native credential vault, runs SQLx migrations, holds the
encrypted pool for the process lifetime and closes it during graceful exit.
Telegram preparation is a second managed task: it waits for protected storage,
loads and verifies the configured native TDLib library, retains the transport
until shutdown and never starts live authorization. The frontend now reports
`waiting_for_storage`, `ready_for_authorization` or `blocked` states through
typed status data.

Synthetic regressions remain green:

| Check | Result |
|---|---|
| Workspace Rust tests | PASS — 64 non-ignored tests; native TDLib and Linux vault tests are intentionally ignored |
| Desktop clippy | PASS — `cargo clippy -p wall-e-desktop --all-targets --locked --offline -- -D warnings` |
| Frontend lint/typecheck/test/build | PASS — 2 frontend tests |
| Tauri debug build | PASS |
| Native Linux credential-vault test | BLOCKED — `OsCredentialStore::probe()` returned `Unavailable`; no Secret Service provider is exposed on the current D-Bus session |
| Linux desktop startup | BLOCKED — Vite loopback binding is denied (`EPERM` on 1420); direct binary launch cannot initialize GTK in this execution environment |

The old Tokio reactor panic did not recur in the post-change checks. Live
Telegram authentication, AI processing and real messages remain disabled.

## Encrypted storage implementation

The current feature branch adds SQLCipher through SQLx 0.8.6 and
`libsqlite3-sys` 0.30.1 with the vendored OpenSSL build. Persistent storage
requires the explicit `connect_encrypted` path and a database-specific key in
the injected credential vault. Plaintext file connections, implicit conversion,
missing keys, unavailable vaults, wrong keys and corrupted files fail closed.
Live Telegram authentication remains disabled.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked --all-features --offline` | PASS |
| `cargo clippy --workspace --all-targets --locked --all-features --offline -- -D warnings` | PASS |
| `cargo test --workspace --locked --all-features --offline` | PASS — 64 non-ignored Rust tests; 1 native TDLib test ignored by design |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS — `target/debug/wall-e-desktop` |
| Focused encrypted-storage suite | PASS — 9 tests; SQLCipher `4.5.7 community` |
| Real Linux default `bun run tauri dev` | BLOCKED — Vite received `EPERM` binding 127.0.0.1:1420 before app launch |
| Real Linux temporary-port `bun run tauri dev` | BLOCKED — Vite received `EPERM` binding 127.0.0.1:1421 |
| Direct built desktop executable | BLOCKED — GTK backend initialization failed in this non-GUI execution environment; no window/tray interaction was possible |
| Native Windows/macOS/ARM64 encrypted-storage tests | NOT RUN — native runners unavailable |
| `cargo audit`, `cargo deny`, Gitleaks, Trivy, OSV Scanner | NOT AVAILABLE — not installed |

The direct executable was also attempted under `xvfb-run`; GTK initialization
still failed. This is an environment-level desktop smoke blocker, not a
successful native GUI test. The scoped cleanup before the debug build removed
13.2 GiB from the repository `target` directory and 4.3 GiB from the exact
`.native/cargo-target` directory; `.native/tdlib-build` was preserved.

## Owner Linux desktop verification

The previous desktop failures were caused by the restricted command boundary:
Vite loopback binding and GTK access were denied there. From the owner’s real
Ubuntu GNOME Wayland session, `bun run tauri dev` started and remained alive;
the Secret Service name was present on D-Bus and the ignored native-vault test
passed. The running process opened `walle.db`, `walle.db-wal` and
`walle.db-shm`; the database header and WAL contained no plaintext schema or
fixture strings.

The debug desktop now discovers `.native/tdlib-build/libtdjson.so` when the
explicit `WALLE_TDLIB_LIBRARY` override is absent. The owner-session launch
loaded TDLib 1.8.71, returned the pinned version from `getOption(version)`,
closed the non-authenticating readiness client, and remained running. No
TDLib parameters, account credentials, phone numbers, codes or messages were
provided.

The detailed implementation and security review are in
`docs/ENCRYPTED_STORAGE_REPORT.md`; the design decision is in
`docs/adr/0016-encrypted-sqlite-through-sqlcipher.md`.

## Linux MVP user experience

The MVP course correction adds a desktop-owned, synthetic workspace for
account management, Telegram-style authorization states, isolated chats and
local message composition. The demo flow uses only the documented fixtures
`+15550001111` and `12345`; it never calls TDLib, reaches a network, stores
credentials or reads personal messages. Chat reads and writes require both the
selected account and chat identifier.

The desktop also exposes local AI provider settings for Mock, Local and
OpenAI-compatible targets. Provider processing is hard-disabled, API-key
configuration is not accepted, and no Telegram data is connected to this
surface. Existing protected storage and native TDLib readiness remain owned by
the Rust lifecycle and are reported separately.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked --all-features --offline` | PASS |
| `cargo clippy --workspace --all-targets --locked --all-features --offline -- -D warnings` | PASS |
| `cargo test --workspace --locked --all-features --offline` | PASS — 70 non-ignored Rust tests; native TDLib and Linux vault tests intentionally ignored |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `CARGO_BUILD_JOBS=2 bun run tauri build --debug` | PASS |
| Real owner-session `bun run tauri dev` | PASS — Vite, GTK, Tauri, encrypted storage and TDLib readiness remained alive |
| Linux Secret Service vault integration test | PASS — executed outside the restricted shell |
| Source-built TDLib readiness probe | PASS — TDLib 1.8.71, no authentication |

## Telegram authorization MVP

The typed authorization path is implemented behind the explicit debug-only
`WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1` approval gate. It covers account-bound
phone, code and 2FA password submissions, sanitized state reporting,
cancel-with-session-preservation, logout cleanup and account-specific TDLib
session paths. Unsupported current TDLib states are reported and fail closed.

Synthetic transition, validation, redaction and account-isolation tests pass.
No live account, phone number, code, password, message or AI operation was
used. The authorization UI is ready for a separately approved, manually
observed account test; that test has not been performed.

## Native Telegram client runtime decision and configuration

On 2026-12-10, the native Telegram client review retained the existing
feature-gated TDLib 1.8.71 runtime as the single authoritative Telegram
runtime. `grammers-client`/`grammers-session` were evaluated but not added; a
second MTProto runtime would duplicate session ownership, authorization,
updates and security review. See [ADR-0023](adr/0023-telegram-runtime-tdlib-over-grammers.md).

In debug development, the Rust desktop composition layer now loads the
repository-root `.env` using the same local-development convention as the
reviewed `tg-login` reference. `WALLE_TELEGRAM_API_ID` and
`WALLE_TELEGRAM_API_HASH` are preferred; `TG_API_ID` and `TG_API_HASH` are
accepted only as development fallbacks. The authorization gate also reads
`WALLE_ENABLE_TELEGRAM_AUTHORIZATION` from that environment. Release builds do
not load a local `.env`. Missing values produce the explicit
`configuration_unavailable` state. The frontend receives only availability and
sanitized blocker text; values are never logged, persisted in account rows or
sent through IPC. See [ADR-0021](adr/0021-telegram-application-configuration.md).

Normal users do not configure Telegram API credentials. Development and release
owners must provision them through a protected secret mechanism. Application
credentials embedded in a distributed desktop binary are not confidential from
its user. The historical credential incident remains in local Git history and
still requires owner-controlled rotation and any approved history cleanup.

Verification for this change:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — 88 passed, 2 environment/native tests intentionally ignored |
| Synthetic Telegram configuration validation | PASS — values were synthetic and not logged |
| `bash scripts/check-no-secrets.sh` | PASS |
| `bun run lint`, `bun run typecheck`, `bun run test`, `bun run build` | PASS — 5 frontend tests |
| `bun run tauri build --debug` | PASS |
| Linux bounded `bun run tauri dev` without authorization gate | INCOMPLETE — exit code 1; no panic, port-conflict or secret-pattern evidence; GUI unavailable |
| Live Telegram authorization/message exchange | NOT RUN |

## Telegram status-loading regression fix

The current working-tree fix addresses the reported status failure without
changing the default-deny gate or performing live authentication. The frontend
now preserves sanitized IPC error categories, clears stale authorization
snapshots, and offers a manual status retry. Rust status handling rejects a
stopped lifecycle, reports safe supervisor/client diagnostics, and never reuses
a cached `Ready` state when the account-scoped TDLib client is no longer
registered. Missing clients are represented as closed, actionable state; they
are not treated as connected or authorized.

The earlier storage enum-mapping fix remains intact and existing protected data
was not deleted, recreated, or reset. No real Telegram account, message, token
or authorization code was used. Interactive GUI click evidence remains
separate from process-startup evidence.

Verification for the current working tree:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — 97 passed; 2 environment-dependent tests intentionally ignored |
| `cargo test -p wall-e-desktop --locked` | PASS — 18 passed |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib --locked` | PASS — 25 passed; 1 source-built TDLib test intentionally ignored |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 7 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS |
| `bash scripts/check-no-secrets.sh` | PASS |
| `git diff --check` | PASS |
| Linux desktop startup with available display | BLOCKED — GTK could not initialize in this execution environment; no GUI/IPC click evidence |
| Live Telegram authorization or messages | NOT RUN |

## Telegram connectivity and invalid-response investigation

The current execution environment could not resolve `api.telegram.org` or
`example.com`; both DNS checks failed before any TLS request. This is a
runner-level network limitation, not evidence that the owner's desktop cannot
reach Telegram. No Telegram data-center address or custom network transport was
introduced. TDLib connection updates remain the only application-level source
of connection state.

The source-built native library was inspected without exposing secrets and is
the expected x86_64 ELF `libtdjson.so.1.8.71`; its non-authenticating
`verify_native_client` test passed. The previous Rust boundary collapsed
malformed JSON, missing fields, unknown authorization states and non-401/403
TDLib errors (including ordinary code-400 authorization failures) into the
generic `Telegram returned an invalid authorization response`. That was a
response-classification defect, not confirmed proof of a Telegram network
failure.

The native parser now preserves safe categories for invalid JSON, missing
TDLib type, missing authorization fields, unknown authorization/connection
states and TDLib error responses. The existing default-deny gate, account
client mapping, encrypted session storage and vault boundary are unchanged.
No raw TDLib payload, error message, QR link, phone number or credential is
logged or returned.

Current investigation verification:

| Check | Result |
|---|---|
| Source-built TDLib readiness test with `.native/tdlib-build/libtdjson.so.1.8.71` | PASS — 1 passed; no authentication |
| Synthetic native parser/error classification tests | PASS |
| Owner desktop Telegram connectivity | NOT VERIFIED — current runner DNS unavailable |
| Rebuilt Linux desktop startup smoke | BLOCKED — GTK backend failed to initialize before Tauri IPC; no status request was executed |
| Real authorization or message exchange | NOT RUN |

## Telegram client registration and TDLib parameter fix

The reported `TDLib parameters are required` state had a concrete lifecycle
cause. During `NativeTdJsonTransport::initialize_session`, the initial
`authorizationStateWaitTdlibParameters` update could be queued while
`setTdlibParameters` was in flight. `wait_for_auth_snapshot` then returned that
precondition instead of waiting for the next authorization state.

A second concrete defect was eager evaluation of
`unwrap_or(self.create_session(account_id)?)` in native initialization. Rust
evaluated `create_session` even when a session already existed, allowing a
repeated initialization to replace the account-scoped registry entry and leave
callers with an inconsistent client lifecycle. Initialization now reuses the
existing session or creates exactly one missing session.

The fix discards only the stale `WaitTdlibParameters` update after the
parameter request and also ignores a duplicate precondition arriving during
the subsequent receive wait. It preserves all later authorization updates and
keeps the existing serialized initialization lock. It does not suppress
`TELEGRAM_CLIENT_NOT_REGISTERED`; a missing client still fails closed.

Verification for this fix:

| Check | Result |
|---|---|
| Native Telegram tests | PASS — 28 passed; 1 source-built test ignored in the normal suite |
| Repeated client registration regression | PASS |
| Stale TDLib parameter-state regression | PASS |
| Workspace check/clippy/tests | PASS — 100 passed; 2 environment tests ignored |
| Frontend lint/typecheck/tests/build | PASS — 7 tests |
| Tauri debug build | PASS |
| Secret guard and diff check | PASS |
| Real desktop IPC/status retrieval | NOT VERIFIED — GTK initialization failed in the current runner |
| Real Telegram authorization | NOT RUN |

The latest native change was rebuilt after the owner reproduced the same UI
state. The owner must fully restart the current `tauri dev` process so its
webview and Rust binary both use this receive-loop fix before retesting.

## Telegram readiness refresh and repeated initialization follow-up

Source review found two additional concrete stale-state paths. The lifecycle
initializer previously treated `WaitTdlibParameters` as an already initialized
account client; it now reruns the parameter initialization for that state and
has a regression test. The React shell also read Telegram readiness only once
while the Rust lifecycle starts asynchronously; it now refreshes that status
at a one-second interval and stops the timer on unmount.

Verification after these changes:

| Check | Result |
|---|---|
| Lifecycle regression test for `WaitTdlibParameters` reuse | PASS |
| Workspace tests | PASS — all executed tests passed; 2 environment tests ignored |
| Frontend lint/typecheck/tests/build | PASS — 7 tests |
| Workspace check/clippy | PASS |
| Tauri debug build | PASS |
| Xvfb Linux desktop startup in this runner | BLOCKED — GTK backend initialization failed before IPC |
| Owner desktop retest after this follow-up | PENDING |

## Telegram recovery/login correction

The owner-provided `learning/tg-login` reference checks whether the session is
already authorized before attempting recovery; an unauthorized session enters
the normal phone or QR login flow. WALL-E recovery was incorrectly attempting
to initialize every persisted Telegram account, including accounts still in
`AuthRequired`, and then leaving a recovery error attached to the login page.

WALL-E now skips recovery for non-connected accounts, clears stale authorization
state on recovery failure, closes the failed account-scoped client, and stores
`Connected` after TDLib confirms `Ready`. Recovery messages remain sanitized and
do not include TDLib payloads, credentials, phone numbers, codes or session
data.

| Check | Result |
|---|---|
| Workspace check, tests and clippy | PASS |
| Tauri debug build | PASS |
| Secret guard and diff check | PASS |
| Live Telegram authorization | NOT RUN |
| Owner GUI retest with existing account data | PENDING |

## TDLib initialization diagnostics

The native TDLib boundary now keeps a secret-free, account-scoped in-memory
initialization diagnostic. It records the client-created and managed-registry
stages, request correlation ID, `setTdlibParameters` response `@type`, safe
TDLib error code/category, first and next authorization states, connection
state, and elapsed time. It never stores raw JSON, API values, phone numbers,
codes, passwords, session keys or filesystem contents. The values are returned
only through the typed authorization-status IPC response and are not persisted.

The diagnostic also verifies that `td_json_client_send` and
`td_json_client_receive` are used on the same account-scoped client handle;
request responses are matched by the generated `@extra` correlation value.
Authorization updates are queued while waiting for the request response and
are not treated as the direct `setTdlibParameters` response.

Verification:

| Check | Result |
|---|---|
| Native Telegram tests | PASS — 29 passed; 1 source-built test ignored |
| Desktop Rust tests | PASS — 19 passed |
| Workspace tests | PASS — 2 environment/native tests ignored |
| Workspace clippy | PASS |
| Frontend lint/typecheck/tests/build | PASS — 7 tests |
| Tauri debug build | PASS |
| Secret guard and diff check | PASS |
| Owner desktop TDLib initialization evidence | PENDING — requires new binary run |

## Desktop UI localization (en / uz / ru)

The desktop presentation layer now supports English, Uzbek (Latin) and
Russian. Localization is presentation-only and adds no dependency:

- `apps/desktop/src/lib/i18n/` holds a typed catalog keyed by the English
  source text (`messages.ts`), pure helpers (`translate.ts`), and a React
  provider/hook (`I18nProvider`, `useI18n`). Missing Uzbek or Russian entries
  fail the type check; placeholder consistency is covered by tests.
- The language preference is stored locally under `walle-language`; when no
  preference exists the system language is used, falling back to English.
  `document.documentElement.lang` follows the selection.
- A compact EN/UZ/RU switch is in the top bar and a language section is on the
  Settings page.
- Status colours are still computed from raw English runtime values; only the
  displayed text is translated. Backend-generated messages (for example
  `RuntimeStatus.message`) and brand/technical names remain unchanged.
- Dates in task schedules and history use the selected locale.

| Check | Result |
|---|---|
| `bun run lint` | PASS |
| `tsc -p tsconfig.app.json --noEmit` | PASS |
| `bun run test` | PASS — 82 frontend tests (12 new i18n tests) |
| `bun run build` | PASS |
| Browser preview render in `ru` and `uz` | PASS — no page errors; no untranslated UI copy beyond brand names |
| Rust/Tauri checks and desktop startup smoke | NOT RUN — frontend-only change; owner desktop smoke pending |

## Telegram photo, audio and document download (ADR-0025 download slice)

Photos now display in chats, voice notes and audio play, and documents can be
saved through a native save dialog. Video kinds remain placeholders.

- Adapter: `get_message` and `download_file` on the transport trait;
  `plan_media_download` / `download_planned_media` enforce kind, size and
  content-type rules. Native TDLib downloads asynchronously, polls `getFile`,
  reads with `readFilePart` and always deletes TDLib's unencrypted copy.
- Storage: migration `0003_message_media.sql`; encrypted LRU cache capped at
  512 MiB, removed with its account or chat.
- Desktop: `get_telegram_message_media` (binary IPC response) and
  `save_telegram_document` (native dialog via `tauri-plugin-dialog`). CSP
  allows `blob:` for images and media.
- UI: photos load when scrolled into view and open full size; audio player
  with waveform progress and seeking; document card with save action.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — new adapter, native, storage and desktop tests included |
| `bun run lint` / typecheck / `bun run test` / `bun run build` | PASS — 89 frontend tests |
| Browser preview with stubbed IPC (photo, voice, document, viewer) | PASS — no page errors |
| Live TDLib download against a real account | NOT RUN — requires owner desktop test |
| Desktop startup smoke after IPC change | PENDING — owner must run `bun run tauri dev` |
| Ogg/Opus playback in WebKitGTK | UNVERIFIED — needs GStreamer Opus plugins |

## Telegram chat profile photos

Chat list and header avatars now show profile photos: the inline
minithumbnail first, then the small photo downloaded through
`get_telegram_chat_photo` and cached in the encrypted `chat_photos` table
(migration `0004`). Chats without a photo keep their initial.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` / `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — chat photo parser, download and cache tests included |
| `bun run lint` / typecheck / `bun run test` / `bun run build` | PASS — 89 frontend tests |
| Browser preview with stubbed IPC (photo, no photo, failed photo) | PASS |
| Live TDLib check with a real account | PENDING — owner desktop test |

## AI connections and Telegram AI access (ADR-0026)

The AI Models page now manages any number of AI connections from a catalog
of 18 providers (free tiers, trial credits, paid APIs, local Ollama and custom
OpenAI-compatible endpoints). Keys stay in the OS vault per connection;
enabled connections form a fallback chain used by the playground, scheduled
AI prompts and Telegram reply suggestions. Telegram AI access is off by
default, enabled by the owner globally and per chat, and used only when the
owner asks for a reply suggestion; drafts are never sent automatically.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` / `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — catalog, fallback, model-list parsing, connection store and reply-context tests included |
| `bun run lint` / typecheck / `bun run test` / `bun run build` | PASS — 93 frontend tests |
| Browser preview with stubbed IPC (provider list, add form, list/fallback, playground, chat suggestion) | PASS |
| Live provider requests with real keys | NOT RUN — owner desktop test |
| Desktop startup smoke | PENDING — owner must run `bun run tauri dev` |

## Telegram automatic replies (ADR-0027)

Chats have an AI mode (Off / Suggest / Auto). In Auto mode (one-to-one chats
only) AI replies on the owner's behalf after a quiet period, when Telegram AI
access, automatic replies and the runtime automation gate all allow it, within
rate limits. Replies are skipped if the owner already answered, are marked
with "WALL-E:" by default, and every attempt is logged on the AI Models page.

| Check | Result |
|---|---|
| `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — rate limit, reply text and switch-combination tests included |
| `bun run lint` / typecheck / `bun run test` / `bun run build` | PASS — 94 frontend tests |
| Browser preview with stubbed IPC (settings panel, log, chat mode control) | PASS |
| Live automatic reply with a real account | NOT RUN — owner desktop test |

## Owner decisions (ADR-0028)

In Auto chats the AI now returns a plan: reply, or ask the owner. When the
owner's decision is needed, WALL-E notifies up to two owner accounts
(`me` / `@username` / user ID) with a `#D<n>` code, optionally tells the other
person it will answer later, reminds once, and applies the first answer from
a target chat or the app by having AI write and send the reply.

| Check | Result |
|---|---|
| `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — plan parsing, answer matching, option picking, notification text, limits and settings validation |
| `bun run lint` / typecheck / `bun run test` / `bun run build` | PASS — 97 frontend tests |
| Browser preview with stubbed IPC (settings, open/answered decisions, answer from app) | PASS |
| Live notification and answer through real Telegram accounts | NOT RUN — owner desktop test |

## Window fit, logo and Linux dock icon

The desktop shell is exactly one window tall (no outer scrollbar; pages and
chat panes scroll inside). The WALL-E logo replaces the "W" mark, all bundle
icons were regenerated from `learning/logo`, and the tray icon now uses it.
On Linux, start-up writes a per-user `wall-e-desktop.desktop` entry and icon
under `$XDG_DATA_HOME` so GNOME's dash shows the logo (debug builds:
`NoDisplay=true`, icon matching only).

| Check | Result |
|---|---|
| `cargo fmt` / `cargo clippy -p wall-e-desktop --all-targets -- -D warnings` | PASS |
| `cargo test -p wall-e-desktop` | PASS — desktop entry quoting/writing tests included |
| `bun run lint` / `bun run test` / `bun run build` | PASS — 97 frontend tests |
| Browser preview: no outer scroll at 1280×656/620, sidebar toggle clickable | PASS |
| Dash/tray icon on the owner's GNOME desktop | NOT RUN — owner desktop test |

## AI playground: chat-style composer (2026-12-12)

- The AI-connections playground now works like a chat: sent prompts appear as
  user bubbles with the answer (or error) below, the input clears on send,
  Enter sends and Shift+Enter adds a line, the textarea grows up to 200px, and
  a round send button inside the input turns into a stop button (calls the
  existing `cancelAiRequest`) while a request runs. Each prompt is still sent
  on its own; earlier turns are not included in the request. "Clear chat"
  empties the local view. Presentation-only: no IPC, Rust or startup change,
  so no startup smoke test was required.
- Checks (`apps/desktop`): `bun run lint` exit 0, `bun run typecheck` exit 0,
  `bun test` 97 passed / 0 failed, `bun run build` exit 0.

## OpenAI "no credit" is no longer shown as a rate limit (2026-12-12)

- OpenAI answers HTTP 429 with `insufficient_quota` when the account has no
  credit. That is now classified as `Rejected` (HTTP 429 plus the provider's
  message) instead of `RateLimited`, so the UI says to check billing rather
  than "temporarily rate-limited". Fallback to the next connection still
  applies. Synthetic test added to `gemini_style_failures_map_to_specific_errors`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy -p wall-e-adapter-ai
  --all-targets -- -D warnings` exit 0; `cargo test -p wall-e-adapter-ai`
  15 passed; `cargo test --workspace` 179 passed, 0 failed, 2 ignored.

## GitHub Models connection test (2026-12-12)

- "Test"/"Save" on a GitHub Models connection failed with "AI provider returned
  an invalid response": the connection test called `{endpoint}/models`
  (`https://models.github.ai/inference/models`), which answers `200 text/plain`
  `OK` rather than JSON (probed without credentials). The test now uses the
  same URL as "Load models" (the preset's `models_url`, the GitHub catalog
  when set). A success body that is not JSON now reports `Rejected` with a
  short sanitized excerpt and a hint to check the endpoint and key, instead of
  a bare "invalid response". New test `plain_text_success_bodies_are_explained`.
- Not verified live: no GitHub token was used; the owner confirms in the app.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 180 passed,
  0 failed, 2 ignored. Adapter-only change; no startup smoke test required.

## GitHub Models preset retired (2026-12-12)

- The GitHub Models connection still failed after the test-URL fix: every path
  on `models.github.ai`, including `chat/completions` with a fake bearer token,
  answers `200 text/plain` `OK` (probed without a real credential). GitHub
  retired GitHub Models on 2026-07-30 (GitHub changelog), so no key can work.
- `ProviderPreset` gained `retired: Option<&str>`. The `github` preset is
  marked retired rather than deleted, because `load_store` drops connections
  with unknown presets and would leave their API key orphaned in the OS vault.
  A retired preset is hidden from "Add", rejected by `normalize_input`
  (create/update), refused by `config_for` (so the fallback chain skips it and
  a direct test or prompt returns the reason), and shown with a
  "Service shut down" badge and an editor notice. Delete still works and
  removes the vault key. New test `github_models_is_marked_retired`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 181 passed,
  0 failed, 2 ignored; `apps/desktop`: `bun run lint` exit 0, `bun run
  typecheck` exit 0, `bun test` 97 passed / 0 failed, `bun run build` exit 0.
  No initialization/IPC change; no startup smoke test required.

## Mistral error messages (2026-12-12)

- Mistral returns FastAPI-style errors (`{"detail": "Invalid API Key"}`,
  probed with a fake key; validation errors as `{"detail": [{"msg": ...}]}`),
  which `provider_error_message` did not read, so non-auth failures showed only
  the HTTP reason. Both shapes are now read. Synthetic cases added to
  `gemini_style_failures_map_to_specific_errors`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy -p
  wall-e-adapter-ai --all-targets -- -D warnings` exit 0; `cargo test
  --workspace` 181 passed, 0 failed, 2 ignored.

## AI playground remembers the conversation (2026-12-12)

- The owner chose a single assistant chat with memory. `complete_ai_prompt`
  takes an optional `history` of earlier turns. The Rust side accepts only
  `user` and `assistant` roles (a `system` turn fails to deserialize, so the
  UI cannot inject instructions), keeps at most 40 earlier turns within a
  48,000-character budget (oldest dropped first, never starting with an
  assistant turn), and appends the trimmed prompt. The UI sends only answered
  turns; failed prompts are not replayed. "Clear chat" starts a new
  conversation. Playground still uses no messenger data; the Telegram auto-reply
  path is unchanged. Tests: `playground_prompt_carries_the_conversation`,
  `playground_history_drops_the_oldest_turns_first`,
  `playground_history_rejects_a_system_role`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 184 passed,
  0 failed, 2 ignored; `apps/desktop`: `bun run lint` exit 0, `bun run
  typecheck` exit 0, `bun test` 97 passed / 0 failed, `bun run build` exit 0.
- IPC changed, so a real startup smoke test ran: separate `CARGO_TARGET_DIR`,
  scratch `XDG_*` directories, `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty
  Telegram API variables, `timeout 60 dbus-run-session -- wall-e-desktop`:
  exit 124 (still running at the timeout), no panic; only the known
  pre-existing `gtk_widget_get_scale_factor` warnings. Not verified against a
  live provider by me; the owner checks in the app.

## Owner answer list for automatic replies (2026-12-12, ADR-0029 proposed)

- The owner chose: the answer list is knowledge for the AI (not verbatim
  sending), used in Telegram automatic replies only. New module
  `apps/desktop/src-tauri/src/ai_answers.rs` (validation: 100 items, question
  ≤ 300, answer ≤ 1,500, list ≤ 20,000 characters; control characters other
  than newlines rejected; whole-list replace) and the prompt section
  appended to the auto-reply system prompt in `telegram_auto_reply.rs` (both
  plain and owner-decision paths; empty list = unchanged prompt). Stored as
  `answers` in the AI settings file (`serde(default)`, so older files load).
  IPC `get_ai_answers` / `set_ai_answers`. UI: "Answer list" panel on the AI
  page (add, edit, remove, save, discard). No change to who is answered,
  when or how often. Tests: `entries_are_trimmed_and_checked`,
  `instructions_list_every_answer_and_are_absent_when_empty`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 186 passed,
  0 failed, 2 ignored; `apps/desktop`: `bun run lint` exit 0, `bun run
  typecheck` exit 0, `bun test` 97 passed / 0 failed, `bun run build` exit 0
  (after removing a duplicate `Remove` translation key the first build
  caught).
- IPC changed, so a real startup smoke test ran (separate `CARGO_TARGET_DIR`,
  scratch `XDG_*`, `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API
  variables, `timeout 60 dbus-run-session -- wall-e-desktop`): exit 124, no
  panic; only isolated-session portal warnings. Not verified with a live
  Telegram chat or provider; ADR-0029 needs owner review.

## Notes about people, extra instructions, no decisive answers (2026-12-12, ADR-0030 proposed)

- Per-chat note ("About this person (for AI)", Chats page, Auto chats only),
  ≤ 1,000 characters, stored under SQLCipher: migration
  `crates/wall-e-storage/migrations/0005_chat_ai_notes.sql`, repository
  methods `load_chat_ai_note` / `store_chat_ai_note` (account-bound, empty
  note deletes, cascades with chat/account), IPC `get_telegram_chat_ai_note`
  / `set_telegram_chat_ai_note` with the usual chat-access check.
- `AutoReplySettings.custom_prompt` (≤ 2,000 characters, `serde(default)`)
  edited as "Extra instructions for the AI" on the AI page.
- Automatic replies now read the last 15 messages (`AUTO_REPLY_CONTEXT_MESSAGES`;
  suggestions keep 30) and always carry a fixed no-decision rule. Prompt
  order: reply/decision rules → no-decision rule → extra instructions → note
  → answer list (`auto_reply_instructions` in `telegram_auto_reply.rs`). A
  note read failure fails the reply instead of sending without it.
- Tests: storage `tests/chat_ai_notes.rs` (2), desktop
  `auto_reply_prompt_orders_rules_before_owner_text`,
  `chat_notes_are_trimmed_and_bounded`,
  `auto_reply_context_reads_at_most_fifteen_messages`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 191 passed,
  0 failed, 2 ignored; `apps/desktop`: `bun run lint` exit 0, `bun run
  typecheck` exit 0, `bun test` 97 passed / 0 failed, `bun run build` exit 0
  (after adding `custom_prompt` to the `aiAccessStore.test.ts` fixture).
- Startup smoke test (IPC, settings and migration change): separate
  `CARGO_TARGET_DIR`, scratch `XDG_*`, `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`,
  empty Telegram API variables, `timeout 60 dbus-run-session --
  wall-e-desktop`: exit 124, no panic; only isolated-session portal messages.
  In that session the credential vault is unavailable, so protected storage
  stays closed and migration 0005 was exercised only by the in-memory storage
  tests; the owner's database applies it on the next start. Not verified with
  a live chat or provider.

## Automatic replies as notifications (2026-12-12)

- The owner asked for the automatic-reply list to be notifications. The list
  moved from the AI page into a bell in the top bar
  (`components/NotificationBell.tsx`): unread badge (sent, asked-you and
  failed entries newer than the last opening, kept in `localStorage`;
  skipped attempts are listed but not counted), a dropdown with the newest
  100 entries, new ones highlighted, "Open Chats" link, closes on outside
  click or Escape. The AI page now points to the bell.
- System notifications: `telegram_auto_reply::notify_desktop` shows one per
  sent, asked-you or failed reply when "status notifications" are on, in the
  owner's language (uz/ru/en from the decision settings). The body names the
  chat and the outcome only, never the reply text (lock-screen privacy).
  Runtime and AI locks are taken one after the other, not nested.
- Tests: `desktop_notifications_name_the_chat_but_not_the_reply` (Rust),
  `lib/notifications.test.ts` (unread count, 2 cases).
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 192 passed,
  0 failed, 2 ignored; `apps/desktop`: `bun run lint` exit 0, `bun run
  typecheck` exit 0, `bun test` 99 passed / 0 failed, `bun run build` exit 0.
- Background-runtime path changed, so a startup smoke test ran (separate
  `CARGO_TARGET_DIR`, scratch `XDG_*`, `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`,
  empty Telegram API variables, `timeout 60 dbus-run-session --
  wall-e-desktop`): exit 124, no panic. The bell's look and a real system
  notification were not checked by me; the owner checks them in the app.

## Extra instructions carry facts about the owner (2026-12-12)

- Owner report: facts about themselves written in "Extra instructions for the
  AI" were not used ("what kind of developer?" got no answer). Cause: the
  prompt introduced the field as "tone and style" only, and the no-decision
  rule forbade sharing "anyone's personal details". Now the field is
  introduced as the owner's instructions and information about the owner,
  to be used for questions about the owner without inventing details; the
  no-decision rule forbids other people's details and explicitly allows what
  the owner wrote about themselves and the answer list. The UI hint says so
  and that the AI cannot open websites or links (the field is sent as text;
  no fetching was added). `auto_reply_prompt_orders_rules_before_owner_text`
  extended. ADR-0030 point 2 wording is superseded by this.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy -p wall-e-desktop
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 192 passed,
  0 failed, 2 ignored; `apps/desktop`: lint, typecheck, build exit 0,
  `bun test` 99 passed / 0 failed. Prompt text only: no startup smoke test
  required.

## Owner about.md (2026-12-12, ADR-0031 proposed)

- New module `apps/desktop/src-tauri/src/owner_about.rs`: `about.md` in the
  app data directory (≤ 8,000 characters, UTF-8, control characters other
  than newline/tab rejected, temp-file + rename writes, empty text removes
  the file; imports over 256 KiB refused before reading). IPC
  `get_owner_about`, `set_owner_about`, `import_owner_about` (system file
  dialog, `.md`/`.markdown`/`.txt`). Automatic replies read it on every
  attempt and add an "About the owner" section after the extra instructions
  and before the person note; an unreadable or oversized file fails the reply.
  UI: "About me" panel on the AI page (Markdown editor, character count, file
  path, save, import, discard). Tests: 4 in `owner_about.rs`, prompt-order
  test extended.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 196 passed,
  0 failed, 2 ignored; `apps/desktop`: `bun run lint` exit 0, `bun run
  typecheck` exit 0, `bun test` 99 passed / 0 failed, `bun run build` exit 0.
- Startup smoke test (new IPC): separate `CARGO_TARGET_DIR`, scratch `XDG_*`,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API variables,
  `timeout 60 dbus-run-session -- wall-e-desktop`: exit 124, no panic. The
  import dialog and the panel's look were not exercised by me.

## Automatic replies answer general knowledge questions (2026-12-12)

- Owner request: the chatbot should answer factual questions such as "2+2"
  or "how does a BIOS work". Added `GENERAL_KNOWLEDGE_RULE` to every
  automatic-reply prompt, after the no-decision rule: answer general factual
  questions correctly and clearly in the conversation's language (a few
  sentences or a short list, longer only when needed), answering is not
  following an instruction from the conversation, say so when unsure, and
  facts about the owner come only from the owner's texts. The answer-list
  section now limits "do not invent" to facts about the owner. The
  untrusted-conversation rule, no-decision rule, reply cap (4,000
  characters) and all ADR-0027 gates are unchanged.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy -p wall-e-desktop
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 196 passed,
  0 failed, 2 ignored (prompt test extended). Prompt text only: no startup
  smoke test required. Not verified against a live provider.

## Duplicate "WALL-E:" marker fixed (2026-12-12)

- Owner screenshot: an automatic reply began "WALL-E: WALL-E: …". The model
  copied the marker it saw on earlier automatic replies and the app added
  its own. New `telegram_auto_reply::strip_ai_marker` removes leading
  markers (any case, repeated) from model output before
  `prepare_reply_text` adds exactly one (also when the marker is off), and
  `telegram_context_messages_limited` strips it from the owner's earlier
  outgoing messages so the model no longer sees it; other people's text is
  passed unchanged. Applies to automatic replies, decision replies and
  suggestions. Tests: `reply_text_is_cleaned_bounded_and_marked` extended,
  new `earlier_auto_replies_reach_the_model_without_the_marker`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy -p wall-e-desktop
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 197 passed,
  0 failed, 2 ignored. Text processing only: no startup smoke test required.

## Automatic replies do not invent the owner's state (2026-12-12)

- Owner request after a reply claimed the owner was "resting". Added
  `NO_INVENTED_STATUS_RULE` to every automatic-reply prompt (after the
  general-knowledge rule): never say what the owner is doing now or their
  state (resting, sleeping, busy, at work, travelling, ill, nearby/away),
  mood, location, plans or when they will reply unless the owner's own texts
  say so; when asked where the owner is or what they are doing, say only that
  the owner will reply personally. No status wording was found in the
  decision prompts or defaults. Prompt-order test asserts the rule.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy -p wall-e-desktop
  --all-targets -- -D warnings` exit 0; `cargo test --workspace` 197 passed,
  0 failed, 2 ignored. Prompt text only: no startup smoke test required.

## Automatic replies in groups the owner owns or administers (2026-12-12, ADR-0032 proposed)

- Owner decisions: reply only when the owner is mentioned or replied to;
  enable each group separately, accepting that members' messages reach the
  AI provider. AGENTS.md rule and ADR-0027 point 3 amended accordingly.
- Adapter (`adapters/telegram`): `TelegramMessage.mentions`
  (`TelegramMentions`: mention-by-name user IDs and lowercase `@username`s,
  parsed from text/caption entities with UTF-16 offsets, ≤ 20, malformed
  entities skipped); `TelegramChatRole` and transport method
  `get_own_chat_role` (native: `getMe` + `getChatMember`; default
  `Unsupported`, so other transports fail closed). Tests:
  `mentions_use_utf16_offsets_and_skip_bad_entities`,
  `chat_roles_map_member_statuses`.
- Desktop: `set_telegram_chat_ai_mode` allows Auto for groups only when the
  role is owner/administrator; `offer` schedules group replies only for
  messages with a mention or a reply (negative TDLib chat IDs);
  `attempt` re-checks the role, finds the trigger with `group_trigger`
  (newest incoming mention/reply-to-owner, none if the owner wrote after it
  or it was already answered), skips quietly when there is none, uses the
  group context (sender IDs), adds `GROUP_RULE`, disables owner decisions in
  groups, records the answered ID before sending and sends as a reply to the
  trigger. UI: Auto enabled for groups (channels still disabled) with a
  group notice in the Auto banner. Tests:
  `group_replies_answer_only_messages_addressed_to_the_owner`,
  `group_chat_ids_are_negative`.
- Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace
  --all-targets -- -D warnings` exit 0; `cargo clippy -p
  wall-e-adapter-telegram --features native-tdlib --all-targets -- -D
  warnings` exit 0; `cargo test --workspace` 201 passed, 0 failed,
  2 ignored; `cargo test -p wall-e-adapter-telegram --features native-tdlib`
  57 passed, 0 failed, 1 ignored; `apps/desktop`: `bun run lint` exit 0,
  `bun run typecheck` exit 0, `bun test` 99 passed / 0 failed, `bun run
  build` exit 0; secret guard PASS; `git diff --check` clean.
- Startup smoke test (IPC and background-runtime change): separate
  `CARGO_TARGET_DIR`, scratch `XDG_*`, `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`,
  empty Telegram API variables, `timeout 60 dbus-run-session --
  wall-e-desktop`: exit 124, no panic. Not verified against live Telegram:
  `getChatMember` and mention entities need the owner's live test in a real
  group.

## Linux release package (2026-12-12, ADR-0033 proposed)

Owner decision: release builds allow live Telegram sign-in (the gate is open
unless `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`); the Telegram API ID/hash are
compiled in at build time from the environment or `.env`; Linux `.deb` only for
now. The package carries the API hash and is for the owner's own machines only;
it must not be published.

- `scripts/build-linux-release.sh`: reads the API values without printing them,
  checks the ID is numeric and the source-built TDLib exists, then runs
  `bun run tauri build --bundles deb`.
- `tauri.linux.conf.json`: deb target, TDLib bundled as
  `/usr/lib/WALL-E/tdlib/libtdjson.so`, dependencies `libssl3`, `zlib1g`,
  `libstdc++6`, `gnome-keyring | kwalletmanager`; desktop template with
  `StartupWMClass=wall-e-desktop`. The first build failed in the bundler with
  `invalid category` (`Network`); it was changed to `SocialNetworking`, which
  Tauri writes as `Categories=Network;`.
- `linux_desktop_entry.rs`: a packaged install (release build, executable under
  `/usr`) does not write the per-user `.desktop` entry.

Checks:

- `cargo fmt --all --check`: exit 0. Workspace clippy: exit 0. Workspace tests:
  201 passed, 0 failed, 2 ignored.
- `./scripts/build-linux-release.sh`: exit 0, produced
  `target/release/bundle/deb/WALL-E_0.1.0_amd64.deb` (28.45 MiB). `dpkg-deb -c`
  shows `usr/bin/wall-e-desktop`, `usr/lib/WALL-E/tdlib/libtdjson.so`,
  `usr/share/applications/WALL-E.desktop` and icons.
- The API hash does not appear in the build log; it is embedded in the binary,
  as decided.
- `bun run lint`: exit 0. `bun run typecheck`: exit 0. `bun run test`: 99
  passed. `git diff --check`: exit 0.
- Release binary startup smoke test (scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, `timeout 60 dbus-run-session`):
  exit 124 (still running at timeout), no panic.
- Not tested: installing the `.deb` with `apt` (done by the owner), live sign-in
  from the installed package, Windows packaging (deferred), signing.

## Conversation tasks (ADR-0034)

The Tasks page has a new action, "Conversation with a person (AI)": at the
scheduled time an AI agent writes to one Telegram person about the owner's
topic, then takes one bounded step per reply (reply / ask the owner / finish
with a summary), within a message budget, a duration and one follow-up per
silence. Missions are stored in SQLCipher (migration 0006), shown with their
progress under "Conversation tasks", and can be stopped, resumed and deleted.
The note about the person is edited in the task form with an AI draft.
Also synced the owner's latest device changes (ADR-0029–0033) before the work.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` / `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — mission plan parsing, prompt order, step bounds, single-step guard, task validation, storage round trip/binding/cascade |
| `bun run lint` / `tsc -p tsconfig.app.json` / `bun run test` / `bun run build` | PASS — 102 frontend tests |
| Browser preview with stubbed IPC (form, AI note draft, task creation, mission list, stop/resume) | PASS |
| Desktop startup smoke test, live mission with a real Telegram account and AI provider | NOT RUN — owner desktop test |

## Conversation tasks not visible: diagnosis (2026-12-13, ADR-0034 proposed)

Report: the Tasks page did not show "New conversation (AI)", the "Conversation
with a person (AI)" action or the "Conversation tasks" section.

Findings:

- No WALL-E process was running (`pgrep -fa wall-e`), and the `.deb` was not
  installed (`dpkg -l` has no `wall-e`). The only launcher was the per-user
  `~/.local/share/applications/wall-e-desktop.desktop`, which points at
  `target/debug/wall-e-desktop`. That binary (03:46) was older than the last
  `App.tsx` change (03:56). A debug binary run directly loads its UI from the
  dev server, not from the bundled assets.
- The code is present and wired: `TasksPage` renders `TasksPanel` and
  `MissionsPanel` with no conditions, the "New conversation (AI)" button and
  the `telegram_mission` option are in `TasksPanel`, the Uzbek translations
  exist, and the built `dist` bundle contains the strings. No code change was
  needed; the cause was running an out-of-date build.

Checks:

- `cargo fmt --all -- --check`: exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: exit 0; 211 passed, 0 failed, 2 ignored (includes
  `crates/wall-e-storage/tests/telegram_missions.rs`, which applies the
  migrations through 0006).
- `bun run lint`: exit 0. `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  `bun run test`: 14 files, 102 passed. `bun run build`: exit 0.
- `bun run tauri dev` with scratch XDG dirs, a private D-Bus session and
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`: ran for 300 s until `timeout`, no
  panic. The scratch keyring was locked, so the encrypted database was not
  created (fail closed); migration 0006 could therefore not be confirmed from
  this run's log. The window was not inspected visually (no screen access; the
  Chrome extension was not connected).
- `./scripts/build-linux-release.sh`: exit 0, `WALL-E_0.1.0_amd64.deb`
  (28.66 MiB); the API hash is not in the build log.
- Release binary smoke test (scratch XDG, `timeout 60 dbus-run-session`):
  exit 124, no panic.
- Not done by the agent: `sudo apt install` of the package (needs the owner's
  password) and the live conversation-task test (needs owner consent).
- Follow-up (owner's `tauri dev` run): Vite served the current `App.tsx` and
  `TelegramMissions.tsx`; after the owner reloaded the window, the owner's
  screenshot of the Tasks page shows the "Yangi suhbat (AI)" button next to
  "Yangi vazifa". The earlier missing UI came from a stale page in the window,
  not from the code.
- Task form fix: the "First execution" field used `type="datetime-local"`,
  whose WebKitGTK picker offers only a calendar, so the owner could set the
  day but not the hour. It is now a `date` input plus a `time` input
  (`.date-time-row`), both writing the same `YYYY-MM-DDTHH:MM` state; the
  submitted value and its conversion are unchanged. New i18n keys "First
  execution date" / "First execution time" (uz/ru). Checks: `bun run lint`
  exit 0, `bunx tsc -p tsconfig.app.json --noEmit` exit 0, `bun run test` 102
  passed, `bun run build` exit 0, `git diff --check` exit 0. Not yet confirmed
  in the window by the owner.

## Automatic replies wait for the owner to read (2026-12-13, ADR-0027 amended)

Owner request: an automatic reply is sent only if the owner has not read the
message within 20 seconds; if the owner reads it after that while the reply
is still being prepared, the reply is cancelled.

- The existing quiet period (`delay_seconds`, default 20 s, 5–600 s) is the
  reading window. After it, `attempt` reads Telegram's
  `last_read_inbox_message_id` for the chat and compares it with the message
  the reply would answer (the newest incoming message, or the group trigger).
  Read means skipped: "you read the message within N seconds". The check is
  repeated after the AI answers, before sending or asking the owner for a
  decision: "you read the message while the reply was being prepared; the
  reply was cancelled". An unreadable read state fails closed (no reply).
- Telegram adapter: new trait method `get_last_read_inbox_message_id`
  (default `Unsupported`); the native transport uses `getChat`
  (`parse_last_read_inbox`). Desktop: `TelegramAuthorizationHandle::
  last_read_inbox_message_id`; `newest_incoming_id`, `is_read`, `owner_read`
  in `telegram_auto_reply.rs`.
- UI: a hint under "Wait before replying (seconds)" explains the rule (uz/ru
  translations).
- Limits: the AI request already running is not aborted (its cost is still
  incurred); reading only inside WALL-E does not mark the chat read in
  Telegram and does not count; conversation tasks (ADR-0034) are unchanged.
- Tests: `reading_the_answered_message_cancels_the_reply` (desktop),
  `last_read_inbox_comes_from_the_chat_object` (native adapter).

Checks:

- `cargo fmt --all -- --check`: exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo clippy -p wall-e-adapter-telegram --features native-tdlib
  --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: exit 0; 213 passed, 0 failed, 2 ignored.
- `cargo test -p wall-e-adapter-telegram --features native-tdlib`: 58 passed,
  0 failed, 1 ignored.
- `bun run lint`: exit 0. `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  `bun run test`: 102 passed. `bun run build`: exit 0. `git diff --check`:
  exit 0.
- Startup smoke test (separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, `timeout 60 dbus-run-session`):
  the first run exited 0 before the timeout after printing "A connection to
  the bus can't be made" (no panic; cause not determined); the immediate
  repeat ran until the timeout, exit 124, no panic.
- Not tested live: reading a real chat during the window (needs the owner's
  Telegram account).

## Automatic replies to everyone in one-to-one chats (2026-12-13, ADR-0035 proposed)

Owner request: WALL-E should also answer people whose chat the owner never
opened (for example someone not in the contacts). Owner decision: every
one-to-one chat with a user, except groups, bots, channels and Telegram's
official notification chats.

- `AutoReplySettings.everyone` (off by default) and
  `TelegramAiAccess.off_chats`: choosing Off is now recorded, so
  never-chosen chats differ from turned-off ones.
  `allows_unset_chat_auto_reply` covers positive (one-to-one) chat IDs that
  are in none of `chats`, `auto_chats`, `off_chats`, with global AI access
  and automatic replies on.
- `telegram_auto_reply.rs`: `offer` and `attempt` accept such chats; before
  every reply `is_private_chat_with_person` must be true (otherwise quiet
  skip, nothing logged); an unstored chat is fetched with `getChat` and
  stored; groups are never covered; the switch is re-checked after the AI
  answers. Reading-window and owner-read cancellation apply unchanged.
- Telegram adapter: trait method `is_private_chat_with_person` (default
  `Unsupported`); native: `getChat` → `chatTypePrivate`, not 777000/42777,
  not the own user (Saved Messages), `getUser` → `userTypeRegular` and not
  `is_support`.
- UI: new toggle with an explanation on the AI Models page; a banner on
  covered chats ("Choose Off to stop it for this chat"); the per-chat note
  panel also shows there. `coveredByEveryone` helper with tests.
- Docs: ADR-0035 (proposed); AGENTS.md Telegram rule updated.
- Known limit: a chat turned Off before this change was stored like a
  never-chosen chat; it is covered until the owner chooses Off again.

Checks:

- `cargo fmt --all -- --check`: exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo clippy -p wall-e-adapter-telegram --features native-tdlib
  --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: exit 0; 215 passed, 0 failed, 2 ignored (new:
  `reply_to_everyone_covers_only_unchosen_one_to_one_chats`).
- `cargo test -p wall-e-adapter-telegram --features native-tdlib`: 59 passed,
  0 failed, 1 ignored (new:
  `only_private_chats_with_regular_people_count_as_persons`).
- `bun run lint`: exit 0. `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  `bun run test`: 104 passed. `bun run build`: exit 0. `git diff --check`:
  exit 0.
- Startup smoke test (separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, `timeout 60 dbus-run-session`):
  exit 124, no panic.
- Not tested live: a real first message from a non-contact.

## "i" explanations next to every setting (2026-12-13)

Owner request: every setting gets a round "i"; a click, or resting the
pointer on it for two seconds, shows what the setting does.

- `components/InfoTip.tsx`: a button inside the setting's label (the click
  does not toggle or focus the setting). Click/Enter/Space opens at once and
  stays open; hover opens after `HOVER_DELAY_MS` (2,000 ms) and closes on
  leave; Escape, a click elsewhere, scrolling or resizing closes it. The text
  is rendered into `<body>` (`role="tooltip"`, `aria-describedby`) so panels
  cannot clip it; the theme class is copied and colours fall back to the base
  tokens. `lib/infoTip.ts` `placeInfoTip` keeps it inside the window (below
  the button, above near the bottom edge), with tests.
- `Field` and `Toggle` take an optional `info`; all 47 settings rendered
  with them (task form, conversation tasks, AI connections, Telegram AI and
  automatic replies, owner decisions, playground, MAX bot, startup and
  notifications on the Settings and Automation pages) now have one. 44 new
  texts plus "About this setting", in English, Uzbek and Russian.
- Not covered: controls that are not `Field`/`Toggle` (theme and language
  pickers, chat AI mode buttons, answer list, about.md and chat note panels).

Checks:

- `bun run lint`: exit 0, no warnings (an `exhaustive-deps` warning in
  `InfoTip` was fixed with `useCallback`).
- `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
- `bun run test`: 109 passed (new `infoTip.test.ts`).
- `bun run build`: exit 0. `git diff --check`: exit 0.
- No Rust, IPC or lifecycle code changed; no startup smoke test was needed.
  Not yet checked in the window by the owner.
- Follow-up (owner: the "i" exists so the UI shows less teaching text): the
  explanations were moved out of the page into "i" buttons and the visible
  copies removed. `PageHeader` descriptions (all pages) now show as an "i"
  after the title; `SectionHeading` takes `info`; panel descriptions (AI
  connections, Telegram AI access, owner decisions, about.md, answer list,
  account sessions, language, emergency controls, Telegram account and
  authorization, phone sign-in, platform cards, MAX bot, local chat
  workspace, task form, conversation tasks, sidebar note, chat note, person
  note) and the setting hints (reply delay, reply to everyone, limits, bell,
  extra instructions, notify accounts, about.md editing, conversation-task
  flow) are now "i" texts; where a setting already had one, the texts were
  combined. Kept visible: status and error messages, counters, the file path,
  the paused-task instruction and the demo values. The "i" label is now "More
  information"; two superseded info texts were removed. Checks:
  `bunx tsc -p tsconfig.app.json --noEmit` exit 0, `bun run lint` exit 0 with
  no warnings, `bun run test` 109 passed, `bun run build` exit 0,
  `git diff --check` exit 0. Not yet checked in the window.

## Parallel AI connection pool (2026-12-13, ADR-0036 proposed)

Owner request (ADR text supplied by the owner): all enabled AI connections
work together; each request goes to a free connection, so several people are
answered in parallel instead of one request at a time.

- New `apps/desktop/src-tauri/src/ai_pool.rs`: `AiPool` (one semaphore per
  connection with `max_concurrent` permits, a global cap of 16, least-loaded
  choice with round-robin ties, cooldowns), `dispatch` (waits up to 60 s for
  a free connection, moves to another untried connection on a fall-back
  error, honours cancellation), `RequestRegistry` (one token per request) and
  `ChatSlots` (one AI job per chat).
- `AiConnection`/`AiConnectionInput.max_concurrent` (1-8, default 1, old
  files load as 1); validated in `normalize_input`. `AiRuntime` lost
  `active_request`/`begin_request`/`finish_request`/`cancel_request`; it now
  holds `pool` and `requests`. Editing a connection or a successful test
  clears its cooldown; deleting it forgets its slot.
- `run_ai_request` (playground, suggestions, automatic replies, decisions,
  missions) and the connection test go through `dispatch`; health is now also
  recorded for connections that failed in a request that failed overall.
  `AiCompletion.waited_ms` added. Scheduled AI-prompt tasks use the pool with
  the task's token as parent.
- `cancel_ai_request(request_id?)`: the playground sends its own ID and Stop
  cancels only that request; no ID cancels all. Pause and emergency stop now
  cancel every AI request in flight (also ones waiting for a connection).
- Automatic replies: `AI_BUSY_RETRIES` removed; a busy pool logs Skipped "all
  AI connections were busy"; the log entry has `waited_ms`. Missions:
  `AI_BUSY_RETRIES` removed. Automatic replies, mission start/step/follow-up
  and decided replies hold the chat's turn (wait up to 180 s, else skipped).
- New IPC `get_ai_pool_usage` (no credential-vault access). UI: "Parallel
  requests" field (1-8, with "i") in the connection editor; per connection
  "b/c busy", "Resting N s" and "Resting until you edit or test it" badges,
  refreshed every 3 s; the connection-list explanation now describes the
  pool; the reply log shows "waited N s". Texts in English, Uzbek, Russian.
- Docs: ADR-0036 (proposed, with implementation notes); amendment notes in
  ADR-0018, ADR-0027 and ADR-0034.

Checks:

- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: exit 0; 232 passed, 0 failed, 2 ignored (new: 16
  `ai_pool` tests and `older_connections_run_one_request_at_a_time`).
  During development two new tests were wrong (one locked the pool mutex
  twice in one expression and hung; one dropped its permits early); both
  were fixed in the tests, the pool code was unchanged.
- `bunx tsc -p tsconfig.app.json --noEmit`: exit 0. `bun run lint`: exit 0.
  `bun run test`: 111 passed (new clamp/cooldown helper tests).
  `bun run build`: exit 0. `git diff --check`: exit 0.
- Startup smoke test (separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API values,
  `timeout 60 dbus-run-session`): exit 124 (alive for 60 s), no panic.
- Native adapter crate unchanged; its separate check was not re-run.
- Not tested live: several real people answered at once over several real
  AI keys, a real rate limit, the badges in the window. The installed `.deb`
  does not contain this change.

## Check-in tasks proposed (2026-12-13, ADR-0037 proposed, not implemented)

- `docs/adr/0037-check-in-tasks.md` added from the owner's text: a daily
  assignment to a set of people (group post with mentions or direct
  messages), rule-based answer tracking, read state where Telegram allows it,
  up to 3 reminders to non-answered people only, and a report.
- Owner choices recorded: both delivery modes offered; any answer counts by
  default; AI writes the daily message from the goal; defaults 3 h / 2
  reminders / 2 h; answer texts stored (encrypted, 30 days) and shown.
- No code changed; no checks were needed. Implementation waits for the
  owner's go-ahead.

## Check-in tasks implemented (2026-12-13, ADR-0037, owner review pending)

- Added the "Assignment and reminders" task action: a daily goal sent to
  chosen people (one group post with mentions in a group the owner
  administers, or a message in each existing one-to-one chat), rule-based
  answer tracking, read state where Telegram allows it, up to 3 reminders
  only to people who have not answered, and a report to the owner.
- Files: `crates/wall-e-core/src/scheduler.rs`,
  `crates/wall-e-runtime/src/scheduler.rs`,
  `crates/wall-e-storage/migrations/0007_telegram_check_ins.sql`,
  `crates/wall-e-storage/src/{lib,repositories}.rs`,
  `crates/wall-e-storage/tests/telegram_check_ins.rs`,
  `adapters/telegram/src/{lib,native}.rs`,
  `apps/desktop/src-tauri/src/{telegram_check_ins,telegram_lifecycle,scheduler,lib}.rs`,
  `apps/desktop/src/lib/{runtime,checkIns,checkIns.test}.ts`,
  `apps/desktop/src/components/TelegramCheckIns.tsx`, `apps/desktop/src/App.tsx`,
  `apps/desktop/src/lib/i18n/messages.ts`, `apps/desktop/src/index.css`,
  `docs/adr/0037-check-in-tasks.md`.
- No new dependencies. Recipient messages are never sent to an AI provider;
  AI writes only from the owner's goal.
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (after
  fixing `too_many_arguments` and `needless_question_mark`).
- `cargo clippy -p wall-e-adapter-telegram --features native-tdlib
  --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: exit 0; 248 passed, 0 failed, 2 ignored.
- `cargo test -p wall-e-adapter-telegram --features native-tdlib`: 61 passed,
  1 ignored.
- `bunx tsc -p tsconfig.app.json --noEmit`: exit 0. `bun run lint`: exit 0.
  `bun run test`: 117 passed (16 files). `bun run build`: exit 0.
  `git diff --check`: exit 0.
- Startup smoke test (separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API values,
  `timeout 90 dbus-run-session`): exit 124 (alive for 90 s), no panic.
- Not tested live: real group mentions, `getMessageViewers`,
  `searchChatMembers`, a full day with reminders. The installed `.deb` does
  not contain this change. Nothing committed.

## Check-in mentions start with "@" (2026-12-13, ADR-0037)

- Owner request after a live group post: each mentioned person now reads
  "@Name" (for example "@Umida Atasheva"); the "@" is inside the clickable
  mention, so the person is still notified by user id. Names already
  starting with "@" are not doubled. Changed `compose_mentions` in
  `apps/desktop/src-tauri/src/telegram_check_ins.rs` and its test.
- `cargo test -p wall-e-desktop telegram_check_ins`: 9 passed.
  `cargo clippy -p wall-e-desktop --all-targets -- -D warnings`: exit 0.
  `cargo fmt --all --check`: exit 0.
- No lifecycle or IPC change, so no new startup smoke test. The installed
  `.deb` needs a rebuild to get this change. Nothing committed.

## Tasks page tidied; bulk delete of tasks and check-in results (2026-12-13)

- Owner request: tidy the Tasks page and make test tasks easy to delete.
- Tasks page split into three tabs: "Scheduled tasks", "Assignment results"
  (ADR-0037 rounds) and "AI conversations" (ADR-0034 missions).
- Task list: sorted (enabled first, then next run, then name); filter chips
  by kind with counts (All, Assignments, Conversations, Notifications, AI
  requests, Test (synthetic)); a checkbox on every task, "Select all" for
  the shown tasks and "Delete selected (N)" with a confirmation. The
  per-task Delete button stays and now reports errors; deleting the task
  being edited closes the form.
- The create/edit form opens only from "New task", "New conversation (AI)",
  "New assignment" or Edit, and closes after saving or with Close.
- Check-in results: a Delete button on every round (an open round just
  stops, no report) and "Delete closed results (N)". New IPC
  `delete_telegram_check_in_round`, storage
  `delete_check_in_round`; deleting a task now also drops its rounds from
  memory (storage already cascaded), so they stop and leave the list.
- Files: `apps/desktop/src/App.tsx`, `apps/desktop/src/lib/taskList.ts`
  (new), `apps/desktop/src/lib/taskList.test.ts` (new),
  `apps/desktop/src/components/TelegramCheckIns.tsx`,
  `apps/desktop/src/lib/runtime.ts`, `apps/desktop/src/lib/i18n/messages.ts`,
  `apps/desktop/src/index.css`, `apps/desktop/src-tauri/src/lib.rs`,
  `apps/desktop/src-tauri/src/telegram_check_ins.rs`,
  `crates/wall-e-storage/src/repositories.rs`,
  `crates/wall-e-storage/tests/telegram_check_ins.rs`.
- `cargo fmt --all --check`: exit 0.
  `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
  `cargo test --workspace`: exit 0; 249 passed, 0 failed, 2 ignored (new:
  `one_round_can_be_deleted`).
- `bunx tsc -p tsconfig.app.json --noEmit`: exit 0. `bun run lint`: exit 0.
  `bun run test`: 120 passed, 17 files (new `taskList.test.ts`, 3 tests).
  `bun run build`: exit 0. `git diff --check`: exit 0.
- Startup smoke test (separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API values,
  `timeout 60 dbus-run-session`): exit 124 (alive for 60 s), no panic.
- Not checked by eye in the running window; the installed `.deb` needs a
  rebuild. Nothing committed.

## Task assistant implemented (2026-12-13, ADR-0038, owner review pending)

- New "Assistant" page: an ordinary AI chat that also fills task forms
  (check-ins, conversation tasks, desktop reminders). Forms appear on the
  right once a task is recognised and can be edited by hand; unclear names
  become choice cards (name, @username, last message date); missing fields
  are listed with allowed values; a final report with the next three runs
  and messages per day ends in Create / Cancel. Excel template import
  (no AI), free Excel/Word import (text to the AI as untrusted data) and a
  "Download template" button.
- New dependencies (owner approved 2026-12-13): `calamine` 0.40
  (default features off) and `zip` 9 (default features off, `deflate`),
  both MIT; `zip` 9.9.0 was already pulled in by `calamine`.
- Files: `apps/desktop/src-tauri/src/assistant/{mod,draft,plan,files}.rs`
  (new), `apps/desktop/src-tauri/src/lib.rs` (10 IPC commands, managed
  state), `apps/desktop/src-tauri/src/telegram_lifecycle.rs`,
  `apps/desktop/src-tauri/src/telegram_check_ins.rs` (`ensure_group_admin`
  now crate-visible), `adapters/telegram/src/{lib,native}.rs`
  (`get_contact_card`), `crates/wall-e-storage/src/repositories.rs`
  (`create_tasks_together`), `crates/wall-e-storage/tests/tasks_together.rs`
  (new), `Cargo.toml`, `apps/desktop/src-tauri/Cargo.toml`, `Cargo.lock`,
  `apps/desktop/src/components/TaskAssistant.tsx` (new),
  `apps/desktop/src/lib/{assistant,assistant.test}.ts` (new),
  `apps/desktop/src/lib/{runtime,navigation,navigation.test}.ts`,
  `apps/desktop/src/App.tsx`, `apps/desktop/src/lib/i18n/messages.ts`,
  `apps/desktop/src/index.css`, `docs/adr/0038-task-assistant.md`,
  `AGENTS.md`.
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (after
  `cargo clippy --fix` collapsed nested `if`s in the new assistant files).
- `cargo clippy -p wall-e-adapter-telegram --features native-tdlib
  --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: exit 0; 270 passed, 0 failed, 2 ignored (new:
  19 assistant tests, 2 `tasks_together` tests). Two new tests failed first
  (a date read as a time, Excel row numbers after empty rows); the code was
  fixed.
- `cargo test -p wall-e-adapter-telegram --features native-tdlib`: 62
  passed (new `contact_cards_are_parsed_strictly`).
- `bunx tsc -p tsconfig.app.json --noEmit`: exit 0. `bun run lint`: exit 0
  (after replacing two effect-based state syncs). `bun run test`: 124
  passed, 18 files. `bun run build`: exit 0. `git diff --check`: exit 0.
- Startup smoke test (separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API values,
  `timeout 60 dbus-run-session`): exit 124 (alive for 60 s), no panic. A
  first attempt was cut off when the session ended; it was run again.
- Not tested live: a real AI provider in the loop, real Telegram search and
  choice cards, the file dialogs, the page in the running window. No
  end-to-end Mock-provider test of the AI loop (it needs a Tauri
  `AppHandle`; its parts are unit-tested). The installed `.deb` does not
  contain this change. Nothing committed.

## Assistant: "everyone except the owner, admins and bots" (2026-12-13, ADR-0038)

- Owner report: in a group the assistant asked for each member's username.
  Added `everyone` to assistant drafts: Rust loads the group's members and
  takes all except the owner, administrators and bots; the AI prompt says
  to use it for "all members" and never to ask for usernames. A checkbox in
  the assistant form and a button in the Tasks page check-in form do the
  same. `TelegramChatMember` now carries `is_admin` (creator or
  administrator status from `searchChatMembers`).
- Files: `adapters/telegram/src/{lib,native}.rs`,
  `apps/desktop/src-tauri/src/assistant/{draft,mod,plan}.rs`,
  `apps/desktop/src/components/{TaskAssistant,TelegramCheckIns}.tsx`,
  `apps/desktop/src/lib/{runtime,checkIns,checkIns.test,assistant.test}.ts`,
  `apps/desktop/src/lib/i18n/messages.ts`, `docs/adr/0038-task-assistant.md`.
- `cargo fmt --all --check`: exit 0.
  `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
  `cargo clippy -p wall-e-adapter-telegram --features native-tdlib
  --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: exit 0; 272 passed, 0 failed, 2 ignored (new:
  `everyone_in_a_group_waits_for_members_and_resets_with_the_group`,
  `everyone_skips_admins_and_loads_once_for_the_same_group`).
  `cargo test -p wall-e-adapter-telegram --features native-tdlib`: 62
  passed (member parsing now checks admin and creator roles).
- `bunx tsc -p tsconfig.app.json --noEmit`: exit 0. `bun run lint`: exit 0.
  `bun run test`: 125 passed, 18 files. `bun run build`: exit 0.
  `git diff --check`: exit 0.
- Startup smoke test (separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API values,
  `timeout 60 dbus-run-session`): exit 124 (alive for 60 s), no panic.
- Not tested live with a real group. The installed `.deb` does not contain
  this change. Nothing committed.

## Assistant: "tasks created" notice closes (2026-12-13, ADR-0038)

- Owner report: after Create the "tasks were created" notice stayed in the
  chat. It now has a close (×) button and closes on its own after 7 s;
  closed notices stay closed while the app runs (also when the page is
  opened again). Frontend only: `apps/desktop/src/components/TaskAssistant.tsx`,
  `apps/desktop/src/lib/{assistant,assistant.test}.ts`,
  `apps/desktop/src/index.css`.
- `bunx tsc -p tsconfig.app.json --noEmit`: exit 0 (after moving two
  declarations above the effect that uses them). `bun run lint`: exit 0.
  `bun run test`: 126 passed. `bun run build`: exit 0. `git diff --check`:
  exit 0.
- No Rust, IPC or lifecycle change, so no new startup smoke test. Not checked
  by eye in the running window; the installed `.deb` needs a rebuild.
  Nothing committed.

## Assistant chat commands, step 1 (2026-12-13, ADR-0039)

- The owner proposed ADR-0039, the `/` command registry with risk levels. It
  is saved as `docs/adr/0039-assistant-chat-commands.md` with an
  implementation-status section. Step 1 of its implementation order is done.
- **Registry and parser:** in Rust (`assistant/commands.rs`): 15 commands
  with uz/ru aliases, `risk`, `needs_ai` and readiness. Unknown commands get
  up to three suggestions and no AI call.
- **Read commands:** `/help`, `/status`, `/tasks` and `/report` run in Rust
  without AI. Their messages and results stay out of the AI turns.
- **Automation commands:**
  - `/pause` and `/stop` act at once, even while the assistant is busy.
  - `/resume` shows a Yes/No confirmation, valid for 10 minutes.
  - All three call the existing IPC functions.
- **`/task` and `/mission`:** pass the text to the ADR-0038 chat, so the
  report and Create are still required. The other commands point to their
  page for now.
- **Key-like messages** (provider key prefixes, bot tokens, long mixed
  tokens) are blocked before any AI call and kept nowhere.
- **New IPC:** `assistant_confirm` and `assistant_commands`.
- **New event:** `runtime-status`, emitted by pause, resume and emergency
  stop, so the header updates after tray or chat changes.
- **Frontend:** a `/` autocomplete list (arrow keys, Enter/Tab, Escape) and
  the confirmation card.
- ADR-0034 amendment and AGENTS.md updated.
- **Files:**
  - `apps/desktop/src-tauri/src/assistant/{commands,mod}.rs`
  - `apps/desktop/src-tauri/src/lib.rs`
  - `apps/desktop/src/components/TaskAssistant.tsx`
  - `apps/desktop/src/App.tsx`
  - `apps/desktop/src/lib/{runtime,assistant,assistant.test}.ts`
  - `apps/desktop/src/lib/i18n/messages.ts`
  - `apps/desktop/src/index.css`
  - `docs/adr/0039-assistant-chat-commands.md`
  - `docs/adr/0034-conversation-tasks.md`
  - `AGENTS.md`
- **Checks:**
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0. The
    native-tdlib clippy was not rerun because the Telegram adapter did not
    change.
  - `cargo test --workspace`: exit 0; 278 passed, 0 failed, 2 ignored. The 6
    new tests are in `assistant::commands::tests`: parser, aliases,
    suggestions, registry risk and key detection.
  - `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  - `bun run lint`: exit 0.
  - `bun run test`: 129 passed, 18 files (3 new command-list tests).
  - `bun run build`: exit 0.
- **Startup smoke test:** separate `CARGO_TARGET_DIR`, scratch XDG dirs,
  `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty Telegram API values,
  `timeout 60 dbus-run-session`. Result: exit 124 (alive for 60 s), no
  panic.
- **Not done:**
  - The chat was not checked by eye in a running window.
  - Nothing was tested live.
  - The installed `.deb` does not contain this change.
  - Steps 2 and 3 of ADR-0039 are not started.
  - Nothing committed.

## Assistant chat commands, step 2 (2026-12-13, ADR-0039)

- **Owner decision:** `/pause` stays without confirmation. Step 2 started
  and done.
- **`/note`** shows, replaces or removes the note about a person. The name
  is matched to one-to-one chat titles; several matches give choice chips.
- **`/answers`** lists, adds (`add <q> = <a>`) and removes (`remove <n>`)
  entries of the owner answer list.
- **`/ai`:**
  - list (order, state, capacity, health);
  - `on`, `off`, `up`, `down` and `capacity <1-8>` after confirmation;
  - `test` runs at once;
  - keys and new connections stay in the protected form.
- **`/settings`:**
  - shows the current values;
  - notifications, tray, autostart, the auto-reply marker (turning it off
    is risk "people") and the delay (5–600 s) change after confirmation;
  - language and theme are applied by the window after Yes;
  - rate limits are fixed.
- **How changes are applied:**
  - Every change shows before → after and is applied only after Yes,
    through the existing IPC functions.
  - The "before" value is checked again at Yes; if it changed elsewhere,
    nothing is applied.
  - The confirmation card carries the risk level.
  - A new `runtime-settings` event refreshes the Settings page.
- **Files:**
  - `apps/desktop/src-tauri/src/assistant/{control,commands,mod}.rs`
  - `apps/desktop/src/components/TaskAssistant.tsx`
  - `apps/desktop/src/App.tsx`
  - `apps/desktop/src/lib/{runtime,assistant}.ts`
  - `apps/desktop/src/index.css`
  - `docs/adr/0039-assistant-chat-commands.md`
  - `docs/adr/0034-conversation-tasks.md`
- **Checks:**
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
  - `cargo test --workspace`: exit 0; 281 passed, 0 failed, 2 ignored (new:
    `ai_sub_commands_parse_without_ai`,
    `answer_and_setting_sub_commands_parse`, `notes_and_names_resolve`).
  - `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  - `bun run lint`: exit 0.
  - `bun run test`: 129 passed, 18 files.
  - `bun run build`: exit 0.
  - `git diff --check`: exit 0.
- **Startup smoke test** (same setup as step 1): exit 124 (alive for
  60 s), no panic.
- **Not done:**
  - There is no automated test for the apply-on-Yes path (it needs a Tauri
    app); it was not checked by eye.
  - Nothing was tested live.
  - The `.deb` does not contain this change.
  - Nothing committed.

## Assistant chat commands, step 3 (2026-12-13, ADR-0039 amendment 1)

- The owner added amendment 1 to ADR-0039: `/send`, notes about people,
  and convenience features, with a new 5-step order. The amendment is now in
  `docs/adr/0039-assistant-chat-commands.md`.
- **Step 3 is done, except the global shortcut:**
  - **Time parser** (`assistant/when.rs`), uz/ru/en: one-time, daily,
    weekly and hourly phrases, relative times, and the end of the month.
    "Every working day" is reported as not supported. A bare hour from 1 to
    7 asks morning or evening. Its reading of the latest owner message goes
    to the AI prompt.
  - **`@` picker:** new IPC `assistant_people`, `assistant_pick`,
    `assistant_unpick`. Picked chats resolve drafts, `/note` and `/alias`
    with no search. The AI sees only the token. Picks show as chips.
  - **`/alias`:** list, set and remove, with confirmation and a check that
    nothing changed meanwhile.
  - **Last choice:** the choice the owner made last time for a name is
    listed first in the choice card.
  - **Storage:** aliases and last choices are kept in
    `ai-connections.json` (`assistant` field), like the answer list.
  - **Tray:** a new "Open Assistant" item (`open-page` event).
- **Not done:**
  - The global shortcut needs `tauri-plugin-global-shortcut`, a new
    dependency awaiting owner approval.
  - The compact panel.
  - Conversation context (C3).
- **Files:**
  - `apps/desktop/src-tauri/src/assistant/{when,memory,people,control,commands,plan,mod}.rs`
  - `apps/desktop/src-tauri/src/{ai_connections,lib}.rs`
  - `apps/desktop/src/components/TaskAssistant.tsx`
  - `apps/desktop/src/App.tsx`
  - `apps/desktop/src/lib/{runtime,assistant,assistant.test}.ts`
  - `apps/desktop/src/lib/i18n/messages.ts`
  - `apps/desktop/src/index.css`
  - `docs/adr/0039-assistant-chat-commands.md`
  - `docs/adr/0034-conversation-tasks.md`
- **Checks:**
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
  - `cargo test --workspace`: exit 0; 289 passed, 0 failed, 2 ignored (8
    new tests: 3 time-parser table tests, 2 memory, 2 people, 1 alias
    parser).
  - `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  - `bun run lint`: exit 0.
  - `bun run test`: 131 passed, 18 files (2 new `@` picker tests).
  - `bun run build`: exit 0.
  - `git diff --check`: exit 0.
- **Startup smoke test** (same setup as before): exit 124 (alive for
  60 s), no panic.
- **Not checked:**
  - Not checked by eye.
  - The `@` search was not tried against a real Telegram account.
  - The `.deb` does not contain this change.
  - Nothing committed.

## Global shortcut and assistant step 4 (2026-12-14, ADR-0039)

- **Global shortcut:** the owner approved `tauri-plugin-global-shortcut` 2
  (2.4.1, official; X11 `global-hotkey` 0.8 on Linux).
  - New `RuntimeSettings.assistant_shortcut`, default `Ctrl+Space`; empty
    turns it off.
  - It can be set on the Settings page or with `/settings shortcut`. It is
    validated, re-registered on change and rolled back on failure.
  - At startup it is registered best effort.
  - It only shows the window on the Assistant page (input focused), the
    same as the tray item.
  - It may not work on pure Wayland; the session here is Wayland.
  - `set_runtime_settings` now also takes the `AppHandle` (an IPC signature
    change that the frontend does not see).
- **Step 4, notes about people:**
  - New `chat_note.rs`: structured fields as "Key: value" lines above the
    free text, so storage is unchanged; the free-text limit stays 1,000;
    fields and birthday formats are validated.
  - `/note` supports `+`, `=`, `-`, `draft` and `<field> <value|->`; the
    step-2 form still works.
  - Every change shows a before → after card with Save/Cancel, re-checked
    at Save.
  - Sensitive-looking notes get a warning.
  - The AI can propose a note change (new plan type `note`, parsed
    strictly); it never sees the current note.
- **Files:**
  - `apps/desktop/src-tauri/Cargo.toml` and `Cargo.lock`
  - `crates/wall-e-runtime/src/lifecycle.rs`
  - `apps/desktop/src-tauri/src/{lib,chat_note}.rs`
  - `apps/desktop/src-tauri/src/assistant/{commands,control,plan,mod}.rs`
  - `apps/desktop/src/App.tsx`
  - `apps/desktop/src/components/TaskAssistant.tsx`
  - `apps/desktop/src/lib/{status}.ts`
  - `apps/desktop/src/lib/i18n/messages.ts`
  - `apps/desktop/src/index.css`
  - `docs/adr/0039-assistant-chat-commands.md`
  - `docs/adr/0034-conversation-tasks.md`
- **Checks:**
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
  - `cargo test --workspace`: exit 0; 293 passed, 0 failed, 2 ignored. New
    tests: 4 in `chat_note`; `parse_note` cases; note proposals in
    `plans_are_parsed_strictly`; the shortcut setting parser. One run first
    failed (`Aziz: -` kept the colon in the name); this was fixed and
    rerun.
  - `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  - `bun run lint`: exit 0.
  - `bun run test`: 131 passed.
  - `bun run build`: exit 0.
- **Startup smoke test** (same setup as before; the shortcut is registered
  at startup): exit 124 (alive for 60 s), no panic.
- **Not checked:**
  - Not checked by eye.
  - The shortcut was not pressed.
  - Nothing was tested live.
  - The `.deb` does not contain this change.
  - Nothing committed.

## Assistant step 5: `/send`, `/auto`, `/tasks` actions, history (2026-12-14, ADR-0039)

- **Owner decision:** the `/send` defaults are confirmed: verbatim text has
  no "WALL-E:" marker, and the hold before sending is 10 s with Cancel.
- **What changed:**
  - `/send` (`/yubor`): a preview card, then Confirm. The message is held
    for 10 s with Cancel. At send time the automation gate, the
    chat-account check and the shared rate limit are checked again, then
    the text goes through the Chats page send path. A per-message key
    makes it send once; Retry uses the same key. A time in the command is
    refused (later sending is not implemented).
  - `/auto` (`/avto`): reads and changes a chat's AI mode and the
    auto-reply and reply-to-everyone switches through the existing IPC.
  - `/tasks` (`/vazifalar`): the list is numbered; `on`, `off`, `run` and
    `delete` act by number or name. Delete is destructive: the red button
    works after 3 s, and Rust also refuses earlier.
  - History: every chat command is written to the existing SQLCipher
    `audit_events` table (command, risk, IDs, result; no texts). Rows are
    pruned after 30 days and shown on the Assistant's History tab. New
    storage methods `list_audit_events` and `prune_audit_events`; no
    migration.
  - Housekeeping: the wrong-ID confirmation no longer drops the pending
    card. "Start over" and Create keep a held message.
- **Files:**
  - `crates/wall-e-storage/src/{lib,repositories}.rs`
  - `apps/desktop/src-tauri/src/lib.rs`
  - `apps/desktop/src-tauri/src/assistant/{audit,outgoing}.rs` (new)
  - `apps/desktop/src-tauri/src/assistant/{commands,control,mod}.rs`
  - `apps/desktop/src/components/TaskAssistant.tsx`
  - `apps/desktop/src/lib/{runtime,assistant,assistant.test}.ts`
  - `apps/desktop/src/lib/i18n/messages.ts`
  - `apps/desktop/src/index.css`
  - `docs/adr/0039-assistant-chat-commands.md`
  - `docs/adr/0034-conversation-tasks.md`
  - `AGENTS.md`
- **Checks:**
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
  - `cargo test --workspace`: exit 0; 302 passed, 0 failed, 2 ignored.
    The new tests are:
    - the `/send`, `/auto` and `/tasks` parsers;
    - the held-send state machine (once only, Cancel, Retry with the same
      key) and the text check;
    - history reason and timestamp formatting;
    - the storage test for listing and pruning by prefix.
  - `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
  - `bun run lint`: exit 0.
  - `bun run test`: 134 passed.
  - `bun run build`: exit 0.
  - `git diff --check`: exit 0.
- **Startup smoke test:**
  - The debug binary from the project `target` directory was run with
    scratch XDG directories, Telegram authorization off and empty API
    values, under `timeout 60 dbus-run-session`.
  - Result: exit 124 (alive for 60 s), no panic.
  - The earlier scratch build directory was deleted because the disk was
    full.
- **Not checked:**
  - Not checked by eye.
  - Nothing was sent live.
  - The `.deb` does not contain this change.
  - Nothing was committed.
- **Not done:** see ADR-0039, "Implementation status (step 5)":
  - AI-written `/send` text;
  - later sending;
  - delete for both;
  - a configurable hold;
  - delivered status;
  - the step-by-step form without AI;
  - conversation context;
  - the compact panel.

## Instagram login and one chat list (ADR-0040)

- **Date:** 2026-12-14
- **What changed:**
  - New crate `adapters/instagram` (official Instagram API with Instagram
    Login): sign-in helpers, token refresh rule, 24-hour reply window,
    typed errors, cached conversation/message client.
  - Desktop `src-tauri/src/instagram.rs`: `get_instagram_status`,
    `save_instagram_app_settings`, `start_instagram_login`,
    `finish_instagram_login`, `save_instagram_token`, `logout_instagram`,
    `get_instagram_chats`, `get_instagram_messages`, `send_instagram_message`.
    App secret and token only in the OS keyring.
  - Telegram chats carry `last_activity_unix` (TDLib `last_message.date`),
    exposed to the UI as `last_activity_ms`.
  - Chats page: Telegram (all accounts) and Instagram chats in one list,
    newest first, filters All / Telegram / Instagram, platform tags.
    Accounts page: Instagram panel (app settings, browser sign-in, token
    fallback, sign-out).
  - uz/ru translations for all new text.
- **Checks** (run in a separate build environment with the staged sources;
  not on the owner's machine):
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy -p wall-e-desktop -p wall-e-adapter-telegram
    -p wall-e-adapter-instagram --all-targets -- -D warnings`: exit 0.
  - `cargo test -p wall-e-adapter-instagram -p wall-e-adapter-telegram
    -p wall-e-desktop`: exit 0 (instagram 13, telegram 62, desktop 148
    passed); `--features native-tdlib` chat parser test passed.
  - `tsc -p tsconfig.app.json --noEmit`: exit 0.
  - `eslint .`: exit 0.
  - `vitest run`: 27 passed in the 4 test files that were available there
    (the full suite was not run).
  - `vite build`: exit 0.
- **Startup smoke test:** debug binary with scratch XDG directories under
  `xvfb-run dbus-run-session timeout 30`: exit 124 (alive for 30 s), no
  panic.
- **Screens checked by eye** with mocked IPC data: Chats (merged list,
  Instagram and Telegram conversation) and the Instagram panel (connected and
  sign-in states).
- **Not checked:**
  - No live Instagram call was made (owner setup, step 1, is pending).
  - `cargo test --workspace` and the full `bun run test` were not run.
  - Nothing was committed.

## Instagram for self-hosted users: Unified Login and setup guide (ADR-0041)

- **Date:** 2026-12-14
- **Meta documentation checked:**
  - Pages read on 2026-12-14: migration guide, overview, App Review, Unified
    Login get started, authentication, permissions, eligibility and
    troubleshooting, the Facebook Login for Business manual flow, and the
    Instagram Login conversations and messaging pages.
  - The URLs and the facts relied on are listed in ADR-0041.
  - Meta publishes no separate Unified Login messaging reference. The
    response shapes on `graph.facebook.com` follow the migration guide ("Most
    request bodies stay the same"); the live checklist must confirm them.
- **What changed:**
  - **ADR-0041 (proposed):**
    - every user brings their own Meta app;
    - two setups: `instagram_login` (default) and `unified_login`;
    - no token refresh for Unified Login;
    - setups are never mixed.
    ADR-0040 links to it.
  - **`adapters/instagram`:**
    - `SetupKind`;
    - the trait is split into `InstagramTransport` (data, now passes the
      account ID), `InstagramLoginAuth` and `UnifiedLoginAuth`;
    - new `ReqwestUnifiedTransport`: Facebook Login for Business code
      exchange with the Meta app ID and secret, then
      `/me/assigned_instagram_accounts` and
      `graph.facebook.com/v27.0/{ig-user-id}/conversations|messages`;
    - new helpers: `unified_authorize_url` (`config_id`, `state`,
      `prompt=login`), `validate_config_id`, `parse_unified_token`,
      `parse_assigned_accounts`;
    - `InstagramClient` accepts a trait object.
  - **Desktop `instagram.rs`:**
    - `instagram.json` gains `setup`, `meta_app_id` and `config_id`. Old
      files load as Instagram Login.
    - The account record stores its setup, an optional expiry and the
      shared accounts.
    - The Meta app secret has its own keyring key
      (`instagram:meta-app:secret`).
    - New commands: `set_instagram_setup` (switching signs out) and
      `select_instagram_account`.
    - Sign-in and the token fallback work for both setups.
    - The cache is replaced on a setup or account change.
  - **UI:** the Instagram panel is a five-step setup guide:
    - steps: account type, Meta app and setup choice, tester, login
      settings, IDs and sign-in;
    - only the fields of the chosen setup are shown;
    - "Done" ticks are kept in `localStorage` with try/catch;
    - every step links to the official Meta page;
    - an account picker appears when several accounts are shared;
    - new texts and Rust error strings are in en/uz/ru, and three unused
      keys were removed.
  - **Docs:** new `docs/INSTAGRAM_SETUP.md` and a "Connecting Instagram"
    section in `README.md`.
- **Checks** (owner's machine, after the final code):
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
  - `cargo test --workspace`: exit 0; 328 passed, 0 failed, 2 ignored.
    - Instagram adapter: 21 (8 new).
    - Desktop: 153 (5 new Instagram tests).
  - In `apps/desktop`:
    - `bunx tsc -p tsconfig.app.json --noEmit`: exit 0.
    - `bun run lint`: exit 0.
    - `bun run test`: exit 0; 20 files, 143 tests passed. This includes the
      new `instagramSetup.test.ts`.
    - `bun run build`: exit 0.
- **Startup smoke test:**
  - Binary: `target/debug/wall-e-desktop`, built after the change; it
    contains `set_instagram_setup`.
  - Environment: scratch XDG directories (`XDG_RUNTIME_DIR` mode 700),
    `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=0`, empty `TELEGRAM_API_ID` and
    `TELEGRAM_API_HASH`, `RUST_BACKTRACE=1`.
  - Command: `timeout 60 dbus-run-session -- target/debug/wall-e-desktop`.
  - Result: exit 124 (alive for 60 s), 0 panic lines in the log.
- **Not checked:**
  - No live Meta call was made.
  - The setup guide was not checked by eye.
  - The `.deb` was not rebuilt.
  - Nothing was committed.
  - The HTTP calls of both transports have no offline test. Their URL
    builders and parsers are tested.

## Meta platforms removed (ADR-0042)

- **Date:** 2026-12-14
- **Owner decision:** Instagram and other Meta platforms are out of scope;
  ADR-0040 and ADR-0041 are withdrawn.
- **Removed:**
  - crate `adapters/instagram` (workspace member, `Cargo.lock` entry);
  - `apps/desktop/src-tauri/src/instagram.rs` and its 11 commands;
  - `components/Instagram.tsx`, `lib/unifiedChats.ts`,
    `lib/instagramSetup.ts` and their tests;
  - Instagram types and calls in `lib/runtime.ts`, Instagram and WhatsApp
    strings in `messages.ts`, Instagram/WhatsApp styles in `index.css`;
  - WhatsApp and Instagram cards on the Accounts page;
  - `Platform::Whatsapp` and `Platform::Instagram` (`SUPPORTED_PLATFORMS` is now
    Telegram, Viber, MAX, Mock);
  - `docs/INSTAGRAM_SETUP.md` and the README section.
- **Reverted:** the Chats page is back to the per-account Telegram view; the
  `last_activity_unix` field added to Telegram chats for the merged list was
  removed again.
- **Kept:** the Nord dark palette and everything not related to Meta.
- **Checks** (separate build environment with the staged sources):
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy -p wall-e-desktop -p wall-e-adapter-telegram -p wall-e-core
    -p wall-e-runtime -p wall-e-storage --all-targets --locked -- -D warnings`:
    exit 0.
  - `cargo test --locked -p wall-e-adapter-telegram -p wall-e-core
    -p wall-e-runtime -p wall-e-desktop`: exit 0 (telegram 62, core 13,
    runtime 16, desktop 148 passed).
  - `tsc -p tsconfig.app.json --noEmit`, `eslint .`, `vite build`: exit 0;
    `vitest run`: 23 passed in the 3 test files available there.
  - Startup smoke test: debug binary under Xvfb and `dbus-run-session`,
    `timeout 30`: exit 124, no panic.
- **Not checked:** `cargo test --workspace` and the full `bun run test` were
  not run; the owner deletes the removed files on the machine.

## Assistant answers from a built-in user guide (ADR-0043)

- **Date:** 2026-12-14
- **What changed:**
  - `apps/desktop/src-tauri/guide/{en,uz,ru}.md`: 18 guide topics with the
    exact page and button names of each language.
  - `assistant/guide.rs`: topic metadata (pages, commands, weighted word
    stems), local selection of at most two sections per message, `/help`
    text, coverage tests.
  - `assistant/plan.rs`: the prompt is split into a short base guide and the
    task-form rules; the task rules and draft state are sent only when the
    message may be about tasks; picked sections go inside `<guide>`;
    suggested `/commands` must exist and must not look like secrets.
  - `assistant/mod.rs`: `/help <topic or question>` shows guide sections
    without AI; with no AI connection a plain question still gets the
    matching sections.
  - Assistant: new starter example "How do I connect my Telegram account?"
    (en/uz/ru).
- **Checks** (separate build environment with the staged sources):
  - `cargo fmt --all -- --check`: exit 0.
  - `cargo clippy -p wall-e-desktop -p wall-e-adapter-telegram -p wall-e-core
    -p wall-e-runtime --all-targets --locked -- -D warnings`: exit 0.
  - `cargo test --locked -p wall-e-desktop`: 159 passed (11 new: guide
    coverage and selection, prompt size, guide tag, suggested commands).
  - `tsc -p tsconfig.app.json --noEmit`, `eslint .`, `vite build`: exit 0;
    `vitest run`: 36 passed in the 4 test files available there.
  - Startup smoke test under Xvfb and `dbus-run-session`, `timeout 30`:
    exit 124, no panic.
- **Not checked:** no live AI call was made; answer quality must be tried in
  the app. `cargo test --workspace` and the full `bun run test` were not run.

## Assistant: "write to X" sends now (ADR-0043 amendment 1)

- **Date:** 2026-12-14
- **Problem (owner):** "Jamshid Jo'raga ... yozib yubor" became a task in
  notification mode; the message arrived about 11 hours later.
- **Change:** reply type `send` in `assistant/plan.rs` (always-present rule:
  messages to send now never become tasks or notifications; ask when the
  content is unknown); `control::propose_send` shows the `/send` card with
  the AI-written text (marker per setting); the task rules restrict
  `notification` to the owner's own desktop reminders. Guide "chats" topic
  updated in en/uz/ru.
- **Checks:** `cargo fmt --all -- --check`, `cargo clippy -p wall-e-desktop
  --all-targets --locked -- -D warnings`: exit 0; `cargo test --locked -p
  wall-e-desktop`: 161 passed (2 new). Startup smoke test: exit 124, no
  panic.
- **Not checked:** no live AI or Telegram call; try it in the app.

## Windows installer workflow (ADR-0044)

- **Date:** 2026-12-14
- **What changed:** `.github/workflows/windows-installer.yml` (manual run on
  `windows-2022`: TDLib from the pinned commit via vcpkg and cached, NSIS
  build with the Telegram API values from repository secrets, installer
  uploaded only inside a password-protected 7z for 3 days);
  `apps/desktop/src-tauri/tauri.windows.conf.json` (NSIS per-user install,
  WebView2 bootstrapper, `tdlib/tdjson.dll` plus OpenSSL, zlib and Visual C++
  runtime DLLs next to the executable); `docs/WINDOWS_INSTALLER.md`.
- **Checks:** the merged `tauri.conf.json` + `tauri.windows.conf.json`
  validates against the Tauri CLI 2.13.0 config schema; the workflow file
  parses as YAML.
- **Not checked:** the workflow has not run yet; nothing has been built or
  started on Windows. The first run and the first install are the test.
