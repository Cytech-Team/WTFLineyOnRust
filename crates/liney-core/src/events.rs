use crate::models::{Chat, Message};
use crate::runtime::LoginState;

/// Normalized events crossing from the LINE core to the GTK shell.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    ConnectionChanged {
        connected: bool,
        detail: String,
    },
    AuthState {
        authenticated: bool,
        account_id: Option<String>,
    },
    LoginState {
        state: LoginState,
        detail: String,
    },
    QrCode {
        url: String,
    },
    PinCode {
        code: String,
    },
    ChatsChanged(Vec<Chat>),
    ChatUpdated(Chat),
    AvatarReady {
        chat_id: String,
        path: String,
    },
    MediaReady {
        chat_id: String,
        message_id: String,
        path: String,
    },
    MessagesChanged {
        chat_id: String,
        messages: Vec<Message>,
    },
    Message(Message),
    MessageUpdated(Message),
    SyncProgress {
        phase: String,
        percent: u8,
    },
    Error(String),
}
