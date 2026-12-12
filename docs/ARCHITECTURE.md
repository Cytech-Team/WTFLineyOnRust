# WTF Liney on Rust — Architecture

Status: M2 implementation. The pure Rust GTK4/libadwaita shell renders cached
chats and messages, QR login is wired through line-rs, and the SQLite cache is
the first paint. Sending is outbox-first with retry, polling listen receives
new messages, and opening a chat marks it read. Live account verification and
LEGY push are next.

## Decision: pure Rust GTK rewrite

The UI must be rewritten, not embedded. Tauri and React reuse were rejected
because they keep a webview and JavaScript. This client is native Rust:

- GTK4 + libadwaita for the window, widgets, accessibility and theming.
- CSS tuned to Liney's palette, spacing, radii and typography.
- line-rs for login, E2EE, Talk/OpenChat, push and media.
- SQLite (rusqlite) as the local source of truth.

Pixel-level parity is a visual-QA process: every screen is compared against
the Electron Liney window and adjusted until it feels the same. The shell in
M0 establishes the layout, palette and widget vocabulary.

## Process model

```text
┌──────────────────── GTK main thread ────────────────────┐
│ ApplicationWindow · navigation rail · chat list          │
│ conversation · composer · dialogs · settings             │
│        │ commands (async-channel)   ▲ CoreEvent          │
│        ▼                            │                    │
│   CoreHandle ───────────────────────┘                    │
└───────────────┬──────────────────────────────────────────┘
                │
        ┌───────▼────────┐
        │ Tokio runtime  │  line-rs (LEGY push, Talk, OBS)
        │ + SQLite actor │  rusqlite writes on one thread
        └────────────────┘
```

- No network or database I/O on the GTK thread.
- A dedicated Tokio runtime owns line-rs; SQLite runs through one blocking
  actor so `rusqlite` is never shared across threads.
- Events are normalized and persisted before the UI model changes.
- The UI is cache-first: local rows render before the session is restored.

## Crates

### `liney-gtk` (product)

- `main.rs`: application, CSS provider, window, navigation rail, QR login,
  chat list, conversation and composer.
- Qt-free and webview-free. The GTK thread owns widgets; a core runtime
  thread owns line-rs and SQLite and communicates through commands/events.
- Next: send/receive, outbox UI, settings, virtualized message list for very
  large histories.
- The design language lives in `resources/style.css`: dark surfaces
  (`#101318`/`#15191f`/`#1b2026`), green accent `#20c96e`, 12-16px radii,
  10-23px type scale.

### `liney-core`

- `paths`: XDG directories, 0700 permissions, never Liney's data dir.
- `session`: line-rs `Device`, `FileStorage`, QR login, refresh-token restore.
- `runtime`: dedicated Tokio thread, command/event bridge, cache-first startup.
- `line_api`: message-box chat listing, group/friend resolution, message fetch and send mapping.
- `storage`: SQLite schema/migrations (accounts, chats, messages, outbox,
  media_cache, sync_state).
- `sync`: push health, polling fallback, delta sync, read state.
- `outbox`: persist-before-send, optimistic local ids, retries.
- `media`: lazy OBS download/decrypt, bounded disk cache.
- `events`/`models`/`settings`: DTOs and normalized events.

## UI structure

- **Navigation rail:** brand, Chat, Friends, OpenChat, Calls, unread, Settings.
- **Chat list:** header, search entry, filter chips, rows with avatar,
  preview, time and unread badge; single selection.
- **Conversation:** header with avatar/name/status/actions, date dividers,
  message bubbles with sender and time, composer with attach/image/emoji and
  send.
- **Login:** QR/email tabs, usage warning, QR generation state — next.
- **Settings:** theme, notifications, storage, session — next.

## Data and security

- SQLite WAL; one transaction per event batch; indexes on
  `(account_id, chat_id, created_time DESC, id DESC)`.
- line-rs session JSON 0600 in a 0700 data dir; keyring sealing later.
- No raw payloads, QR data, tokens or profile dumps in logs.
- Separate app id/desktop file/data dir from the Electron Liney.

## Porting milestones

- **M0:** GTK shell, palette, chat list, conversation, composer, mock data.
- **M1 (this commit):** QR login via line-rs, cache-first chat list and
  read-only message history from SQLite, real branding.
- **M2 (this branch):** send/receive, outbox retries, read state and polling
  delta sync. LEGY push and the composer's richer inputs are M3.
- **M3:** LEGY push, polling fallback, media/stickers, notifications.
- **M4:** settings, packaging (Flatpak first), release CI.

## Calls: the parity gap

line-rs exposes no 1:1 call transport. Electron Liney has working voice calls
and experimental video calls. True 100% feature parity therefore needs one of:

1. line-rs publishes a call transport (track upstream), or
2. Liney implements the call stack in Rust, or
3. calls remain a documented exception.

The UI will disable call controls until the core reports them available.

## Risks

- line-rs is young; pin its revision and keep the adapter small.
- Unofficial clients can be restricted by LINE; test with a disposable account.
- GTK pixel parity needs repeated visual comparison, not a one-shot rewrite.
