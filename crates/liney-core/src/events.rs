use crate::models::{Chat, Message};

/// Normalized events crossing from the LINE core to the GTK shell.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    ConnectionChanged { connected: bool, detail: String },
    ChatsChanged(Vec<Chat>),
    Message(Message),
    MessageUpdated(Message),
    SyncProgress { phase: String, percent: u8 },
    Error(String),
}
