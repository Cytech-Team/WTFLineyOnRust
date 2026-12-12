//! Mock data for the pure-Rust UI rewrite. Replaced by liney-core queries in M1.

pub struct ChatRow {
    pub name: &'static str,
    pub preview: &'static str,
    pub time: &'static str,
    pub unread: Option<u32>,
    pub online: bool,
    pub color: &'static str,
    pub initials: &'static str,
}

pub const CHATS: &[ChatRow] = &[
    ChatRow { name: "LINE TODAY", preview: "ดาราบ! เทศกาล 12.12 ตัวแม่โคดค่าธรรมเนียมโอน /...", time: "15:01", unread: None, online: false, color: "#1f2a37", initials: "L" },
    ChatRow { name: "ทับสิบสับทิบบิสบัท", preview: "สติกเกอร์", time: "15:48", unread: None, online: true, color: "#6f4a35", initials: "ท" },
    ChatRow { name: "Mimie Picha", preview: "เอาผมัย", time: "14:30", unread: None, online: false, color: "#5b4a7a", initials: "M" },
    ChatRow { name: "LINE SHOPPING", preview: "ตัวต่อปนาครบ จบทีมีสตี้ป์", time: "16:00", unread: Some(8), online: false, color: "#1f9d55", initials: "L" },
    ChatRow { name: "LINE TODAY WEALTH", preview: "เงินลงทุนโลก 20 ล้านล้าน ไทยอยู่จุดไหนของ...", time: "12:36", unread: Some(8), online: false, color: "#111827", initials: "W" },
    ChatRow { name: "บิ้นเทิง TODAY", preview: "ตากัง แฟนคลับจีนชุ่มแป๊ะ เพราะเองดังยอดท...", time: "12:35", unread: Some(8), online: false, color: "#e0388f", initials: "บ" },
    ChatRow { name: "Dad & sisters", preview: "รูปภาพ", time: "12:31", unread: None, online: false, color: "#c46a6a", initials: "D" },
    ChatRow { name: "LINE MELODY", preview: "Top 5 เสียงรอสายที่คนใช้มากที่สุด ✨", time: "12:31", unread: Some(8), online: false, color: "#22c96e", initials: "L" },
];

pub struct MessageRow {
    pub sender: &'static str,
    pub text: &'static str,
    pub time: &'static str,
    pub mine: bool,
    pub color: &'static str,
    pub initials: &'static str,
}

pub const MESSAGES: &[MessageRow] = &[
    MessageRow { sender: "มยอึ", text: "เลสกี้", time: "14:19", mine: false, color: "#5b4a7a", initials: "ม" },
    MessageRow { sender: "มยอึ", text: "พุดวิส่า", time: "14:19", mine: false, color: "#5b4a7a", initials: "ม" },
    MessageRow { sender: "มยอึ", text: "4900", time: "14:19", mine: false, color: "#5b4a7a", initials: "ม" },
    MessageRow { sender: "มยอึ", text: "หาร10คน", time: "14:20", mine: false, color: "#5b4a7a", initials: "ม" },
    MessageRow { sender: "มยอึ", text: "มัดจำคนละ2000", time: "14:20", mine: false, color: "#5b4a7a", initials: "ม" },
    MessageRow { sender: "Poon 3", text: "😀", time: "14:55", mine: false, color: "#6f4a35", initials: "P" },
    MessageRow { sender: "คุณ", text: "รับทราบครับ", time: "14:56", mine: true, color: "#20c96e", initials: "You" },
];
