use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatKind {
    Dm,
    Group,
    OpenChat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryState {
    Available,
    New,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub kind: ChatKind,
    pub name: String,
    pub avatar_url: Option<String>,
    pub preview: String,
    pub unread: u32,
    pub last_message_time: i64,
    pub history_state: HistoryState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub sender_id: Option<String>,
    pub sender_name: Option<String>,
    pub text: String,
    pub content_type: u32,
    pub created_time: i64,
    pub is_mine: bool,
    pub sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboxItem {
    pub local_id: String,
    pub chat_id: String,
    pub text: String,
    pub created_at: i64,
    pub attempts: u32,
    pub state: OutboxState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutboxState {
    Queued,
    Sending,
    Sent,
    Failed,
    Unknown,
}
