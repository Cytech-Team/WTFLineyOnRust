# M1 — line-rs wiring, QR login, cached chats and messages

Spec: `docs/ARCHITECTURE.md` (M1). Branch: `feat/m1-runtime`.

## Global constraints

- No network or SQLite I/O on the GTK thread.
- The GTK thread owns widgets only; a Tokio runtime thread owns line-rs and SQLite.
- Cache-first: cached chats/messages render before session restore or network sync.
- Own data directory only (`~/.local/share/wtf-liney`), never Liney's Electron data.
- No raw tokens, QR URLs or private message bodies in logs.
- Keep the UI language and layout close to the Electron Liney shell.

## Tasks

### Task 1: Repository and DTOs

- Change `Message.content_type` to the line-rs content-type name (`String`).
- Add `Account` DTO and storage methods:
  - `set_account`, `last_account_id`
  - `replace_chats`, `load_chats`
  - `upsert_messages`, `load_messages`
- Tests: temp-file SQLite roundtrip, replace/load order, account lookup.

### Task 2: Core runtime and event bridge

- Add `CoreCommand` / `CoreEvent` variants for QR, auth, chats, messages.
- `CoreHandle::spawn()` creates a current-thread Tokio runtime on a named thread,
  opens paths + DB, emits cached chats, restores the session, and serves commands.
- The GTK crate gets the event receiver and a command sender.
- Tests: cached-chats event is emitted before any network attempt; shutdown exits.

### Task 3: Session restore and QR login

- `session::restore`: create a `BaseClient` with `FileStorage`; try the stored access
  token, then `try_refresh_token()`, then `ready()`; return a `Client`.
- `session::login_with_qr`: line-rs `login_with_qr` with callbacks forwarding QR URL
  and PIN to `CoreEvent`.
- Persist the access token in a private file; save the refresh token through
  `FileStorage`. Never log either.
- Tests: token file permissions and roundtrip; invalid token restore fails cleanly.

### Task 4: Chat and message sync

- `line_api::fetch_chats`: `getMessageBoxes` (unread count + last message) plus
  groups (`fetch_joined_chats`), friends (`fetch_users`), and per-id fallback
  (`get_chat` / `get_user`). Map to `Chat`; sort by last message time.
- `line_api::fetch_messages`: `get_chat(chat_id).fetch_messages(limit)`, map to
  `Message`, sort ascending; decrypt errors degrade to a placeholder, not a crash.
- Tests: conversion from representative raw JSON, chat-id kind detection,
  preview/content-type fallback, message ordering.

### Task 5: GTK real data

- Add a `CoreHandle` bridge at startup; feed `ChatsChanged` / `MessagesChanged`
  into GTK widgets on the main thread.
- Replace the mock chat list with a dynamic `ListBox`; selection sends
  `LoadMessages`.
- Replace the mock conversation with a dynamic message stage; show cached rows
  immediately, then update from the core.
- Add a login view with QR `DrawingArea` (qrcodegen), PIN label, status and retry.
  If cached data exists, show it behind a reconnect/login action.
- Use the real Liney logo in the rail.
- Tests: model-to-row helpers; `cargo build`.

### Task 6: Verification

- `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`.
- Run under Xvfb and capture the login screen and cached/empty states.
- Optional live QR login requires the account owner to scan; do not log in
  without that explicit step.

## Review focus

- Cache-first ordering and no blocking on the GTK thread.
- Token/QR/session data never logged or written outside the private data dir.
- A failed network/decrypt path leaves the cached UI usable.
