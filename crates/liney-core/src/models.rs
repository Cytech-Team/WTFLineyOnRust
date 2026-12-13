use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatKind {
    Dm,
    Group,
    OpenChat,
}

impl ChatKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ChatKind::Dm => "dm",
            ChatKind::Group => "group",
            ChatKind::OpenChat => "openchat",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "group" => ChatKind::Group,
            "openchat" => ChatKind::OpenChat,
            _ => ChatKind::Dm,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryState {
    Available,
    New,
    Unavailable,
}

impl HistoryState {
    pub fn as_str(self) -> &'static str {
        match self {
            HistoryState::Available => "available",
            HistoryState::New => "new",
            HistoryState::Unavailable => "unavailable",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "new" => HistoryState::New,
            "unavailable" => HistoryState::Unavailable,
            _ => HistoryState::Available,
        }
    }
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub sender_id: Option<String>,
    pub sender_name: Option<String>,
    pub text: String,
    /// line-rs `ContentType` name, e.g. `NONE`, `IMAGE`, `STICKER`.
    pub content_type: String,
    pub created_time: i64,
    pub is_mine: bool,
    pub sent: bool,
    pub failed: bool,
    /// Preview/download URL for IMAGE or VIDEO messages.
    pub image_url: Option<String>,
    /// Sticker CDN URL for STICKER messages.
    pub sticker_url: Option<String>,
    /// Reaction type name (LOVE, NICE, ...), when one exists.
    pub reaction: Option<String>,
    pub reaction_count: u32,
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

impl OutboxState {
    pub fn as_str(self) -> &'static str {
        match self {
            OutboxState::Queued => "queued",
            OutboxState::Sending => "sending",
            OutboxState::Sent => "sent",
            OutboxState::Failed => "failed",
            OutboxState::Unknown => "unknown",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "queued" => OutboxState::Queued,
            "sending" => OutboxState::Sending,
            "sent" => OutboxState::Sent,
            "failed" => OutboxState::Failed,
            _ => OutboxState::Unknown,
        }
    }
}
