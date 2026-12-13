use std::collections::HashMap;

use line_rs::Value;
use line_rs::client::{Chat, Client, TalkMessage};
use line_rs::request::{Parse, RequestOptions};
use line_rs::service::talk::MessageBoxQuery;
use line_rs::thrift::{Protocol, TType, TValue};

use crate::error::Result;
use crate::models::{Chat as ChatModel, ChatKind, HistoryState, Message};

/// The minimal per-chat metadata the UI needs from LINE.
#[derive(Debug, Clone)]
pub struct ChatMeta {
    pub name: String,
    pub avatar_url: Option<String>,
}

fn profile_url(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    if path.starts_with("https://") {
        return Some(path.to_string());
    }
    if path.starts_with("http://") {
        return None;
    }
    Some(format!(
        "https://profile.line-scdn.net/{}",
        path.trim_start_matches('/')
    ))
}

pub fn chat_kind(mid: &str) -> ChatKind {
    match mid.chars().next() {
        Some('u') => ChatKind::Dm,
        Some('s') => ChatKind::OpenChat,
        _ => ChatKind::Group,
    }
}

/// A short list preview. Text wins; media types fall back to a label.
pub fn preview_for(message: Option<&Value>) -> String {
    let Some(message) = message else {
        return String::new();
    };
    let text = humanize_preview(message["text"].as_str().unwrap_or(""));
    if !text.is_empty() {
        return text;
    }
    match message["contentType"].as_str().unwrap_or("NONE") {
        "IMAGE" => "รูปภาพ".into(),
        "VIDEO" => "วิดีโอ".into(),
        "AUDIO" => "เสียง".into(),
        "FILE" => "ไฟล์".into(),
        "STICKER" => "สติกเกอร์".into(),
        "CONTACT" => "ผู้ติดต่อ".into(),
        "LOCATION" => "ตำแหน่ง".into(),
        "FLEX" => "การ์ด".into(),
        _ => "ข้อความ".into(),
    }
}

fn humanize_preview(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with("Call History") {
        "ประวัติการโทร".into()
    } else {
        trimmed.to_string()
    }
}

/// A short preview for a cached or live message.
pub fn preview_for_message(message: &Message) -> String {
    let text = humanize_preview(&message.text);
    if !text.is_empty() {
        return text;
    }
    match message.content_type.as_str() {
        "IMAGE" => "รูปภาพ".into(),
        "VIDEO" => "วิดีโอ".into(),
        "AUDIO" => "เสียง".into(),
        "FILE" => "ไฟล์".into(),
        "STICKER" => "สติกเกอร์".into(),
        "CONTACT" => "ผู้ติดต่อ".into(),
        "LOCATION" => "ตำแหน่ง".into(),
        "FLEX" => "การ์ด".into(),
        _ => "ข้อความ".into(),
    }
}

pub fn chat_from_box(raw: &Value, names: &HashMap<String, ChatMeta>) -> Option<ChatModel> {
    let id = raw["id"].as_str()?.to_string();
    if id.is_empty() {
        return None;
    }
    let last = raw["lastMessages"]
        .as_list()
        .and_then(|messages| messages.first());
    let meta = names.get(&id);
    let fallback = match chat_kind(&id) {
        ChatKind::Dm => "แชทส่วนตัว",
        ChatKind::Group => "กลุ่ม",
        ChatKind::OpenChat => "OpenChat",
    };
    let time = last
        .and_then(|message| message["createdTime"].as_i64())
        .or_else(|| raw["lastDeliveredMessageId"]["deliveredTime"].as_i64())
        .unwrap_or(0);
    Some(ChatModel {
        kind: chat_kind(&id),
        name: meta
            .map(|meta| meta.name.clone())
            .filter(|name| !name.is_empty() && name != &id)
            .unwrap_or_else(|| fallback.to_string()),
        avatar_url: meta.and_then(|meta| meta.avatar_url.clone()),
        preview: preview_for(last),
        unread: raw["unreadCount"].as_i64().unwrap_or(0).max(0) as u32,
        last_message_time: time,
        history_state: HistoryState::Available,
        id,
    })
}

fn group_meta(chat: &Chat) -> ChatMeta {
    ChatMeta {
        name: chat.name().to_string(),
        avatar_url: chat.raw["picturePath"].as_str().and_then(profile_url),
    }
}

fn user_meta(user: &line_rs::client::User) -> ChatMeta {
    let contact = &user.raw["contact"];
    let name = user
        .overridden_name()
        .or_else(|| {
            contact["displayNameOverridden"]
                .as_str()
                .filter(|name| !name.is_empty())
        })
        .or_else(|| user.display_name())
        .or_else(|| {
            contact["displayName"]
                .as_str()
                .filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| user.mid())
        .to_string();
    let avatar_url = user
        .picture_path()
        .or_else(|| {
            contact["picturePath"]
                .as_str()
                .filter(|path| !path.is_empty())
        })
        .and_then(profile_url);
    ChatMeta { name, avatar_url }
}

/// Resolve arbitrary user mids through getContactsV2, which is available on
/// DesktopWin where getContactsV3 is not.
async fn contacts_v2(client: &Client, mids: &[String]) -> Result<HashMap<String, ChatMeta>> {
    if mids.is_empty() {
        return Ok(HashMap::new());
    }
    let list = TValue::List(
        TType::String,
        mids.iter()
            .map(|mid| TValue::string(mid.as_str()))
            .collect(),
    );
    let args = vec![(1, TValue::Struct(vec![(1, list)]))];
    let opts =
        RequestOptions::new("/S4", Protocol::Compact).parse(Parse::Struct("GetContactsV2Response"));
    let response = client.base.request(args, "getContactsV2", opts).await?;
    let mut result = HashMap::new();
    for (mid, entry) in response["contacts"].entries() {
        let contact = &entry["contact"];
        let name = contact["displayNameOverridden"]
            .as_str()
            .filter(|name| !name.is_empty())
            .or_else(|| contact["displayName"].as_str())
            .unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let avatar_url = contact["picturePath"].as_str().and_then(profile_url);
        result.insert(
            mid,
            ChatMeta {
                name: name.to_string(),
                avatar_url,
            },
        );
    }
    Ok(result)
}

/// Fetch every active chat box, resolving group and friend names. Failures to
/// resolve one name fall back to a friendly placeholder; they never hide the chat.
pub async fn fetch_chats(client: &Client) -> Result<Vec<ChatModel>> {
    let page = client
        .base
        .talk()
        .message_box_page(&MessageBoxQuery {
            limit: 200,
            last_messages: 1,
            with_unread_count: true,
            ..Default::default()
        })
        .await?;
    let boxes = page["messageBoxes"].as_list().unwrap_or_default();
    let mut names: HashMap<String, ChatMeta> = HashMap::new();

    if let Ok(groups) = client.fetch_joined_chats().await {
        for group in groups {
            names.insert(group.mid().to_string(), group_meta(&group));
        }
    }
    if let Ok(users) = client.fetch_users().await {
        for user in users {
            names.insert(user.mid().to_string(), user_meta(&user));
        }
    }

    let unresolved_dms: Vec<String> = boxes
        .iter()
        .filter_map(|raw| raw["id"].as_str())
        .filter(|id| {
            chat_kind(id) == ChatKind::Dm
                && !names
                    .get(*id)
                    .is_some_and(|meta| !meta.name.is_empty() && meta.name != *id)
        })
        .map(str::to_string)
        .collect();
    if let Ok(contacts) = contacts_v2(client, &unresolved_dms).await {
        names.extend(contacts);
    }

    // Bound per-chat fallback lookups so a large account cannot turn one
    // chat-list refresh into a burst of requests.
    let mut fallback_budget = 24;
    for raw in boxes {
        let Some(id) = raw["id"].as_str() else {
            continue;
        };
        if names.contains_key(id) {
            continue;
        }
        if fallback_budget == 0 {
            break;
        }
        match chat_kind(id) {
            ChatKind::Group => {
                fallback_budget -= 1;
                if let Ok(chat) = client.get_chat(id).await {
                    names.insert(id.to_string(), group_meta(&chat));
                }
            }
            ChatKind::Dm => {
                fallback_budget -= 1;
                if let Ok(user) = client.get_user(id).await {
                    names.insert(id.to_string(), user_meta(&user));
                }
            }
            ChatKind::OpenChat => {}
        }
    }

    let mut chats: Vec<ChatModel> = boxes
        .iter()
        .filter_map(|raw| chat_from_box(raw, &names))
        .collect();
    chats.sort_by(|left, right| {
        right
            .last_message_time
            .cmp(&left.last_message_time)
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(chats)
}

fn media_preview_url(message: &TalkMessage) -> Option<String> {
    if !matches!(message.content_type().as_str(), "IMAGE" | "VIDEO") {
        return None;
    }
    let metadata = message.raw["contentMetadata"].string_map();
    ["PREVIEW_URL", "DOWNLOAD_URL"]
        .iter()
        .find_map(|key| metadata.get(*key))
        .filter(|url| url.starts_with("https://"))
        .cloned()
}

/// Convert already-decrypted talk messages, oldest first.
pub fn messages_from_talk(chat_id: &str, messages: &[TalkMessage], my_mid: &str) -> Vec<Message> {
    let mut out: Vec<Message> = messages
        .iter()
        .map(|message| {
            let sender = message.from().id;
            Message {
                id: message.id().to_string(),
                chat_id: chat_id.to_string(),
                sender_id: Some(sender.clone()),
                sender_name: None,
                text: message.text().to_string(),
                content_type: message.content_type(),
                created_time: message.raw["createdTime"]
                    .as_i64()
                    .or_else(|| message.raw["deliveredTime"].as_i64())
                    .unwrap_or(0),
                is_mine: sender == my_mid,
                sent: true,
                failed: false,
                image_url: media_preview_url(message),
                sticker_url: message.sticker_url().ok(),
                reaction: None,
                reaction_count: 0,
            }
        })
        .collect();
    out.sort_by(|left, right| {
        left.created_time
            .cmp(&right.created_time)
            .then_with(|| left.id.cmp(&right.id))
    });
    out
}

pub async fn fetch_messages(client: &Client, chat_id: &str, limit: u32) -> Result<Vec<Message>> {
    let chat = Chat::new(client.clone(), line_rs::tv!({"chatMid": chat_id}));
    let messages = chat.fetch_messages(limit.max(1) as i32).await?;
    let my_mid = client.mid().unwrap_or_default();
    Ok(messages_from_talk(chat_id, &messages, &my_mid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use line_rs::BaseClient;
    use line_rs::Device;
    use line_rs::tv;

    fn names() -> HashMap<String, ChatMeta> {
        let mut names = HashMap::new();
        names.insert(
            "u2".into(),
            ChatMeta {
                name: "Mimie".into(),
                avatar_url: Some("/picture".into()),
            },
        );
        names
    }

    #[test]
    fn classifies_mids() {
        assert_eq!(chat_kind("u123"), ChatKind::Dm);
        assert_eq!(chat_kind("c123"), ChatKind::Group);
        assert_eq!(chat_kind("r123"), ChatKind::Group);
        assert_eq!(chat_kind("s123"), ChatKind::OpenChat);
    }

    #[test]
    fn preview_prefers_text_and_labels_media() {
        assert_eq!(preview_for(Some(&tv!({"text": " hello "}))), "hello");
        assert_eq!(preview_for(Some(&tv!({"contentType": "IMAGE"}))), "รูปภาพ");
        assert_eq!(
            preview_for(Some(&tv!({"contentType": "STICKER"}))),
            "สติกเกอร์"
        );
        assert_eq!(preview_for(None), "");
    }

    #[test]
    fn maps_a_message_box_to_a_chat() {
        let raw = tv!({
            "id": "u2",
            "unreadCount": 3,
            "lastDeliveredMessageId": {"deliveredTime": 1000},
            "lastMessages": [{"text": "hello", "createdTime": 2000, "contentType": "NONE"}]
        });
        let chat = chat_from_box(&raw, &names()).expect("chat");
        assert_eq!(chat.id, "u2");
        assert_eq!(chat.kind, ChatKind::Dm);
        assert_eq!(chat.name, "Mimie");
        assert_eq!(chat.preview, "hello");
        assert_eq!(chat.unread, 3);
        assert_eq!(chat.last_message_time, 2000);
        assert_eq!(chat.avatar_url.as_deref(), Some("/picture"));
    }

    #[test]
    fn maps_image_preview_and_sticker_urls() {
        let client = Client::new(BaseClient::new(Device::Android).expect("base"));
        let image = TalkMessage::new(
            client.clone(),
            tv!({
                "id": "img", "from": "u2", "createdTime": 1, "contentType": "IMAGE",
                "contentMetadata": {"PREVIEW_URL": "https://obs.line-scdn.net/preview"}
            }),
        );
        let sticker = TalkMessage::new(
            client,
            tv!({
                "id": "stk", "from": "u2", "createdTime": 2, "contentType": "STICKER",
                "contentMetadata": {"STKID": "52", "STKVER": "1"}
            }),
        );
        let messages = messages_from_talk("u2", &[image, sticker], "u-me");
        assert_eq!(
            messages[0].image_url.as_deref(),
            Some("https://obs.line-scdn.net/preview")
        );
        assert!(
            messages[1]
                .sticker_url
                .as_deref()
                .unwrap_or("")
                .ends_with("sticker.png")
        );
    }

    #[test]
    fn maps_and_orders_decrypted_messages() {
        let client = Client::new(BaseClient::new(Device::Android).expect("base"));
        let late = TalkMessage::new(
            client.clone(),
            tv!({"id": "2", "from": "u2", "createdTime": 2000, "contentType": "NONE", "text": "late"}),
        );
        let mine = TalkMessage::new(
            client,
            tv!({"id": "3", "from": "u-me", "createdTime": 3000, "contentType": "NONE", "text": "mine"}),
        );
        let messages = messages_from_talk("u2", &[late, mine], "u-me");
        assert_eq!(
            messages.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["2", "3"]
        );
        assert_eq!(messages[0].content_type, "NONE");
        assert_eq!(messages[0].sender_id.as_deref(), Some("u2"));
        assert!(!messages[0].is_mine);
        assert!(messages[1].is_mine);
    }
}
