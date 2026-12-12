# M2 — send, receive, outbox and read state

Spec: `docs/ARCHITECTURE.md` (M2). Branch: `feat/m2-messaging`.

## Constraints

- The GTK thread never performs network or SQLite I/O.
- A new message is persisted before it is sent (outbox-first).
- Incoming events are normalized, persisted, then emitted to the UI.
- Polling is the M2 transport; push is M3. A failed send stays visible and retryable.
- No message text, token or chat payload in logs.

## Tasks

### Task 1: Outbox and message delivery repository

- Add `Message.failed` and persist it with a migration for existing M1 databases.
- Add `OutboxState::as_str/parse`.
- Add storage methods:
  - `enqueue_outbox`, `load_outbox`, `set_outbox_state`, `delete_outbox`.
  - `delete_message`, `load_message`.
  - `update_chat_preview`, `set_chat_unread`, `load_chat`.
- Tests: outbox queue/state transitions, local message deletion, chat preview/unread update.

### Task 2: Send path and optimistic UI event

- Add commands `SendMessage` and `RetryOutbox`; add `ChatUpdated` event.
- On send: create a local id, persist a pending message and outbox row, emit
  `MessagesChanged` + `ChatUpdated`, then send through line-rs off the command loop.
- On success: delete the local row, upsert the server message, mark the outbox sent,
  emit `MessagesChanged` + `ChatUpdated`.
- On failure: mark the outbox and local message failed, emit the same events.
- Retry uses the stored text and increments attempts.
- Tests: local-id shape, outbox state transitions (repository-level); live send not
  available without a signed-in test account.

### Task 3: Incoming event listener

- After restore/login, start `client.listen(ListenOptions { talk: true, square: false, polling: true })`.
- Forward `ClientEvent::Message` / `MessageEdit` to an internal channel; map, persist
  and emit `MessagesChanged` and `ChatUpdated`.
- Keep the listen handle so logout aborts it.
- Tests: mapping incoming raw messages is already covered; the runtime test covers
  command/event plumbing.

### Task 4: Read state

- On `LoadMessages` for a chat with unread > 0, after the network page loads, call
  `Chat::mark_as_read(last_id)`, set the local unread count to zero and emit
  `ChatUpdated`.
- Ignore read failures without losing the cached page.
- Tests: repository unread reset.

### Task 5: GTK composer and live updates

- Enable the composer for a selected chat; Enter sends `SendMessage`.
- Render sending/failed state on bubbles; failed bubbles retry on click.
- Handle `ChatUpdated` by updating the chat row without losing selection.
- Avoid re-fetching messages when the current row is re-selected after a chat-list
  refresh.
- Verify with Xvfb: send an optimistic message into a cached chat (no client) and
  check it persists/renders; login is needed for a real send.

### Task 6: Verification

- `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.
- Xvfb screenshots for the composer, pending message, and failed retry state.
- Optional live send/read test requires the account owner to scan the QR; do not
  send to a real chat without that authorization.
