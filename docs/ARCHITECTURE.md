# WTF Liney on Rust — Architecture

Status: scaffold. This document fixes the shape of the client before feature
work starts. It is deliberately separate from the Electron Liney repository.

## Why a separate client

The Electron build already owns a LINE session in `~/.local/share/liney`. A
second process using the same refresh token can rotate it and log the first
client out, and both would fight over the same single-instance lock. The Rust
client therefore:

- uses its own app id, data directory and session file;
- logs in independently (its own QR/email session);
- never reads Liney's SQLite database or session;
- can run side by side with the Electron app for comparison and testing.

## Goals

- Native Linux desktop client with the same product direction as Liney:
  cache-first startup, LINE push as the live transport, lazy media, offline
  outbox.
- Small dependency surface: GTK4/libadwaita on the system, Rust for everything
  else, line-rs for the LINE protocol.
- One process, one data directory, deterministic tests for the core.

Non-goals for the first milestones:

- Calls (line-rs has no call transport), Voom, LIFF, themed chat and albums.
- Feature parity with the Electron client.
- Sharing a session or database with the Electron build.

## Stack decision

| Option | Result |
|---|---|
| GTK4 + libadwaita (chosen) | Native Linux look, system theme, mature accessibility, packages cleanly as Flatpak/DEB/RPM. Adds C development dependencies. |
| iced / egui | Pure Rust and easy to build, but a custom widget language and weaker desktop integration; more work to look native. |
| TUI | Fastest protocol spike, not a usable desktop product. |

GTK4 + libadwaita is chosen because the product target is Linux desktop, the
toolkit is already present on typical desktops, and line-rs (used by LAAB on
Tauri) has a proven protocol layer independent of the UI toolkit.

## Process and threading model

```text
┌──────────────────────────── GTK main thread ────────────────────────────┐
│ libadwaita window · list models · composer · settings                    │
│        │ commands (async-channel)          ▲ CoreEvent                   │
│        ▼                                   │                             │
│  CoreHandle ──────────────────────────────┐│                             │
└───────────────┬───────────────────────────┼┴─────────────────────────────┘
                │                           │
      ┌─────────▼─────────┐       ┌─────────┴─────────┐
      │ Tokio runtime      │       │ event bridge      │
      │ (dedicated thread) │──────▶│ glib MainContext  │
      └─────────┬─────────┘       └───────────────────┘
                │
   ┌────────────┼─────────────┬──────────────┬──────────────┐
   ▼            ▼             ▼              ▼              ▼
line-rs      sync actor    SQLite actor   outbox actor   media actor
(LEGY push)  (delta/poll)  (rusqlite)     (retry)        (OBS cache)
```

- The UI never performs network or database I/O on the GTK thread. It sends
  commands to `CoreHandle` and renders `CoreEvent` values on the main context.
- A dedicated Tokio runtime owns line-rs. SQLite runs through one blocking
  actor so `rusqlite` is never shared across threads.
- `glib::MainContext::spawn_local` (or an `async-channel` + `glib::idle_add_local`)
  delivers events to widgets; no polling in the UI.

## Crates

### `liney-core`

- `paths`: XDG directories, 0700 permissions, no shared state with Liney.
- `session`: line-rs `Device`, `FileStorage`, QR/email login, token restore.
- `storage`: SQLite schema and migrations; the source of truth for chats,
  messages, outbox, media and sync cursors.
- `sync`: push health, polling fallback, delta sync, read state.
- `outbox`: persist-before-send, optimistic local id, retry and ACK reconcile.
- `media`: lazy OBS download/decrypt and a bounded on-disk cache.
- `events`: normalized `CoreEvent` values consumed by the shell.
- `settings`: theme and device preferences.
- `models`: chat/message/outbox DTOs shared with the UI.

### `liney-gtk`

- `liney-gtk` binary, `adw::Application`, window shell, navigation.
- Chat list (`gtk::ListView`) and message list (`gtk::ListView` or a virtualized
  custom list) backed by `gio::ListStore`.
- Composer, outbox indicators, login page, settings dialog.
- The UI only depends on `liney-core` types and the command/event channel.

## Data model

SQLite tables (first migration):

- `accounts`: account id, display name, last profile refresh.
- `chats`: id, kind (dm/group/openchat), name, avatar, preview, unread,
  last_message_time, history_state.
- `messages`: id, chat_id, sender, text, content_type, created_time, is_mine,
  sent, raw_json (redacted/optional), updated_at.
- `outbox`: local_id, chat_id, text, state, attempts, timestamps.
- `media_cache`: cache key, path, size, accessed_at; pruning by age and size.
- `sync_state`: per-account cursors and transport status.

Indexes follow the render queries: `messages(account_id, chat_id, created_time DESC, id DESC)`.
FTS5 is not needed for the first version; it is an option for in-chat search.

## Startup and sync

```text
process start
  → read settings
  → open SQLite and render cached chats
  → restore line-rs session in the background
  → connect LEGY push
  → bounded delta sync for the visible chat / unread chats
  → normalize events, commit one SQLite transaction, update the list model
```

- Push is primary. If push fails or goes stale, polling starts after a delay;
  it stops as soon as push is healthy again.
- Full sync is a manual maintenance operation and never runs at startup.
- Each incoming event is normalized and persisted before the UI is notified.
- The outbox is the only path for sends; a failed send stays visible and
  retryable.

## Auth, E2EE and secrets

- line-rs owns the protocol and Letter Sealing. The app never re-implements
  crypto.
- Session JSON is written 0600 inside a 0700 data directory. If the platform
  keyring is available, the session blob is additionally sealed with
  `secret-service`; the fallback is a private file, never plaintext in logs.
- No raw message payloads, tokens, QR data or profile dumps in logs. Logging
  is structured and redacted by default.
- The QR/email login UI shows exactly what is sent and never stores a password.

## UI outline

- Login: QR code / email+password, clear LINE account warning.
- Main: three-pane layout (navigation rail, chat list, conversation) or a
  two-pane adaptive layout; libadwaita `NavigationSplitView` is a candidate.
- Chat list: avatar, name, preview, time, unread; right-click for pin/mute/hide
  later.
- Conversation: virtualized messages, date dividers, sender labels, reply
  references, stickers/media, composer with outbox state.
- Settings: theme, notifications, media cache, session/logout.

## Packaging

- Flatpak is the primary target (org.gnome.Platform runtime, `dev.cytechteam.wtf-liney`).
- AppImage is a portable fallback; DEB/RPM/AUR for convenience.
- Do not reuse Liney's app id or data directory. A separate desktop file and
  icon set are required.
- Release artifacts are built in CI with `cargo build --locked` and a pinned
  line-rs revision.

## Testing

- `liney-core`: unit tests for paths, schema/migrations, outbox state machine,
  sync policy and redaction.
- Protocol: line-rs is tested upstream; this repo adds adapter tests with a
  fake transport trait and a disposable test account for live checks.
- UI: GTK smoke test under `xvfb-run` (window opens, login page renders, no
  panics).
- CI: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`,
  `cargo build --release`, package smoke.

## Milestones

- **M0 — scaffold (this commit):** workspace, GTK window, architecture,
  line-rs pinned, CI skeleton.
- **M1 — login + chat list:** QR/email login, session restore, cached chat list,
  read-only message list.
- **M2 — send + cache:** SQLite persistence, outbox, send text, unread/read
  state, delta sync.
- **M3 — live transport + media:** LEGY push, polling fallback, avatars and
  image stickers, lazy media cache.
- **M4 — desktop polish + packaging:** settings, notifications, Flatpak/AppImage,
  DEB/RPM, release CI.

## Risks

- **line-rs maturity:** young project (one star, used by LAAB) and changing
  API. Pin a revision and keep the adapter small; do not spread line-rs types
  into the UI.
- **LINE protocol/ToS:** unofficial clients can be restricted. Test with a
  disposable account.
- **No calls in line-rs:** voice/video calls are out of scope until upstream
  ships a call transport.
- **GTK dependency:** Flatpak solves runtime packaging; CI must install the
  development headers.
- **Session conflict:** never point this app at Liney's data directory or
  session file. Enforce via the derived XDG path and a startup assertion.
