use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::error::Result;
use crate::events::CoreEvent;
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

/// Commands sent from the GTK thread to the core runtime.
#[derive(Debug, Clone)]
pub enum CoreCommand {
    StartQrLogin,
    ReloadChats,
    LoadMessages { chat_id: String, limit: u32 },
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
    };
    if options.restore_session {
        state.restore().await;
    }
    loop {
        tokio::select! {
            command = commands.recv() => {
                match command {
                    Some(CoreCommand::StartQrLogin) => state.start_qr_login(),
                    Some(CoreCommand::ReloadChats) => state.reload_chats().await,
                    Some(CoreCommand::LoadMessages { chat_id, limit }) => {
                        state.load_messages(&chat_id, limit).await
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
    QrLoggedIn(line_rs::client::Client),
    QrFailed(String),
}

struct State {
    paths: AppPaths,
    db: Database,
    account_id: Option<String>,
    events: tokio::sync::mpsc::UnboundedSender<CoreEvent>,
    client: Option<line_rs::client::Client>,
    login_running: bool,
    internal: UnboundedSender<InternalEvent>,
}

impl State {
    async fn handle_internal(&mut self, event: InternalEvent) {
        match event {
            InternalEvent::QrLoggedIn(client) => {
                self.login_running = false;
                let account = client.mid().unwrap_or_default();
                if !account.is_empty() {
                    self.account_id = Some(account.clone());
                    let _ = self.db.set_account(&account, &account, now_ms());
                }
                self.client = Some(client);
                let _ = self.events.send(CoreEvent::AuthState {
                    authenticated: true,
                    account_id: self.account_id.clone(),
                });
                self.reload_chats().await;
            }
            InternalEvent::QrFailed(detail) => {
                self.login_running = false;
                let _ = self.events.send(CoreEvent::LoginState {
                    state: LoginState::Failed,
                    detail,
                });
            }
        }
    }

    async fn restore(&mut self) {
        match crate::session::restore(&self.paths).await {
            Ok(Some(client)) => {
                let account = client.mid().unwrap_or_default();
                if !account.is_empty() {
                    self.account_id = Some(account.clone());
                    let _ = self.db.set_account(&account, &account, now_ms());
                    self.events
                        .send(CoreEvent::AuthState {
                            authenticated: true,
                            account_id: Some(account),
                        })
                        .ok();
                }
                self.client = Some(client);
                self.reload_chats().await;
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
                    let _ = internal.send(InternalEvent::QrLoggedIn(client));
                }
                Err(error) => {
                    let _ = internal.send(InternalEvent::QrFailed(error.to_string()));
                }
            }
        });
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
                let _ = self.events.send(CoreEvent::ChatsChanged(chats));
            }
            Err(error) => {
                let _ = self.events.send(CoreEvent::Error(error.to_string()));
            }
        }
    }

    async fn load_messages(&mut self, chat_id: &str, limit: u32) {
        if let Some(account) = &self.account_id
            && let Ok(cached) = self.db.load_messages(account, chat_id, limit)
        {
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
                if let Some(account) = &self.account_id {
                    let _ = self.db.upsert_messages(account, chat_id, &messages);
                }
                let _ = self.events.send(CoreEvent::MessagesChanged {
                    chat_id: chat_id.to_string(),
                    messages,
                });
            }
            Err(error) => {
                let _ = self.events.send(CoreEvent::Error(error.to_string()));
            }
        }
    }

    fn logout(&mut self) {
        self.client = None;
        self.account_id = None;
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
    use crate::models::{Chat, ChatKind, HistoryState};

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
