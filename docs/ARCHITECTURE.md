# WTF Liney on Rust — Architecture

Status: M0 scaffold. The Tauri shell launches and renders the exact production
Liney React UI (login screen verified under Xvfb). The engine is a stub that
grows into the Rust core.

## The fidelity decision

"Looks and feels the same" rules out rewriting the UI in a different toolkit.
GTK4/libadwaita was scaffolded first, but every widget, spacing rule and motion
detail would have to be recreated; the result would never be 100% identical.

The chosen path:

- **UI:** the existing Liney React bundle, unchanged.
- **Shell:** Tauri 2 (Rust + WebKitGTK).
- **Engine:** Rust (line-rs), behind the same RPC contract the UI already uses.
- **Bridge:** a small JS shim implements `window.lineyDesktop` (the Electron
  preload surface) on top of Tauri commands.

The React code therefore renders exactly as it does in Electron, while the
Electron main process, Node worker and Node engine are replaced by Rust.

## Why a separate application

- Own app id: `dev.cytechteam.wtf-liney`.
- Own data directory: `~/.local/share/wtf-liney`.
- Own LINE session; never reads or writes Liney's SQLite/session.
- No shared single-instance lock, so both apps can run side by side.

## Process model

```text
┌───────────────── Tauri process ─────────────────┐
│ WebKitGTK webview                                │
│   exact Liney React UI                           │
│   window.lineyDesktop  (JS bridge)               │
│        │ invoke commands        ▲ listen events  │
│        ▼                        │                │
│ Tauri command layer ────────────┘                │
│        │                                         │
│        ▼                                         │
│ liney-core (Rust)                                │
│   session · SQLite · sync · outbox · media       │
│   line-rs (LEGY push, Talk, E2EE, OBS)           │
└───────────────────────────────────────────────────┘
```

The webview never gets Node or filesystem access; it only sees the narrow
bridge contract. The Rust side owns credentials, the database and network.

## Bridge contract (UI unchanged)

| `window.lineyDesktop` | Tauri command |
|---|---|
| `start()` | `engine_start` |
| `request(method, params, timeout)` | `engine_request` |
| `stop()` | `engine_stop` |
| `invoke(command, args)` | `desktop_command` |
| `openDialog(options)` | `open_dialog` |
| `window(cmd, label, options)` | `window_command` |
| `emit(label, name, payload)` | `desktop_emit` |
| `onEngine(cb)` | Tauri event `liney:engine:event` |
| `onEvent(cb)` | Tauri event `liney:desktop:event` |
| `pathForFile(file)` | Tauri drag/drop path (TODO) |

`scripts/tauri-bridge.js` installs this object before the React bundle runs.
Event payloads keep the Electron shapes (`{type, ...}` for engine events,
`{name, payload}` for desktop events), so the UI's reducers stay untouched.

## Crates

### `crates/liney-core`

- `paths`: XDG dirs, 0700 permissions, no shared state with Liney.
- `session`: line-rs `Device`, `FileStorage`, QR/email login, restore.
- `storage`: SQLite schema/migrations; source of truth for UI state.
- `sync`: push health, polling fallback, delta sync, read state.
- `outbox`: persist-before-send, optimistic local ids, ACK reconciliation.
- `media`: lazy OBS download/decrypt, bounded disk cache.
- `events`: normalized `CoreEvent` values.
- `models` / `settings`: DTOs and preferences.

### `src-tauri`

- Tauri builder, window config, capabilities.
- Command layer translating the bridge calls into `liney-core` work.
- Event forwarding from Rust to the webview.
- Window title mirroring `document.title` so the native title matches Liney.

### `crates/liney-gtk`

An earlier native GTK4 reference spike. It is **not** the product; it exists to
compare native behaviour and is not part of the port path.

## Porting plan

The UI is already final. Work proceeds engine-first, method by method, with the
Electron engine's RPC semantics as the contract:

1. **Auth:** `auth.reconnect`, `auth.qr.start`, `auth.pin`, `auth.password.start`,
   `auth.logout`, `auth.ready` events. line-rs provides QR/email/token login.
2. **Chat list:** `chats.list`, `friends.list`, `openchat.list`,
   `chat.local_flags`, `chat.official_accounts`; cache-first, then delta.
3. **Messages:** `message.list`, `message.history`, `message.read_state`,
   `message.send`, `message.react`, `message.unsend`, `message.delete_for_me`.
4. **Media/stickers:** `media.preview`, `media.send`, sticker and emoji
   catalogues, lazy thumbnails.
5. **Live sync:** line-rs LEGY push events → normalized DB rows → events.
6. **Settings/updates:** settings persistence, update checks per package type.
7. **Calls:** see the parity gap below.

Every method is implemented in Rust and verified against the same UI; the
bridge contract does not change.

## Feature parity gap: calls

line-rs currently exposes no 1:1 call transport. The Electron Liney has working
voice calls and experimental video calls. A Rust port cannot be 100%
feature-identical until one of these happens:

1. line-rs publishes a call transport (preferred; track upstream), or
2. Liney implements the call stack in Rust (large, protocol-heavy), or
3. the port keeps a deliberate, documented exception for calls.

The UI already hides/disables what the engine reports as unavailable, so the
port will degrade visibly only in the call feature until this is resolved.
This is the one known blocker to true 100% parity.

## Data, security and packaging

- SQLite (WAL) for chats/messages/outbox/media/sync cursors.
- line-rs session JSON 0600 inside a 0700 data dir; keyring sealing later.
- No raw payloads, QR data, tokens or profile dumps in logs.
- Flatpak first, then AppImage/DEB/RPM; separate app id and desktop file.
- Tests: core unit tests, bridge contract tests, GTK/WebKit smoke under Xvfb,
  live checks with a disposable account.

## Milestones

- **M0 (this commit):** Tauri shell, exact React UI, bridge, login screen.
- **M1:** auth + chat list + read messages from SQLite.
- **M2:** send/receive, outbox, media.
- **M3:** push/polling parity, notifications, settings.
- **M4:** packaging + release CI.
- **Calls:** blocked on line-rs upstream (or a separate Rust call stack).
