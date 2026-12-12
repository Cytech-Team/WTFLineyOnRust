use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use libadwaita as adw;
use libadwaita::prelude::*;

mod mock;

const APP_ID: &str = "dev.cytechteam.wtf-liney";

fn main() -> glib::ExitCode {
    let _ = adw::init();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,liney_gtk=debug".into()),
        )
        .init();
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| load_css());
    app.connect_activate(build_ui);
    app.run()
}

fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(include_str!("../resources/style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn build_ui(app: &adw::Application) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Liney — LINE, made for Linux. · 0.1.0 (Rust)")
        .default_width(1164)
        .default_height(792)
        .build();

    let shell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    shell.add_css_class("app-shell");
    shell.append(&nav_rail());
    shell.append(&chat_list_panel());
    shell.append(&conversation());
    window.set_content(Some(&shell));
    window.present();
}

fn nav_rail() -> gtk::Box {
    let rail = gtk::Box::new(gtk::Orientation::Vertical, 8);
    rail.add_css_class("nav-rail");
    rail.set_size_request(70, -1);
    rail.set_valign(gtk::Align::Fill);

    let brand = gtk::Box::new(gtk::Orientation::Vertical, 2);
    brand.add_css_class("rail-brand");
    brand.set_halign(gtk::Align::Center);
    brand.append(&brand_mark());
    rail.append(&brand);

    rail.append(&rail_button("chat-bubbles-symbolic", "แชท", true));
    rail.append(&rail_button("system-users-symbolic", "เพื่อน", false));
    rail.append(&rail_button("starred-symbolic", "OpenChat", false));
    rail.append(&rail_button("call-start-symbolic", "โทร", false));

    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    rail.append(&spacer);

    rail.append(&rail_button("preferences-system-notifications-symbolic", "ยังไม่อ่าน", false));
    rail.append(&rail_button("emblem-system-symbolic", "ตั้งค่า", false));
    rail
}

fn rail_button(icon: &str, label: &str, active: bool) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 3);
    content.set_halign(gtk::Align::Center);
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(21);
    let text = gtk::Label::new(Some(label));
    text.add_css_class("rail-label");
    content.append(&image);
    content.append(&text);
    let button = gtk::Button::builder().child(&content).build();
    button.add_css_class("rail-button");
    if active {
        button.add_css_class("active");
    }
    button.set_tooltip_text(Some(label));
    button
}

fn brand_mark() -> gtk::Box {
    let mark = avatar("L", "#20c96e", 38);
    mark.add_css_class("brand-mark");
    mark
}

fn chat_list_panel() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("chat-list-panel");
    panel.set_size_request(322, -1);

    let header = gtk::Box::new(gtk::Orientation::Vertical, 10);
    header.add_css_class("list-header");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let eyebrow = gtk::Label::new(Some("LINEY"));
    eyebrow.add_css_class("eyebrow");
    eyebrow.set_xalign(0.0);
    let title = gtk::Label::new(Some("แชท"));
    title.add_css_class("list-title");
    title.set_xalign(0.0);
    titles.append(&eyebrow);
    titles.append(&title);
    top.append(&titles);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    top.append(&spacer);
    let new_chat = gtk::Button::with_label("+");
    new_chat.add_css_class("new-chat-button");
    top.append(&new_chat);
    header.append(&top);

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("ค้นหาแชตหรือเพื่อน"));
    search.add_css_class("search-entry");
    header.append(&search);

    let filters = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    filters.add_css_class("filter-row");
    filters.append(&chip("ทั้งหมด", true));
    filters.append(&chip("ยังไม่อ่าน", false));
    filters.append(&chip("บอท", false));
    filters.append(&chip("เพิ่มเติม", false));
    header.append(&filters);
    panel.append(&header);

    let list = gtk::ListBox::new();
    list.add_css_class("chat-list");
    list.set_selection_mode(gtk::SelectionMode::Single);
    for (index, chat) in mock::CHATS.iter().enumerate() {
        let row = chat_row(chat);
        list.append(&row);
        if index == 1 {
            list.select_row(Some(&row));
        }
    }
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&list)
        .vexpand(true)
        .build();
    panel.append(&scroller);
    panel
}

fn chip(label: &str, active: bool) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.add_css_class("filter-chip");
    if active {
        button.add_css_class("active");
    }
    button
}

fn chat_row(chat: &mock::ChatRow) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(true);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.add_css_class("chat-row");
    let avatar = avatar(chat.initials, chat.color, 42);
    if chat.online {
        avatar.add_css_class("online");
    }
    content.append(&avatar);

    let copy = gtk::Box::new(gtk::Orientation::Vertical, 4);
    copy.set_hexpand(true);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let name = gtk::Label::new(Some(chat.name));
    name.add_css_class("chat-name");
    name.set_xalign(0.0);
    name.set_hexpand(true);
    name.set_ellipsize(pango::EllipsizeMode::End);
    let time = gtk::Label::new(Some(chat.time));
    time.add_css_class("chat-time");
    top.append(&name);
    top.append(&time);
    copy.append(&top);

    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let preview = gtk::Label::new(Some(chat.preview));
    preview.add_css_class("chat-preview");
    preview.set_xalign(0.0);
    preview.set_hexpand(true);
    preview.set_ellipsize(pango::EllipsizeMode::End);
    bottom.append(&preview);
    if let Some(unread) = chat.unread {
        let badge = gtk::Label::new(Some(&unread.to_string()));
        badge.add_css_class("unread-badge");
        bottom.append(&badge);
    }
    copy.append(&bottom);
    content.append(&copy);
    row.set_child(Some(&content));
    row
}

fn conversation() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("conversation");
    panel.set_hexpand(true);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.add_css_class("conv-header");
    header.append(&avatar("ท", "#6f4a35", 40));
    let person = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let name = gtk::Label::new(Some("ทับสิบสับทิบบิสบัท"));
    name.add_css_class("conv-name");
    name.set_xalign(0.0);
    let status = gtk::Label::new(Some("กลุ่ม · LINE"));
    status.add_css_class("conv-status");
    status.set_xalign(0.0);
    person.append(&name);
    person.append(&status);
    header.append(&person);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    header.append(&spacer);
    for (icon, label) in [
        ("system-search-symbolic", "ค้นหา"),
        ("call-start-symbolic", "โทร"),
        ("camera-video-symbolic", "วิดีโอ"),
        ("view-more-symbolic", "เพิ่มเติม"),
    ] {
        header.append(&icon_button(icon, label));
    }
    panel.append(&header);

    let messages = gtk::Box::new(gtk::Orientation::Vertical, 8);
    messages.add_css_class("message-stage");
    let divider = gtk::Label::new(Some("14:20"));
    divider.add_css_class("date-divider");
    messages.append(&divider);
    for message in mock::MESSAGES {
        messages.append(&message_row(message));
    }
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&messages)
        .vexpand(true)
        .build();
    panel.append(&scroller);
    panel.append(&composer());
    panel
}

fn icon_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::builder().icon_name(icon).build();
    button.add_css_class("icon-button");
    button.set_tooltip_text(Some(label));
    button
}

fn message_row(message: &mock::MessageRow) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    row.add_css_class("message-row");
    if message.mine {
        row.add_css_class("mine");
        row.set_halign(gtk::Align::End);
    }
    if !message.mine {
        row.append(&avatar(message.initials, message.color, 30));
    }
    let cluster = gtk::Box::new(gtk::Orientation::Vertical, 4);
    cluster.add_css_class("message-cluster");
    if !message.mine {
        let sender = gtk::Label::new(Some(message.sender));
        sender.add_css_class("message-sender");
        sender.set_xalign(0.0);
        cluster.append(&sender);
    }
    let bubble = gtk::Label::new(Some(message.text));
    bubble.add_css_class("bubble");
    bubble.set_wrap(true);
    bubble.set_xalign(0.0);
    bubble.set_selectable(true);
    cluster.append(&bubble);
    let time = gtk::Label::new(Some(message.time));
    time.add_css_class("message-time");
    time.set_xalign(if message.mine { 1.0 } else { 0.0 });
    cluster.append(&time);
    row.append(&cluster);
    row
}

fn composer() -> gtk::Box {
    let area = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    area.add_css_class("composer");
    for icon in ["mail-attachment-symbolic", "insert-image-symbolic", "face-smile-symbolic"] {
        area.append(&icon_button(icon, "แนบ"));
    }
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("ส่งข้อความถึง ทับสิบสับทิบบิสบัท"));
    entry.set_hexpand(true);
    entry.add_css_class("composer-entry");
    area.append(&entry);
    let send = gtk::Button::builder().icon_name("mail-send-symbolic").build();
    send.add_css_class("send-button");
    send.set_tooltip_text(Some("ส่ง"));
    area.append(&send);
    area
}

fn avatar(initials: &str, color: &str, size: i32) -> gtk::Box {
    let avatar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    avatar.add_css_class("avatar");
    avatar.set_size_request(size, size);
    avatar.set_halign(gtk::Align::Center);
    avatar.set_valign(gtk::Align::Center);
    // Colors come from a per-row CSS class-free inline provider to keep the
    // mock readable; real avatars become textures in M1.
    let provider = gtk::CssProvider::new();
    provider.load_from_data(&format!(".avatar {{ background: {}; }}", color));
    // The provider is intentionally scoped to this widget.
    avatar.style_context().add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    let label = gtk::Label::new(Some(initials));
    label.add_css_class("avatar-initials");
    avatar.append(&label);
    avatar
}
