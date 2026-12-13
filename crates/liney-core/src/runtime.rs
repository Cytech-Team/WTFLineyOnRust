use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use line_rs::client::{ClientEvent, ListenOptions, MessageInput};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::error::Result;
use crate::events::CoreEvent;
use crate::models::{Message, OutboxItem, OutboxState};
use crate::paths::AppPaths;
use crate::storage::Database;

/// Options for the core runtime thread.
pub struct CoreOptions {
    pub paths: AppPaths,
    pub restore_session: bool,
}

impl CoreOptions {
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            restore_session: true,
        }
    }
}

/// Commands sent from the GTK thread to the core runtime. Deliberately not
/// Debug: password login carries a secret that must never reach a log.
#[derive(Clone)]
pub enum CoreCommand {
    StartQrLogin,
    StartPasswordLogin { email: String, password: String },
    MarkAllRead,
    ReloadChats,
    LoadMessages { chat_id: String, limit: u32 },
    SendMessage { chat_id: String, text: String },
    RetryOutbox { local_id: String },
    MarkRead { chat_id: String, message_id: String },
    Logout,
    Shutdown,
}

/// Handle owned by the GTK thread.
pub struct CoreHandle {
    commands: tokio::sync::mpsc::UnboundedSender<CoreCommand>,
    events: Option<UnboundedReceiver<CoreEvent>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CoreHandle {
    pub fn send(&self, command: CoreCommand) {
        let _ = self.commands.send(command);
    }

    pub fn take_events(&mut self) -> Option<UnboundedReceiver<CoreEvent>> {
        self.events.take()
    }

    pub fn shutdown(&mut self) {
        self.send(CoreCommand::Shutdown);
    }

    pub fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for CoreHandle {
    fn drop(&mut self) {
        self.send(CoreCommand::Shutdown);
    }
}

/// Spawn the core runtime on its own thread with a current-thread Tokio runtime.
pub fn spawn(options: CoreOptions) -> Result<CoreHandle> {
    let (command_tx, command_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
    let thread = std::thread::Builder::new()
        .name("liney-core".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = event_tx.send(CoreEvent::Error(error.to_string()));
                    return;
                }
            };
            let local = tokio::task::LocalSet::new();
            local.block_on(&runtime, run(options, command_rx, event_tx.clone()));
        })?;
    Ok(CoreHandle {
        commands: command_tx,
        events: Some(event_rx),
        thread: Some(thread),
    })
}

async fn run(
    options: CoreOptions,
    mut commands: UnboundedReceiver<CoreCommand>,
    events: tokio::sync::mpsc::UnboundedSender<CoreEvent>,
) {
    let paths = options.paths;
    if let Err(error) = paths.ensure() {
        let _ = events.send(CoreEvent::Error(error.to_string()));
        return;
    }
    let db = match Database::open(&paths.database_file()) {
        Ok(db) => db,
        Err(error) => {
            let _ = events.send(CoreEvent::Error(error.to_string()));
            return;
        }
    };
    let account_id = db.last_account_id().ok().flatten();
    if let Some(account) = &account_id
        && let Ok(chats) = db.load_chats(account)
    {
        let _ = events.send(CoreEvent::ChatsChanged(chats));
    }
    let (internal_tx, mut internal_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut state = State {
        paths,
        db,
        account_id,
        events,
        client: None,
        login_running: false,
        internal: internal_tx,
        listen: None,
        active_chat: None,
        local_seq: 0,
    };
    if options.restore_session {
        state.restore().await;
    }
    loop {
        tokio::select! {
            command = commands.recv() => {
                match command {
                    Some(CoreCommand::StartQrLogin) => state.start_qr_login(),
                    Some(CoreCommand::StartPasswordLogin { email, password }) => {
                        state.start_password_login(email, password)
                    }
                    Some(CoreCommand::MarkAllRead) => state.mark_all_read(),
                    Some(CoreCommand::ReloadChats) => state.reload_chats().await,
                    Some(CoreCommand::LoadMessages { chat_id, limit }) => {
                        state.load_messages(&chat_id, limit).await
                    }
                    Some(CoreCommand::SendMessage { chat_id, text }) => {
                        state.send_message(&chat_id, &text)
                    }
                    Some(CoreCommand::RetryOutbox { local_id }) => {
                        state.retry_outbox(&local_id, false)
                    }
                    Some(CoreCommand::MarkRead { chat_id, message_id }) => {
                        state.mark_read_remote(&chat_id, &message_id)
                    }
                    Some(CoreCommand::Logout) => state.logout(),
                    Some(CoreCommand::Shutdown) | None => break,
                }
            }
            internal = internal_rx.recv() => {
                if let Some(event) = internal {
                    state.handle_internal(event).await;
                } else {
                    break;
                }
            }
        }
    }
}

enum InternalEvent {
    LoggedIn(line_rs::client::Client),
    LoginFailed(String),
    Incoming {
        message: Message,
        unread: bool,
    },
    Sent {
        chat_id: String,
        local_id: String,
        message: Message,
    },
    Failed {
        chat_id: String,
        local_id: String,
        error: String,
    },
    Read {
        chat_id: String,
    },
}

struct State {
    paths: AppPaths,
    db: Database,
    account_id: Option<String>,
    events: tokio::sync::mpsc::UnboundedSender<CoreEvent>,
    client: Option<line_rs::client::Client>,
    login_running: bool,
    internal: UnboundedSender<InternalEvent>,
    listen: Option<line_rs::client::ListenHandle>,
    active_chat: Option<String>,
    local_seq: u64,
}

impl State {
    async fn handle_internal(&mut self, event: InternalEvent) {
        match event {
            InternalEvent::LoggedIn(client) => {
                self.login_running = false;
                let account = client.mid().unwrap_or_default();
                if !account.is_empty() {
                    self.account_id = Some(account.clone());
                    let display = account_display_name(&client, &account);
                    let _ = self.db.set_account(&account, &display, now_ms());
                }
                self.client = Some(client);
                let _ = self.events.send(CoreEvent::AuthState {
                    authenticated: true,
                    account_id: self.account_id.clone(),
                });
                self.reload_chats().await;
                self.start_listener();
                self.retry_pending_outbox();
            }
            InternalEvent::LoginFailed(detail) => {
                self.login_running = false;
                let _ = self.events.send(CoreEvent::LoginState {
                    state: LoginState::Failed,
                    detail,
                });
            }
            InternalEvent::Incoming { message, unread } => {
                self.handle_incoming(message, unread).await
            }
            InternalEvent::Sent {
                chat_id,
                local_id,
                message,
            } => self.handle_sent(&chat_id, &local_id, message).await,
            InternalEvent::Failed {
                chat_id,
                local_id,
                error,
            } => self.handle_failed(&chat_id, &local_id, &error),
            InternalEvent::Read { chat_id } => self.handle_read(&chat_id),
        }
    }

    fn start_listener(&mut self) {
        if let Some(handle) = self.listen.take() {
            handle.abort();
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let mut events = client.subscribe();
        let handle = client.listen(ListenOptions {
            talk: true,
            square: false,
            polling: true,
        });
        self.listen = Some(handle);
        let internal = self.internal.clone();
        let my_mid = client.mid().unwrap_or_default();
        tokio::task::spawn_local(async move {
            loop {
                let (message, unread) = match events.recv().await {
                    Ok(ClientEvent::Message(message)) => (message, true),
                    Ok(ClientEvent::MessageEdit(message)) => (message, false),
                    Ok(_) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                let chat_id = message.chat_mid();
                if let Some(mapped) =
                    crate::line_api::messages_from_talk(&chat_id, &[message], &my_mid)
                        .into_iter()
                        .next()
                {
                    let _ = internal.send(InternalEvent::Incoming {
                        message: mapped,
                        unread,
                    });
                }
            }
        });
    }

    async fn handle_incoming(&mut self, message: Message, unread: bool) {
        let Some(account) = self.account_id.clone() else {
            return;
        };
        let _ = self
            .db
            .upsert_messages(&account, &message.chat_id, std::slice::from_ref(&message));
        if let Some(client) = self.client.clone() {
            self.spawn_media_fetch(&client, &message.chat_id, std::slice::from_ref(&message));
        }
        let active = self.active_chat.as_deref() == Some(message.chat_id.as_str());
        let unread_delta = if unread && !message.is_mine && !active {
            1
        } else {
            0
        };
        let preview = crate::line_api::preview_for_message(&message);
        let _ = self.db.update_chat_preview(
            &account,
            &message.chat_id,
            &preview,
            message.created_time,
            unread_delta,
        );
        let known_chat = self
            .db
            .load_chat(&account, &message.chat_id)
            .ok()
            .flatten()
            .is_some();
        if active {
            self.emit_messages(&account, &message.chat_id, 80);
            if !message.is_mine {
                self.mark_read_remote(&message.chat_id, &message.id);
            }
        }
        self.emit_chat_updated(&account, &message.chat_id);
        if !known_chat {
            self.reload_chats().await;
        }
    }

    async fn handle_sent(&mut self, chat_id: &str, local_id: &str, message: Message) {
        let Some(account) = self.account_id.clone() else {
            return;
        };
        let _ = self.db.delete_message(&account, chat_id, local_id);
        let _ = self
            .db
            .upsert_messages(&account, chat_id, std::slice::from_ref(&message));
        if let Some(client) = self.client.clone() {
            self.spawn_media_fetch(&client, chat_id, std::slice::from_ref(&message));
        }
        let _ = self.db.delete_outbox(&account, local_id);
        let preview = crate::line_api::preview_for_message(&message);
        let _ = self
            .db
            .update_chat_preview(&account, chat_id, &preview, message.created_time, 0);
        self.emit_messages(&account, chat_id, 80);
        self.emit_chat_updated(&account, chat_id);
    }

    fn handle_failed(&mut self, chat_id: &str, local_id: &str, error: &str) {
        let Some(account) = self.account_id.clone() else {
            return;
        };
        if let Ok(Some(mut message)) = self.db.load_message(&account, chat_id, local_id) {
            message.sent = false;
            message.failed = true;
            let _ = self
                .db
                .upsert_messages(&account, chat_id, std::slice::from_ref(&message));
        }
        if let Ok(items) = self.db.load_outbox(&account)
            && let Some(item) = items.iter().find(|item| item.local_id == local_id)
        {
            let _ =
                self.db
                    .set_outbox_state(&account, local_id, OutboxState::Failed, item.attempts);
        }
        self.emit_messages(&account, chat_id, 80);
        self.emit_chat_updated(&account, chat_id);
        tracing::warn!(%error, "message send failed");
    }

    fn handle_read(&mut self, chat_id: &str) {
        let Some(account) = self.account_id.clone() else {
            return;
        };
        let _ = self.db.set_chat_unread(&account, chat_id, 0);
        self.emit_chat_updated(&account, chat_id);
    }

    fn send_message(&mut self, chat_id: &str, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let Some(client) = self.client.clone() else {
            let _ = self.events.send(CoreEvent::LoginState {
                state: LoginState::Required,
                detail: "login required".into(),
            });
            return;
        };
        let Some(account) = self.account_id.clone() else {
            return;
        };
        let now = now_ms();
        self.local_seq = self.local_seq.saturating_add(1);
        let local_id = format!("local-{now}-{}", self.local_seq);
        let message = Message {
            id: local_id.clone(),
            chat_id: chat_id.to_string(),
            sender_id: Some(account.clone()),
            sender_name: None,
            text: text.to_string(),
            content_type: "NONE".into(),
            created_time: now,
            is_mine: true,
            sent: false,
            failed: false,
            image_url: None,
            sticker_url: None,
            reaction: None,
            reaction_count: 0,
        };
        let item = OutboxItem {
            local_id: local_id.clone(),
            chat_id: chat_id.to_string(),
            text: text.to_string(),
            created_at: now,
            attempts: 1,
            state: OutboxState::Sending,
        };
        let _ = self
            .db
            .upsert_messages(&account, chat_id, std::slice::from_ref(&message));
        let _ = self.db.enqueue_outbox(&account, &item);
        let _ = self.db.update_chat_preview(&account, chat_id, text, now, 0);
        self.emit_messages(&account, chat_id, 80);
        self.emit_chat_updated(&account, chat_id);
        self.spawn_send(client, chat_id.to_string(), text.to_string(), local_id);
    }

    fn retry_pending_outbox(&mut self) {
        let Some(account) = self.account_id.clone() else {
            return;
        };
        let items = self.db.load_outbox(&account).unwrap_or_default();
        for item in items {
            if matches!(item.state, OutboxState::Queued | OutboxState::Sending) {
                self.retry_outbox(&item.local_id, true);
            }
        }
    }

    fn retry_outbox(&mut self, local_id: &str, force: bool) {
        let Some(account) = self.account_id.clone() else {
            return;
        };
        let Some(client) = self.client.clone() else {
            return;
        };
        let item = self
            .db
            .load_outbox(&account)
            .ok()
            .and_then(|items| items.into_iter().find(|item| item.local_id == local_id));
        let Some(item) = item else {
            return;
        };
        if !force && item.state == OutboxState::Sending {
            return;
        }
        let attempts = item.attempts.saturating_add(1);
        if let Ok(Some(mut message)) = self.db.load_message(&account, &item.chat_id, local_id) {
            message.sent = false;
            message.failed = false;
            let _ =
                self.db
                    .upsert_messages(&account, &item.chat_id, std::slice::from_ref(&message));
        }
        let _ = self
            .db
            .set_outbox_state(&account, local_id, OutboxState::Sending, attempts);
        self.emit_messages(&account, &item.chat_id, 80);
        self.emit_chat_updated(&account, &item.chat_id);
        self.spawn_send(client, item.chat_id, item.text, item.local_id);
    }

    fn spawn_send(
        &self,
        client: line_rs::client::Client,
        chat_id: String,
        text: String,
        local_id: String,
    ) {
        let internal = self.internal.clone();
        let my_mid = client.mid().unwrap_or_default();
        tokio::task::spawn_local(async move {
            match client
                .send_message(&chat_id, MessageInput::text(text))
                .await
            {
                Ok(talk) => {
                    let mapped =
                        crate::line_api::messages_from_talk(&talk.chat_mid(), &[talk], &my_mid)
                            .into_iter()
                            .next();
                    let event = match mapped {
                        Some(message) => InternalEvent::Sent {
                            chat_id,
                            local_id,
                            message,
                        },
                        None => InternalEvent::Failed {
                            chat_id,
                            local_id,
                            error: "empty message mapping".into(),
                        },
                    };
                    let _ = internal.send(event);
                }
                Err(error) => {
                    let _ = internal.send(InternalEvent::Failed {
                        chat_id,
                        local_id,
                        error: error.to_string(),
                    });
                }
            }
        });
    }

    fn mark_read_remote(&self, chat_id: &str, message_id: &str) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let chat_id = chat_id.to_string();
        let message_id = message_id.to_string();
        let internal = self.internal.clone();
        tokio::task::spawn_local(async move {
            let chat =
                line_rs::client::Chat::new(client, line_rs::tv!({"chatMid": chat_id.clone()}));
            if chat.mark_as_read(&message_id).await.is_ok() {
                let _ = internal.send(InternalEvent::Read { chat_id });
            }
        });
    }

    fn emit_messages(&self, account_id: &str, chat_id: &str, limit: u32) {
        if let Ok(messages) = self.db.load_messages(account_id, chat_id, limit) {
            let _ = self.events.send(CoreEvent::MessagesChanged {
                chat_id: chat_id.to_string(),
                messages,
            });
        }
    }

    fn emit_chat_updated(&self, account_id: &str, chat_id: &str) {
        if let Ok(Some(chat)) = self.db.load_chat(account_id, chat_id) {
            let _ = self.events.send(CoreEvent::ChatUpdated(chat));
        }
    }

    async fn restore(&mut self) {
        match crate::session::restore(&self.paths).await {
            Ok(Some(client)) => {
                let account = client.mid().unwrap_or_default();
                if !account.is_empty() {
                    self.account_id = Some(account.clone());
                    let display = account_display_name(&client, &account);
                    let _ = self.db.set_account(&account, &display, now_ms());
                    self.events
                        .send(CoreEvent::AuthState {
                            authenticated: true,
                            account_id: Some(account),
                        })
                        .ok();
                }
                self.client = Some(client);
                self.reload_chats().await;
                self.start_listener();
                self.retry_pending_outbox();
            }
            Ok(None) => {
                let _ = self.events.send(CoreEvent::AuthState {
                    authenticated: false,
                    account_id: self.account_id.clone(),
                });
            }
            Err(error) => {
                tracing::warn!(%error, "session restore failed");
                let _ = self.events.send(CoreEvent::AuthState {
                    authenticated: false,
                    account_id: self.account_id.clone(),
                });
            }
        }
    }

    fn mark_all_read(&self) {
        let Some(account) = self.account_id.clone() else {
            return;
        };
        let Ok(chats) = self.db.load_chats(&account) else {
            return;
        };
        for chat in chats.iter().filter(|chat| chat.unread > 0) {
            if let Ok(messages) = self.db.load_messages(&account, &chat.id, 1)
                && let Some(last) = messages.last()
            {
                self.mark_read_remote(&chat.id, &last.id);
            }
            let _ = self.db.set_chat_unread(&account, &chat.id, 0);
        }
        if let Ok(chats) = self.db.load_chats(&account) {
            let _ = self.events.send(CoreEvent::ChatsChanged(chats));
        }
    }

    fn start_qr_login(&mut self) {
        if self.login_running || self.client.is_some() {
            return;
        }
        self.login_running = true;
        let _ = self.events.send(CoreEvent::LoginState {
            state: LoginState::Waiting,
            detail: "waiting for a QR code".into(),
        });
        let events = self.events.clone();
        let paths = self.paths.clone();
        let internal = self.internal.clone();
        tokio::task::spawn_local(async move {
            let qr_events = events.clone();
            let pin_events = events.clone();
            let result = crate::session::login_with_qr(
                &paths,
                move |url| {
                    let _ = qr_events.send(CoreEvent::QrCode { url });
                },
                move |code| {
                    let _ = pin_events.send(CoreEvent::PinCode { code });
                },
            )
            .await;
            match result {
                Ok(client) => {
                    let _ = internal.send(InternalEvent::LoggedIn(client));
                }
                Err(error) => {
                    let _ = internal.send(InternalEvent::LoginFailed(error.to_string()));
                }
            }
        });
    }

    fn start_password_login(&mut self, email: String, password: String) {
        if self.login_running || self.client.is_some() {
            return;
        }
        self.login_running = true;
        let _ = self.events.send(CoreEvent::LoginState {
            state: LoginState::Waiting,
            detail: "waiting for email login".into(),
        });
        let events = self.events.clone();
        let paths = self.paths.clone();
        let internal = self.internal.clone();
        tokio::task::spawn_local(async move {
            let pin_events = events.clone();
            let result =
                crate::session::login_with_password(&paths, &email, &password, move |code| {
                    let _ = pin_events.send(CoreEvent::PinCode { code });
                })
                .await;
            drop(password);
            match result {
                Ok(client) => {
                    let _ = internal.send(InternalEvent::LoggedIn(client));
                }
                Err(error) => {
                    let _ = internal.send(InternalEvent::LoginFailed(error.to_string()));
                }
            }
        });
    }

    fn spawn_cached_media(&self, chat_id: &str, messages: &[Message]) {
        for message in messages {
            let Some(url) = message
                .image_url
                .as_deref()
                .or(message.sticker_url.as_deref())
            else {
                continue;
            };
            if let Some(path) = crate::media::cached(&self.paths, url) {
                let _ = self.events.send(CoreEvent::MediaReady {
                    chat_id: chat_id.to_string(),
                    message_id: message.id.clone(),
                    path: path.to_string_lossy().into_owned(),
                });
            }
        }
    }

    fn spawn_media_fetch(
        &self,
        client: &line_rs::client::Client,
        chat_id: &str,
        messages: &[Message],
    ) {
        for message in messages {
            let Some(url) = message
                .image_url
                .clone()
                .or_else(|| message.sticker_url.clone())
            else {
                continue;
            };
            if let Some(path) = crate::media::cached(&self.paths, &url) {
                let _ = self.events.send(CoreEvent::MediaReady {
                    chat_id: chat_id.to_string(),
                    message_id: message.id.clone(),
                    path: path.to_string_lossy().into_owned(),
                });
                continue;
            }
            let paths = self.paths.clone();
            let events = self.events.clone();
            let http = client.base.http.clone();
            let chat_id = chat_id.to_string();
            let message_id = message.id.clone();
            tokio::task::spawn_local(async move {
                if let Ok(path) = crate::media::cache(&paths, &http, &url).await {
                    let _ = events.send(CoreEvent::MediaReady {
                        chat_id,
                        message_id,
                        path: path.to_string_lossy().into_owned(),
                    });
                }
            });
        }
    }

    fn spawn_avatar_fetch(&self, client: &line_rs::client::Client, chats: &[crate::models::Chat]) {
        let mut seen = HashSet::new();
        for chat in chats.iter().take(40) {
            let Some(url) = chat.avatar_url.clone() else {
                continue;
            };
            if !seen.insert(url.clone()) {
                continue;
            }
            let chat_id = chat.id.clone();
            let paths = self.paths.clone();
            let events = self.events.clone();
            let http = client.base.http.clone();
            tokio::task::spawn_local(async move {
                if let Ok(path) = crate::avatar_cache::cache(&paths, &http, &url).await {
                    let _ = events.send(CoreEvent::AvatarReady {
                        chat_id,
                        path: path.to_string_lossy().into_owned(),
                    });
                }
            });
        }
    }

    async fn reload_chats(&mut self) {
        let Some(client) = self.client.clone() else {
            let _ = self.events.send(CoreEvent::LoginState {
                state: LoginState::Required,
                detail: "login required".into(),
            });
            return;
        };
        match crate::line_api::fetch_chats(&client).await {
            Ok(chats) => {
                let account = client.mid().unwrap_or_default();
                if !account.is_empty() {
                    let _ = self.db.replace_chats(&account, &chats);
                    self.account_id = Some(account);
                }
                self.spawn_avatar_fetch(&client, &chats);
                let _ = self.events.send(CoreEvent::ChatsChanged(chats));
            }
            Err(error) => {
                let _ = self.events.send(CoreEvent::Error(error.to_string()));
            }
        }
    }

    async fn load_messages(&mut self, chat_id: &str, limit: u32) {
        self.active_chat = Some(chat_id.to_string());
        if let Some(account) = &self.account_id
            && let Ok(cached) = self.db.load_messages(account, chat_id, limit)
        {
            self.spawn_cached_media(chat_id, &cached);
            let _ = self.events.send(CoreEvent::MessagesChanged {
                chat_id: chat_id.to_string(),
                messages: cached,
            });
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        match crate::line_api::fetch_messages(&client, chat_id, limit).await {
            Ok(messages) => {
                let last_id = messages.last().map(|message| message.id.clone());
                if let Some(account) = &self.account_id {
                    let _ = self.db.upsert_messages(account, chat_id, &messages);
                }
                self.spawn_media_fetch(&client, chat_id, &messages);
                let _ = self.events.send(CoreEvent::MessagesChanged {
                    chat_id: chat_id.to_string(),
                    messages,
                });
                if let Some(last_id) = last_id
                    && let Some(account) = &self.account_id
                    && let Ok(Some(chat)) = self.db.load_chat(account, chat_id)
                    && chat.unread > 0
                {
                    self.mark_read_remote(chat_id, &last_id);
                }
            }
            Err(error) => {
                let _ = self.events.send(CoreEvent::Error(error.to_string()));
            }
        }
    }

    fn logout(&mut self) {
        if let Some(handle) = self.listen.take() {
            handle.abort();
        }
        self.client = None;
        self.account_id = None;
        self.active_chat = None;
        let _ = crate::session::clear(&self.paths);
        let _ = self.events.send(CoreEvent::AuthState {
            authenticated: false,
            account_id: None,
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginState {
    Required,
    Waiting,
    Failed,
}

fn account_display_name(client: &line_rs::client::Client, fallback: &str) -> String {
    client
        .base
        .profile()
        .and_then(|profile| profile["displayName"].as_str().map(str::to_string))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::models::{Chat, ChatKind, HistoryState, Message, OutboxItem, OutboxState};

    fn temp_paths() -> AppPaths {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("wtf-liney-runtime-{stamp}"));
        AppPaths::new(root.join("data"), root.join("config"), root.join("cache"))
    }

    fn chat(id: &str, time: i64) -> Chat {
        Chat {
            id: id.into(),
            kind: ChatKind::Dm,
            name: id.into(),
            avatar_url: None,
            preview: "hi".into(),
            unread: 1,
            last_message_time: time,
            history_state: HistoryState::Available,
        }
    }

    fn test_state() -> (State, UnboundedReceiver<CoreEvent>, std::path::PathBuf) {
        let paths = temp_paths();
        paths.ensure().expect("paths");
        let db = Database::open(&paths.database_file()).expect("db");
        db.set_account("u1", "Me", 10).expect("account");
        db.replace_chats(
            "u1",
            &[Chat {
                id: "c1".into(),
                kind: ChatKind::Group,
                name: "Chat".into(),
                avatar_url: None,
                preview: "old".into(),
                unread: 0,
                last_message_time: 10,
                history_state: HistoryState::Available,
            }],
        )
        .expect("chat");
        let (events, event_rx) = tokio::sync::mpsc::unbounded_channel();
        let (internal, _internal_rx) = tokio::sync::mpsc::unbounded_channel();
        let state = State {
            paths: paths.clone(),
            db,
            account_id: Some("u1".into()),
            events,
            client: None,
            login_running: false,
            internal,
            listen: None,
            active_chat: None,
            local_seq: 0,
        };
        (state, event_rx, paths.data().join("db"))
    }

    fn local_message(id: &str) -> Message {
        Message {
            id: id.into(),
            chat_id: "c1".into(),
            sender_id: Some("u1".into()),
            sender_name: None,
            text: "hello".into(),
            content_type: "NONE".into(),
            created_time: 20,
            is_mine: true,
            sent: false,
            failed: false,
            ..Default::default()
        }
    }

    fn outbox_item(id: &str) -> OutboxItem {
        OutboxItem {
            local_id: id.into(),
            chat_id: "c1".into(),
            text: "hello".into(),
            created_at: 20,
            attempts: 1,
            state: OutboxState::Sending,
        }
    }

    #[tokio::test]
    async fn sent_message_replaces_the_local_row_and_clears_outbox() {
        let (mut state, mut events, _) = test_state();
        state
            .db
            .upsert_messages("u1", "c1", &[local_message("local-1")])
            .expect("local");
        state
            .db
            .enqueue_outbox("u1", &outbox_item("local-1"))
            .expect("outbox");

        state
            .handle_sent(
                "c1",
                "local-1",
                Message {
                    id: "99".into(),
                    chat_id: "c1".into(),
                    sender_id: Some("u1".into()),
                    sender_name: None,
                    text: "sent".into(),
                    content_type: "NONE".into(),
                    created_time: 30,
                    is_mine: true,
                    sent: true,
                    failed: false,
                    ..Default::default()
                },
            )
            .await;

        assert!(
            state
                .db
                .load_message("u1", "c1", "local-1")
                .expect("load local")
                .is_none()
        );
        assert!(
            state
                .db
                .load_message("u1", "c1", "99")
                .expect("load server")
                .is_some()
        );
        assert!(state.db.load_outbox("u1").expect("outbox").is_empty());
        let chat = state
            .db
            .load_chat("u1", "c1")
            .expect("chat")
            .expect("exists");
        assert_eq!(chat.preview, "sent");
        assert!(events.try_recv().is_ok());
        assert!(events.try_recv().is_ok());
    }

    #[test]
    fn failed_message_marks_the_row_and_outbox() {
        let (mut state, _events, _) = test_state();
        state
            .db
            .upsert_messages("u1", "c1", &[local_message("local-1")])
            .expect("local");
        state
            .db
            .enqueue_outbox("u1", &outbox_item("local-1"))
            .expect("outbox");

        state.handle_failed("c1", "local-1", "offline");

        let message = state
            .db
            .load_message("u1", "c1", "local-1")
            .expect("load")
            .expect("message");
        assert!(message.failed);
        assert!(!message.sent);
        let item = state.db.load_outbox("u1").expect("outbox").remove(0);
        assert_eq!(item.state, OutboxState::Failed);
    }

    #[tokio::test]
    async fn incoming_message_updates_preview_and_unread() {
        let (mut state, mut events, _) = test_state();
        let incoming = Message {
            id: "in-1".into(),
            chat_id: "c1".into(),
            sender_id: Some("u2".into()),
            sender_name: Some("Friend".into()),
            text: "new message".into(),
            content_type: "NONE".into(),
            created_time: 40,
            is_mine: false,
            sent: true,
            failed: false,
            ..Default::default()
        };
        state.handle_incoming(incoming.clone(), true).await;
        let chat = state
            .db
            .load_chat("u1", "c1")
            .expect("chat")
            .expect("exists");
        assert_eq!(chat.preview, "new message");
        assert_eq!(chat.unread, 1);
        assert_eq!(chat.last_message_time, 40);
        assert!(events.try_recv().is_ok());

        state.active_chat = Some("c1".into());
        state.handle_incoming(incoming, true).await;
        let chat = state
            .db
            .load_chat("u1", "c1")
            .expect("chat")
            .expect("exists");
        assert_eq!(chat.unread, 1);
        let mut saw_messages = false;
        while let Ok(event) = events.try_recv() {
            if matches!(event, CoreEvent::MessagesChanged { .. }) {
                saw_messages = true;
            }
        }
        assert!(saw_messages);
    }

    #[tokio::test]
    async fn cached_chats_are_emitted_before_restore_and_shutdown_joins() {
        let paths = temp_paths();
        paths.ensure().expect("paths");
        {
            let db = Database::open(&paths.database_file()).expect("db");
            db.set_account("u1", "Me", 10).expect("account");
            db.replace_chats("u1", &[chat("u2", 20)]).expect("chats");
        }

        let mut core = spawn(CoreOptions {
            paths,
            restore_session: false,
        })
        .expect("spawn");
        let mut events = core.take_events().expect("events");
        let event = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .expect("event timeout")
            .expect("event");
        match event {
            CoreEvent::ChatsChanged(chats) => {
                assert_eq!(chats.len(), 1);
                assert_eq!(chats[0].id, "u2");
            }
            other => panic!("unexpected first event: {other:?}"),
        }
        core.shutdown();
        core.join();
    }
}
