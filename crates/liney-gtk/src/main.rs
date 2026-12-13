use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chrono::{Datelike, TimeZone};

use gtk::gdk::prelude::*;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use libadwaita as adw;
use libadwaita::prelude::*;

use liney_core::events::CoreEvent;
use liney_core::models::{Chat, ChatKind, Message};
use liney_core::paths::AppPaths;
use liney_core::runtime::{CoreCommand, CoreHandle, CoreOptions, LoginState};

mod lucide;

const APP_ID: &str = "dev.cytechteam.wtf-liney";

fn main() -> glib::ExitCode {
    // Session JSON, SQLite WAL/SHM and temporary files must never be
    // world-readable. GTK and line-rs create files during this process.
    unsafe {
        libc::umask(0o077);
    }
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
    provider.load_from_string(include_str!("../resources/style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

struct AppState {
    core: Rc<CoreHandle>,
    chats: Vec<Chat>,
    current_chat: Option<String>,
    stack: gtk::Stack,
    list: gtk::ListBox,
    list_stack: gtk::Stack,
    header_slot: gtk::Box,
    header_name: gtk::Label,
    header_status: gtk::Label,
    messages: gtk::Box,
    messages_scroller: gtk::ScrolledWindow,
    composer: gtk::Entry,
    send_button: gtk::Button,
    search: gtk::SearchEntry,
    login_status: gtk::Label,
    login_idle_title: gtk::Label,
    login_pin: gtk::Label,
    pin_card: gtk::Box,
    login_button: gtk::Button,
    login_stack: gtk::Stack,
    qr_stack: gtk::Stack,
    qr_tab: gtk::Button,
    email_tab: gtk::Button,
    email_entry: gtk::Entry,
    password_entry: gtk::Entry,
    email_button: gtk::Button,
    login_error: gtk::Label,
    consent: gtk::CheckButton,
    login_busy: bool,
    qr_slot: Rc<RefCell<Option<qrcodegen::QrCode>>>,
    login_area: gtk::DrawingArea,
    list_unread: gtk::Label,
    list_mark_read: gtk::Button,
    history_pill: gtk::Button,
    rail_badge: gtk::Label,
    auth_button: gtk::Button,
    authenticated: bool,
    avatars: HashMap<String, Pixbuf>,
    media: HashMap<String, Pixbuf>,
    current_messages: Vec<Message>,
    compact: bool,
    settings_overlay: gtk::Overlay,
}

fn build_ui(app: &adw::Application) {
    let paths = match AppPaths::discover() {
        Ok(paths) => paths,
        Err(error) => {
            tracing::error!(%error, "cannot resolve app paths");
            return;
        }
    };
    let mut core = match liney_core::runtime::spawn(CoreOptions::new(paths)) {
        Ok(core) => core,
        Err(error) => {
            tracing::error!(%error, "cannot start core runtime");
            return;
        }
    };
    let events = core.take_events();
    let core = Rc::new(core);

    let list = gtk::ListBox::new();
    list.add_css_class("chat-list");
    list.set_selection_mode(gtk::SelectionMode::Single);

    let list_stack = gtk::Stack::new();
    list_stack.set_vexpand(true);
    let list_scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&list)
        .vexpand(true)
        .build();
    list_stack.add_named(&list_scroller, Some("list"));
    let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
    empty.set_valign(gtk::Align::Center);
    empty.set_halign(gtk::Align::Center);
    let empty_title = gtk::Label::new(Some("ยังไม่มีแชท"));
    empty_title.add_css_class("empty-title");
    let empty_detail = gtk::Label::new(Some("เข้าสู่ระบบเพื่อโหลดรายการแชท"));
    empty_detail.add_css_class("empty-detail");
    empty.append(&empty_title);
    empty.append(&empty_detail);
    list_stack.add_named(&empty, Some("empty"));
    list_stack.set_visible_child_name("empty");

    let header_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    header_slot.set_size_request(40, 40);
    let header_name = gtk::Label::new(Some("เลือกแชท"));
    header_name.add_css_class("conv-name");
    header_name.set_xalign(0.0);
    let header_status = gtk::Label::new(Some("ยังไม่ได้เลือกแชท"));
    header_status.add_css_class("conv-status");
    header_status.set_xalign(0.0);

    let messages = gtk::Box::new(gtk::Orientation::Vertical, 0);
    messages.add_css_class("message-stage");
    let messages_scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&messages)
        .vexpand(true)
        .build();

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("ค้นหาแชตหรือเพื่อน"));
    search.add_css_class("search-entry");
    let composer = gtk::Entry::new();
    composer.set_placeholder_text(Some("เลือกแชทเพื่ออ่านข้อความ"));
    composer.set_sensitive(false);
    composer.add_css_class("composer-entry");
    composer.set_hexpand(true);
    composer.set_valign(gtk::Align::Center);
    let send_image = lucide_image("send", 18, "#ffffff");
    let send_button = gtk::Button::builder().child(&send_image).build();
    send_button.add_css_class("send-button");
    send_button.set_valign(gtk::Align::Center);
    send_button.set_halign(gtk::Align::End);
    send_button.set_vexpand(false);
    send_button.set_size_request(40, 40);
    send_button.set_tooltip_text(Some("ส่ง"));
    send_button.set_sensitive(false);

    let login_idle_title = gtk::Label::new(Some("LINE engine พร้อม"));
    login_idle_title.add_css_class("login-idle-title");
    let login_status = gtk::Label::new(Some("สร้าง QR Code แล้วสแกนจากมือถือเพียงครั้งแรก"));
    login_status.add_css_class("login-status");
    login_status.set_wrap(true);
    login_status.set_max_width_chars(46);
    login_status.set_justify(gtk::Justification::Center);
    let login_pin = gtk::Label::new(None);
    login_pin.add_css_class("login-pin");
    let pin_card = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    pin_card.add_css_class("pin-card");
    let pin_label = gtk::Label::new(Some("รหัสยืนยันจาก LINE"));
    pin_label.add_css_class("pin-card-label");
    pin_label.set_xalign(0.0);
    pin_card.append(&pin_label);
    pin_card.append(&login_pin);
    pin_card.set_visible(false);
    let login_button = auth_button("qr-code", "สร้าง QR Code");
    login_button.set_sensitive(false);
    let qr_slot = Rc::new(RefCell::new(None));
    let login_area = gtk::DrawingArea::new();
    login_area.set_content_width(188);
    login_area.set_content_height(188);
    login_area.set_halign(gtk::Align::Center);
    login_area.set_valign(gtk::Align::Center);
    {
        let slot = qr_slot.clone();
        login_area.set_draw_func(move |_, cr, width, height| {
            draw_qr(&slot, cr, width, height);
        });
    }
    let qr_stack = gtk::Stack::new();
    qr_stack.set_vhomogeneous(false);
    qr_stack.set_hhomogeneous(false);
    let login_stack = gtk::Stack::new();
    login_stack.set_vhomogeneous(false);
    login_stack.set_hhomogeneous(false);
    login_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    let qr_tab = login_tab("qr-code", "QR Code", true);
    let email_tab = login_tab("mail", "Email / Password", false);
    let email_entry = gtk::Entry::new();
    email_entry.set_placeholder_text(Some("name@example.com"));
    email_entry.set_input_purpose(gtk::InputPurpose::Email);
    email_entry.add_css_class("login-input");
    email_entry.set_width_chars(30);
    let password_entry = gtk::Entry::new();
    password_entry.set_placeholder_text(Some("กรอกรหัสผ่าน"));
    password_entry.set_input_purpose(gtk::InputPurpose::Password);
    password_entry.set_visibility(false);
    password_entry.add_css_class("login-input");
    password_entry.set_width_chars(24);
    let email_button = auth_button("log-in", "เข้าสู่ระบบด้วย Email");
    email_button.set_sensitive(false);
    let login_error = gtk::Label::new(None);
    login_error.add_css_class("auth-error");
    login_error.set_wrap(true);
    login_error.set_max_width_chars(50);
    login_error.set_xalign(0.0);
    login_error.set_visible(false);
    let consent = gtk::CheckButton::new();

    let list_unread = gtk::Label::new(None);
    list_unread.add_css_class("list-unread-count");
    list_unread.set_visible(false);

    let mark_image = lucide_image("check-check", 19, "#9aa5b5");
    let list_mark_read = gtk::Button::builder().child(&mark_image).build();
    list_mark_read.add_css_class("list-mark-read");
    list_mark_read.set_size_request(38, 38);
    list_mark_read.set_tooltip_text(Some("ทำเครื่องหมายว่าอ่านทั้งหมด"));
    list_mark_read.set_visible(false);
    attach_hover_icon(
        &list_mark_read,
        &mark_image,
        "check-check",
        19,
        2.0,
        "#9aa5b5",
        "#12b85e",
    );

    let history_pill = gtk::Button::new();
    history_pill.add_css_class("history-pill");
    let history_content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let history_text = gtk::Label::new(Some("โหลดข้อความเก่าไม่สำเร็จ"));
    let history_retry = gtk::Label::new(Some("ลองอีกครั้ง"));
    history_retry.add_css_class("history-retry");
    history_content.append(&history_text);
    history_content.append(&history_retry);
    history_pill.set_child(Some(&history_content));
    history_pill.set_halign(gtk::Align::Center);
    history_pill.set_valign(gtk::Align::Start);
    history_pill.set_margin_top(80);
    history_pill.set_visible(false);

    let settings_overlay = gtk::Overlay::new();
    settings_overlay.set_visible(false);
    settings_overlay.set_hexpand(true);
    settings_overlay.set_vexpand(true);
    settings_overlay.set_halign(gtk::Align::Fill);
    settings_overlay.set_valign(gtk::Align::Fill);

    let rail_badge = gtk::Label::new(None);
    rail_badge.add_css_class("rail-badge");
    rail_badge.set_can_target(false);
    rail_badge.set_visible(false);

    let auth_button = gtk::Button::with_label("ออฟไลน์ · เข้าสู่ระบบ");
    auth_button.add_css_class("auth-pill");
    auth_button.set_valign(gtk::Align::End);
    auth_button.set_halign(gtk::Align::End);
    auth_button.set_margin_end(24);
    auth_button.set_margin_bottom(7);
    auth_button.set_tooltip_text(Some("เชื่อมต่อ LINE อีกครั้ง"));
    auth_button.set_visible(false);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);

    let state = Rc::new(RefCell::new(AppState {
        core,
        chats: Vec::new(),
        current_chat: None,
        stack: stack.clone(),
        list: list.clone(),
        list_stack: list_stack.clone(),
        header_slot: header_slot.clone(),
        header_name: header_name.clone(),
        header_status: header_status.clone(),
        messages: messages.clone(),
        messages_scroller: messages_scroller.clone(),
        composer: composer.clone(),
        send_button: send_button.clone(),
        search: search.clone(),
        login_status: login_status.clone(),
        login_idle_title: login_idle_title.clone(),
        login_pin: login_pin.clone(),
        pin_card: pin_card.clone(),
        login_button: login_button.clone(),
        login_stack: login_stack.clone(),
        qr_stack: qr_stack.clone(),
        qr_tab: qr_tab.clone(),
        email_tab: email_tab.clone(),
        email_entry: email_entry.clone(),
        password_entry: password_entry.clone(),
        email_button: email_button.clone(),
        login_error: login_error.clone(),
        consent: consent.clone(),
        login_busy: false,
        qr_slot: qr_slot.clone(),
        login_area: login_area.clone(),
        list_unread: list_unread.clone(),
        list_mark_read: list_mark_read.clone(),
        history_pill: history_pill.clone(),
        rail_badge: rail_badge.clone(),
        auth_button: auth_button.clone(),
        authenticated: false,
        avatars: HashMap::new(),
        media: HashMap::new(),
        current_messages: Vec::new(),
        compact: true,
        settings_overlay: settings_overlay.clone(),
    }));

    state.borrow().show_empty_conversation();
    connect_signals(&state);
    populate_settings_overlay(&state);
    let main_page = build_main_page(&state);
    let main_overlay = gtk::Overlay::new();
    main_overlay.set_child(Some(&main_page));
    main_overlay.add_overlay(&state.borrow().settings_overlay);
    let login_page = build_login_page(&state);
    stack.add_named(&main_overlay, Some("main"));
    stack.add_named(&login_page, Some("login"));
    stack.set_visible_child_name("main");

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Liney")
        .default_width(1160)
        .default_height(760)
        .build();
    window.set_content(Some(&stack));
    window.present();

    {
        let state = state.clone();
        let window = window.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(400), move || {
            let compact = window.width() < 1200;
            let mut state = state.borrow_mut();
            if state.compact != compact {
                state.compact = compact;
                let messages = state.current_messages.clone();
                state.set_messages(&messages);
            }
            glib::ControlFlow::Continue
        });
    }

    if let Some(mut events) = events {
        let event_state = state.clone();
        glib::spawn_future_local(async move {
            while let Some(event) = events.recv().await {
                handle_core_event(&event_state, event);
            }
        });
    }
}

fn connect_signals(state: &Rc<RefCell<AppState>>) {
    {
        let list = state.borrow().list.clone();
        let state = state.clone();
        list.connect_row_selected(move |_, row| {
            let Some(row) = row else {
                return;
            };
            let chat_id = row.widget_name().to_string();
            if chat_id.is_empty() {
                return;
            }
            let already_current = state.borrow().current_chat.as_deref() == Some(chat_id.as_str());
            let chat = {
                let state = state.borrow();
                state.chats.iter().find(|chat| chat.id == chat_id).cloned()
            };
            let Some(chat) = chat else {
                return;
            };
            {
                let mut state = state.borrow_mut();
                state.current_chat = Some(chat.id.clone());
                state.set_conversation(&chat);
            }
            if already_current {
                return;
            }
            state.borrow().clear_messages("กำลังโหลดข้อความ...");
            state.borrow().core.send(CoreCommand::LoadMessages {
                chat_id: chat.id,
                limit: 80,
            });
        });
    }
    {
        let login_button = state.borrow().login_button.clone();
        let state = state.clone();
        login_button.connect_clicked(move |_| start_qr_login(&state));
    }
    {
        let auth_button = state.borrow().auth_button.clone();
        let state = state.clone();
        auth_button.connect_clicked(move |_| {
            state.borrow().stack.set_visible_child_name("login");
        });
    }
    {
        let mark_read = state.borrow().list_mark_read.clone();
        let state = state.clone();
        mark_read.connect_clicked(move |_| {
            state.borrow().core.send(CoreCommand::MarkAllRead);
        });
    }
    {
        let history = state.borrow().history_pill.clone();
        let state = state.clone();
        history.connect_clicked(move |_| {
            let state = state.borrow();
            if let Some(chat_id) = state.current_chat.clone() {
                state
                    .core
                    .send(CoreCommand::LoadMessages { chat_id, limit: 80 });
            }
        });
    }
    {
        let qr_tab = state.borrow().qr_tab.clone();
        let state = state.clone();
        qr_tab.connect_clicked(move |_| set_login_mode(&state, false));
    }
    {
        let email_tab = state.borrow().email_tab.clone();
        let state = state.clone();
        email_tab.connect_clicked(move |_| set_login_mode(&state, true));
    }
    {
        let email_button = state.borrow().email_button.clone();
        let state = state.clone();
        email_button.connect_clicked(move |_| submit_password_login(&state));
    }
    {
        let password_entry = state.borrow().password_entry.clone();
        let state = state.clone();
        password_entry.connect_activate(move |_| submit_password_login(&state));
    }
    {
        let email_entry = state.borrow().email_entry.clone();
        let state = state.clone();
        email_entry.connect_changed(move |_| state.borrow().refresh_login_buttons());
    }
    {
        let password_entry = state.borrow().password_entry.clone();
        let state = state.clone();
        password_entry.connect_changed(move |_| state.borrow().refresh_login_buttons());
    }
    {
        let consent = state.borrow().consent.clone();
        let state = state.clone();
        consent.connect_toggled(move |_| state.borrow().refresh_login_buttons());
    }
    {
        let composer = state.borrow().composer.clone();
        let state = state.clone();
        composer.connect_activate(move |_| submit_composer(&state));
    }
    {
        let send_button = state.borrow().send_button.clone();
        let state = state.clone();
        send_button.connect_clicked(move |_| submit_composer(&state));
    }
    {
        let search = state.borrow().search.clone();
        let state = state.clone();
        search.connect_search_changed(move |_| {
            state.borrow().apply_filter();
        });
    }
}

fn set_login_mode(state: &Rc<RefCell<AppState>>, email: bool) {
    let state = state.borrow();
    state
        .login_stack
        .set_visible_child_name(if email { "email" } else { "qr" });
    state.login_button.set_visible(!email);
    set_login_tab_content(&state.qr_tab, "qr-code", "QR Code", !email);
    set_login_tab_content(&state.email_tab, "mail", "Email / Password", email);
    if email {
        state.email_tab.add_css_class("active");
        state.qr_tab.remove_css_class("active");
    } else {
        state.qr_tab.add_css_class("active");
        state.email_tab.remove_css_class("active");
    }
}

fn start_qr_login(state: &Rc<RefCell<AppState>>) {
    let mut state = state.borrow_mut();
    if state.login_busy || !state.consent.is_active() {
        return;
    }
    state.login_busy = true;
    state.login_error.set_visible(false);
    state.login_idle_title.set_text("กำลังสร้าง QR Code");
    state.login_status.set_text("รอการยืนยันจาก LINE…");
    state.qr_stack.set_visible_child_name("idle");
    state.pin_card.set_visible(false);
    state.refresh_login_buttons();
    state.core.send(CoreCommand::StartQrLogin);
}

fn submit_password_login(state: &Rc<RefCell<AppState>>) {
    let (email, password) = {
        let state = state.borrow();
        if state.login_busy || !state.consent.is_active() {
            return;
        }
        (
            state.email_entry.text().trim().to_string(),
            state.password_entry.text().to_string(),
        )
    };
    if email.is_empty() || password.is_empty() {
        let state = state.borrow();
        state.login_error.set_text("กรอกอีเมลและรหัสผ่านก่อนเข้าสู่ระบบ");
        state.login_error.set_visible(true);
        return;
    }
    let mut state = state.borrow_mut();
    state.login_busy = true;
    state.login_error.set_visible(false);
    set_auth_button_content(&state.email_button, "log-in", "กำลังตรวจสอบบัญชี…");
    state.pin_card.set_visible(false);
    state.refresh_login_buttons();
    state
        .core
        .send(CoreCommand::StartPasswordLogin { email, password });
}

fn submit_composer(state: &Rc<RefCell<AppState>>) {
    let (text, chat_id) = {
        let state = state.borrow();
        (
            state.composer.text().to_string(),
            state.current_chat.clone(),
        )
    };
    let Some(chat_id) = chat_id else {
        return;
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return;
    }
    state.borrow().composer.set_text("");
    state
        .borrow()
        .core
        .send(CoreCommand::SendMessage { chat_id, text });
}

fn build_main_page(state: &Rc<RefCell<AppState>>) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let shell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    shell.add_css_class("app-shell");
    shell.set_homogeneous(false);
    let rail = nav_rail(state);
    rail.set_hexpand(false);
    let chats = chat_panel(state);
    chats.set_hexpand(false);
    let conversation = conversation_panel(state);
    conversation.set_hexpand(true);
    shell.append(&rail);
    shell.append(&chats);
    shell.append(&conversation);
    page.append(&shell);
    page
}

fn nav_rail(state: &Rc<RefCell<AppState>>) -> gtk::Box {
    let rail = gtk::Box::new(gtk::Orientation::Vertical, 5);
    rail.add_css_class("nav-rail");
    rail.set_size_request(64, -1);
    rail.set_valign(gtk::Align::Fill);

    let brand = gtk::Box::new(gtk::Orientation::Vertical, 2);
    brand.add_css_class("rail-brand");
    brand.set_halign(gtk::Align::Center);
    brand.append(&brand_mark());
    rail.append(&brand);

    rail.append(&rail_button("message-circle", "แชท", true, None));
    rail.append(&rail_button("users", "เพื่อน", false, None));
    rail.append(&rail_button("sparkles", "OpenChat", false, None));
    rail.append(&rail_button("phone", "โทร", false, None));

    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    rail.append(&spacer);

    let badge = state.borrow().rail_badge.clone();
    rail.append(&rail_button("bell", "ยังไม่อ่าน", false, Some(&badge)));
    let settings_button = rail_button("settings", "ตั้งค่า", false, None);
    {
        let state = state.clone();
        settings_button.connect_clicked(move |_| {
            state.borrow().settings_overlay.set_visible(true);
        });
    }
    rail.append(&settings_button);
    rail
}

fn rail_button(icon: &str, label: &str, active: bool, badge: Option<&gtk::Label>) -> gtk::Button {
    let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bar.add_css_class("rail-bar");
    bar.set_size_request(3, 27);
    bar.set_valign(gtk::Align::Center);

    let (icon_size, stroke) = if matches!(icon, "bell" | "settings") {
        (19, 2.0)
    } else {
        (20, 1.9)
    };
    let image = lucide_image_stroke(
        icon,
        icon_size,
        if active { "#6aefaa" } else { "#c0cad9" },
        stroke,
    );
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
    inner.add_css_class("rail-inner");
    inner.set_halign(gtk::Align::Center);
    inner.set_valign(gtk::Align::Center);
    inner.append(&image);
    let caption = gtk::Label::new(Some(label));
    caption.add_css_class("rail-label");
    inner.append(&caption);

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.append(&bar);
    content.append(&inner);
    inner.set_hexpand(true);

    let child: gtk::Widget = match badge {
        Some(badge) => {
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&content));
            badge.set_halign(gtk::Align::End);
            badge.set_valign(gtk::Align::Start);
            badge.set_margin_end(7);
            badge.set_margin_top(4);
            overlay.add_overlay(badge);
            overlay.upcast()
        }
        None => content.upcast(),
    };
    let button = gtk::Button::builder().child(&child).build();
    button.add_css_class("rail-button");
    button.set_size_request(64, 52);
    if active {
        button.add_css_class("active");
    }
    button.set_tooltip_text(Some(label));
    attach_hover_icon(
        &button,
        &image,
        icon,
        icon_size,
        stroke,
        if active { "#6aefaa" } else { "#c0cad9" },
        "#ffffff",
    );
    button
}

fn lucide_image(name: &str, size: i32, color: &str) -> gtk::Image {
    lucide_image_stroke(name, size, color, 2.0)
}

fn lucide_image_stroke(name: &str, size: i32, color: &str, stroke: f64) -> gtk::Image {
    let image = gtk::Image::new();
    apply_lucide(&image, name, size, color, stroke);
    image
}

fn apply_lucide(image: &gtk::Image, name: &str, size: i32, color: &str, stroke: f64) {
    image.set_size_request(size, size);
    let Some(inner) = lucide::svg_inner(name) else {
        return;
    };
    let pixel = size.max(1) * 2;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pixel}" height="{pixel}" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"#
    );
    let bytes = glib::Bytes::from(svg.as_bytes());
    let stream = gtk::gio::MemoryInputStream::from_bytes(&bytes);
    if let Ok(pixbuf) = Pixbuf::from_stream(&stream, gtk::gio::Cancellable::NONE) {
        let texture = gdk::Texture::for_pixbuf(&pixbuf);
        image.set_paintable(Some(&texture));
        image.set_pixel_size(size);
    }
}

fn attach_hover_icon(
    widget: &impl IsA<gtk::Widget>,
    image: &gtk::Image,
    name: &str,
    size: i32,
    stroke: f64,
    normal: &str,
    hover: &str,
) {
    let motion = gtk::EventControllerMotion::new();
    let enter_image = image.clone();
    let leave_image = image.clone();
    let enter_name = name.to_string();
    let leave_name = name.to_string();
    let normal = normal.to_string();
    let hover = hover.to_string();
    motion.connect_enter(move |_, _, _| {
        apply_lucide(&enter_image, &enter_name, size, &hover, stroke);
    });
    motion.connect_leave(move |_| {
        apply_lucide(&leave_image, &leave_name, size, &normal, stroke);
    });
    widget.add_controller(motion);
}

fn brand_logo(size: i32) -> gtk::Widget {
    let bytes = glib::Bytes::from_static(include_bytes!("../resources/liney-logo.png"));
    match gdk::Texture::from_bytes(&bytes) {
        Ok(texture) => {
            let image = gtk::Image::from_paintable(Some(&texture));
            image.set_pixel_size(size);
            image.set_size_request(size, size);
            image.upcast()
        }
        Err(_) => avatar("L", "avatar-c2", size).upcast(),
    }
}

fn brand_mark() -> gtk::Box {
    let brand = gtk::Box::new(gtk::Orientation::Vertical, 0);
    brand.add_css_class("brand-mark");
    brand.set_size_request(42, 42);
    brand.append(&brand_logo(42));
    brand
}

fn chat_panel(state: &Rc<RefCell<AppState>>) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("chat-list-panel");
    panel.set_size_request(336, -1);

    let header = gtk::Box::new(gtk::Orientation::Vertical, 10);
    header.add_css_class("list-header");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let eyebrow = gtk::Label::new(Some("LINEY"));
    eyebrow.add_css_class("eyebrow");
    eyebrow.set_xalign(0.0);
    let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::new(Some("แชท"));
    title.add_css_class("list-title");
    title.set_xalign(0.0);
    title_row.append(&title);
    state.borrow().list_unread.set_valign(gtk::Align::Center);
    title_row.append(&state.borrow().list_unread);
    titles.append(&eyebrow);
    titles.append(&title_row);
    top.append(&titles);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    top.append(&spacer);
    top.append(&state.borrow().list_mark_read);
    let plus = lucide_image("plus", 20, "#ffffff");
    let new_chat = gtk::Button::builder().child(&plus).build();
    new_chat.add_css_class("new-chat-button");
    new_chat.set_tooltip_text(Some("สร้างแชทใหม่ (M2)"));
    top.append(&new_chat);
    header.append(&top);

    let search = state.borrow().search.clone();
    let search_overlay = gtk::Overlay::new();
    search_overlay.set_child(Some(&search));
    let hint = gtk::Label::new(Some("Ctrl K"));
    hint.add_css_class("search-hint");
    hint.set_halign(gtk::Align::End);
    hint.set_valign(gtk::Align::Center);
    hint.set_margin_end(9);
    hint.set_can_target(false);
    search_overlay.add_overlay(&hint);
    {
        let hint = hint.clone();
        search.connect_search_changed(move |entry| {
            hint.set_visible(entry.text().is_empty());
        });
    }
    header.append(&search_overlay);
    panel.append(&header);

    let filters = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    filters.add_css_class("filter-row");
    filters.append(&chip("ทั้งหมด", true));
    filters.append(&chip("ยังไม่อ่าน", false));
    filters.append(&chip_with_icon("บอท", "bot", false));
    filters.append(&filter_more_chip());
    panel.append(&filters);
    panel.append(&state.borrow().list_stack);
    panel
}

fn filter_more_chip() -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    let more_icon = lucide_image("ellipsis", 16, "#9aa5b5");
    content.append(&more_icon);
    let label = gtk::Label::new(Some("เพิ่มเติม"));
    label.add_css_class("filter-more-label");
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_hexpand(true);
    label.set_xalign(0.0);
    content.append(&label);
    let chevron = lucide_image("chevron-down", 13, "#9aa5b5");
    content.append(&chevron);
    let button = gtk::Button::builder().child(&content).build();
    button.add_css_class("filter-chip");
    button.add_css_class("filter-more");
    button.set_hexpand(true);
    attach_hover_icon(
        &button, &more_icon, "ellipsis", 16, 2.0, "#9aa5b5", "#edf2f7",
    );
    attach_hover_icon(
        &button,
        &chevron,
        "chevron-down",
        13,
        2.0,
        "#9aa5b5",
        "#edf2f7",
    );
    button
}

fn chip_with_icon(label: &str, icon: &str, active: bool) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    let image = lucide_image(icon, 14, "#9aa5b5");
    content.append(&image);
    content.append(&gtk::Label::new(Some(label)));
    let button = gtk::Button::builder().child(&content).build();
    button.add_css_class("filter-chip");
    if active {
        button.add_css_class("active");
    }
    attach_hover_icon(&button, &image, icon, 14, 2.0, "#9aa5b5", "#edf2f7");
    button
}

fn chip(label: &str, active: bool) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.add_css_class("filter-chip");
    if active {
        button.add_css_class("active");
    }
    button
}

fn conversation_panel(state: &Rc<RefCell<AppState>>) -> gtk::Overlay {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("conversation");
    panel.set_hexpand(true);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.add_css_class("conv-header");
    header.set_size_request(-1, 74);
    header.set_valign(gtk::Align::Start);
    state.borrow().header_slot.set_valign(gtk::Align::Center);
    header.append(&state.borrow().header_slot);
    let person = gtk::Box::new(gtk::Orientation::Vertical, 2);
    person.set_valign(gtk::Align::Center);
    person.append(&state.borrow().header_name);
    person.append(&state.borrow().header_status);
    header.append(&person);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    header.append(&spacer);
    for (icon, label, size) in [
        ("search", "ค้นหา", 18),
        ("phone", "โทร", 18),
        ("video", "วิดีโอ", 19),
        ("ellipsis", "เพิ่มเติม", 20),
    ] {
        header.append(&icon_button_colored(icon, label, size, "#9aa5b5"));
    }
    panel.append(&header);
    panel.append(&state.borrow().messages_scroller);

    let composer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    composer.add_css_class("composer");
    for (icon, label) in [
        ("paperclip", "แนบไฟล์"),
        ("image", "รูปภาพ"),
        ("smile", "สติกเกอร์"),
    ] {
        composer.append(&icon_button_colored(icon, label, 19, "#6f7b8c"));
    }
    composer.append(&state.borrow().composer);
    composer.append(&state.borrow().send_button);
    panel.append(&composer);

    let overlay = gtk::Overlay::builder().child(&panel).build();
    overlay.set_vexpand(true);
    overlay.add_overlay(&state.borrow().history_pill);
    overlay.add_overlay(&state.borrow().auth_button);
    overlay
}

fn build_login_page(state: &Rc<RefCell<AppState>>) -> gtk::Overlay {
    let page = gtk::Overlay::new();
    page.set_vexpand(true);
    page.set_hexpand(true);
    let backdrop = gtk::Box::new(gtk::Orientation::Vertical, 0);
    backdrop.add_css_class("login-page");
    backdrop.set_vexpand(true);
    backdrop.set_hexpand(true);
    page.set_child(Some(&backdrop));

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("login-card");
    card.set_halign(gtk::Align::Center);
    card.set_valign(gtk::Align::Center);
    card.set_hexpand_set(true);
    card.set_hexpand(false);
    card.set_size_request(520, 621);

    let brand = gtk::Box::new(gtk::Orientation::Vertical, 0);
    brand.add_css_class("login-brand");
    brand.set_halign(gtk::Align::Center);
    brand.append(&brand_logo(54));
    card.append(&brand);

    let eyebrow = gtk::Label::new(Some(&format!("LINEJS · {}", client_identity_label())));
    eyebrow.add_css_class("eyebrow");
    eyebrow.set_halign(gtk::Align::Center);
    card.append(&eyebrow);

    let title = gtk::Label::new(Some("เชื่อมบัญชี LINE"));
    title.add_css_class("login-title");
    card.append(&title);

    let copy = gtk::Label::new(Some("ต้องเข้าสู่ระบบก่อนจึงจะใช้แชตและฟีเจอร์ของ Liney ได้"));
    copy.add_css_class("login-copy");
    copy.set_wrap(true);
    copy.set_width_chars(52);
    copy.set_max_width_chars(52);
    copy.set_justify(gtk::Justification::Center);
    card.append(&copy);

    let modes = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    modes.add_css_class("auth-mode-switch");
    modes.set_homogeneous(true);
    modes.append(&state.borrow().qr_tab);
    modes.append(&state.borrow().email_tab);
    card.append(&modes);

    let qr_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let idle = gtk::Box::new(gtk::Orientation::Vertical, 7);
    idle.add_css_class("auth-idle");
    idle.set_valign(gtk::Align::Center);
    idle.set_size_request(-1, 176);
    let idle_top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    idle_top.set_vexpand(true);
    idle.append(&idle_top);
    let idle_icon = gtk::Box::new(gtk::Orientation::Vertical, 0);
    idle_icon.add_css_class("auth-engine-icon");
    idle_icon.set_size_request(58, 58);
    idle_icon.set_halign(gtk::Align::Center);
    idle_icon.append(&lucide_image("qr-code", 27, "#129553"));
    idle.append(&idle_icon);
    idle.append(&state.borrow().login_idle_title);
    idle.append(&state.borrow().login_status);
    let idle_bottom = gtk::Box::new(gtk::Orientation::Vertical, 0);
    idle_bottom.set_vexpand(true);
    idle.append(&idle_bottom);

    let qr_zone = gtk::Box::new(gtk::Orientation::Vertical, 13);
    qr_zone.add_css_class("qr-zone");
    qr_zone.set_halign(gtk::Align::Center);
    let qr_card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    qr_card.add_css_class("qr-card");
    qr_card.set_halign(gtk::Align::Center);
    qr_card.append(&state.borrow().login_area);
    qr_zone.append(&qr_card);
    let instruction = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    instruction.add_css_class("qr-instruction");
    let instruction_icon = lucide_image("qr-code", 18, "#6ee7a8");
    instruction_icon.set_valign(gtk::Align::Start);
    instruction.append(&instruction_icon);
    let instruction_copy = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let instruction_title = gtk::Label::new(Some("สแกนด้วย LINE บนมือถือ"));
    instruction_title.add_css_class("qr-instruction-title");
    instruction_title.set_xalign(0.0);
    let instruction_detail = gtk::Label::new(Some("เปิด LINE → สแกน QR Code → อนุญาตการเข้าสู่ระบบ"));
    instruction_detail.add_css_class("qr-instruction-copy");
    instruction_detail.set_wrap(true);
    instruction_detail.set_xalign(0.0);
    instruction_copy.append(&instruction_title);
    instruction_copy.append(&instruction_detail);
    instruction.append(&instruction_copy);
    qr_zone.append(&instruction);

    let qr_stack = state.borrow().qr_stack.clone();
    qr_stack.add_named(&idle, Some("idle"));
    qr_stack.add_named(&qr_zone, Some("qr"));
    qr_stack.set_visible_child_name("idle");
    qr_page.append(&qr_stack);

    let email_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    email_page.set_vexpand_set(true);
    email_page.set_vexpand(false);
    let form = gtk::Box::new(gtk::Orientation::Vertical, 11);
    form.add_css_class("auth-password-form");
    form.set_vexpand_set(true);
    form.set_vexpand(false);
    form.append(&login_field(
        "Email ของบัญชี LINE",
        &state.borrow().email_entry,
        "mail",
    ));
    form.append(&login_field(
        "Password ของบัญชี LINE",
        &state.borrow().password_entry,
        "key-round",
    ));
    form.append(&state.borrow().email_button);
    let note = gtk::Label::new(Some(
        "บางบัญชีอาจต้องยืนยันรหัสบนโทรศัพท์ หรืออาจไม่รองรับการล็อกอินแบบนี้",
    ));
    note.add_css_class("auth-password-note");
    note.set_wrap(true);
    note.set_width_chars(48);
    note.set_max_width_chars(48);
    note.set_xalign(0.0);
    form.append(&note);
    email_page.append(&form);

    let login_stack = state.borrow().login_stack.clone();
    login_stack.add_named(&qr_page, Some("qr"));
    login_stack.add_named(&email_page, Some("email"));
    login_stack.set_visible_child_name("qr");
    card.append(&login_stack);
    card.append(&state.borrow().pin_card);
    card.append(&state.borrow().login_error);

    let disclaimer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    disclaimer.add_css_class("auth-disclaimer");
    let disclaimer_toggle = gtk::Button::new();
    disclaimer_toggle.add_css_class("auth-disclaimer-toggle");
    let disclaimer_header = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    disclaimer_header.set_hexpand(true);
    let warn_icon = lucide_image("triangle-alert", 18, "#b98936");
    disclaimer_header.append(&warn_icon);
    let disclaimer_title = gtk::Label::new(Some("ข้อควรระวังการใช้งาน"));
    disclaimer_title.add_css_class("auth-disclaimer-title");
    disclaimer_title.set_xalign(0.0);
    disclaimer_header.append(&disclaimer_title);
    let header_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    header_spacer.set_hexpand(true);
    disclaimer_header.append(&header_spacer);
    let disclaimer_more = gtk::Label::new(Some("อ่านรายละเอียด"));
    disclaimer_more.add_css_class("auth-disclaimer-more");
    disclaimer_header.append(&disclaimer_more);
    disclaimer_toggle.set_child(Some(&disclaimer_header));
    disclaimer.append(&disclaimer_toggle);
    let disclaimer_body = gtk::Label::new(Some(
        "Liney ไม่ใช่แอป Official ของ LINE และไม่ได้รับการรับรองจาก LY Corporation การใช้ LINEJS อาจขัดกับ TOS ของ LINE บัญชีอาจถูกจำกัดหรือระงับ ใช้งานด้วยความเสี่ยงของคุณเอง",
    ));
    disclaimer_body.add_css_class("auth-disclaimer-body");
    disclaimer_body.set_wrap(true);
    disclaimer_body.set_width_chars(52);
    disclaimer_body.set_max_width_chars(52);
    disclaimer_body.set_xalign(0.0);
    disclaimer_body.set_visible(false);
    disclaimer.append(&disclaimer_body);
    {
        let body = disclaimer_body.clone();
        let more = disclaimer_more.clone();
        disclaimer_toggle.connect_clicked(move |_| {
            let open = !body.is_visible();
            body.set_visible(open);
            more.set_text(if open {
                "ย่อ"
            } else {
                "อ่านรายละเอียด"
            });
        });
    }
    card.append(&disclaimer);

    let consent_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    consent_row.add_css_class("auth-consent");
    state.borrow().consent.set_valign(gtk::Align::Start);
    consent_row.append(&state.borrow().consent);
    let consent_label = gtk::Label::new(Some("ฉันเข้าใจว่า Liney ไม่ใช่แอปทางการและอาจมีความเสี่ยงต่อบัญชี"));
    consent_label.add_css_class("auth-consent-label");
    consent_label.set_wrap(true);
    consent_label.set_width_chars(52);
    consent_label.set_max_width_chars(52);
    consent_label.set_xalign(0.0);
    consent_row.append(&consent_label);
    card.append(&consent_row);
    card.append(&state.borrow().login_button);

    let footnote = gtk::Label::new(Some(&format!(
        "Client: {} · Credential: session-only · E2EE storage อยู่ที่ ~/.local/share/wtf-liney · ไม่มี\nLiney server กลาง",
        client_identity_label()
    )));
    footnote.add_css_class("login-footnote");
    footnote.set_halign(gtk::Align::Center);
    footnote.set_justify(gtk::Justification::Center);
    footnote.set_wrap(true);
    card.append(&footnote);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .max_content_height(720)
        .width_request(520)
        .child(&card)
        .build();
    scroller.add_css_class("login-scroller");
    scroller.set_halign(gtk::Align::Center);
    scroller.set_valign(gtk::Align::Center);
    scroller.set_margin_top(8);
    page.add_overlay(&scroller);
    page
}

fn auth_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("auth-primary");
    set_auth_button_content(&button, icon, label);
    button
}

fn set_auth_button_content(button: &gtk::Button, icon: &str, label: &str) {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.set_halign(gtk::Align::Center);
    let image = lucide_image(icon, 17, "#ffffff");
    image.add_css_class("auth-button-icon");
    content.append(&image);
    let caption = gtk::Label::new(Some(label));
    caption.add_css_class("auth-button-label");
    content.append(&caption);
    button.set_child(Some(&content));
}

fn login_tab(icon: &str, label: &str, active: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("login-tab");
    if active {
        button.add_css_class("active");
    }
    set_login_tab_content(&button, icon, label, active);
    button
}

fn set_login_tab_content(button: &gtk::Button, icon: &str, label: &str, active: bool) {
    let image = lucide_image(icon, 15, if active { "#128d50" } else { "#9aa5b5" });
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.set_halign(gtk::Align::Center);
    content.append(&image);
    content.append(&gtk::Label::new(Some(label)));
    button.set_child(Some(&content));
    attach_hover_icon(
        button,
        &image,
        icon,
        15,
        2.0,
        if active { "#128d50" } else { "#9aa5b5" },
        if active { "#128d50" } else { "#edf2f7" },
    );
}

fn login_field(label: &str, entry: &gtk::Entry, icon: &str) -> gtk::Box {
    let field = gtk::Box::new(gtk::Orientation::Vertical, 6);
    field.add_css_class("auth-field");
    let caption = gtk::Label::new(Some(label));
    caption.add_css_class("auth-field-label");
    caption.set_xalign(0.0);
    field.append(&caption);
    let wrap = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    wrap.add_css_class("auth-input-wrap");
    let image = lucide_image(icon, 16, "#6f7b8c");
    wrap.append(&image);
    wrap.append(entry);
    let focus = gtk::EventControllerFocus::new();
    let focus_image = image.clone();
    let icon_name = icon.to_string();
    focus.connect_enter(move |_| {
        apply_lucide(&focus_image, &icon_name, 16, "#129553", 2.0);
    });
    let focus_image = image.clone();
    let icon_name = icon.to_string();
    focus.connect_leave(move |_| {
        apply_lucide(&focus_image, &icon_name, 16, "#6f7b8c", 2.0);
    });
    entry.add_controller(focus);
    field.append(&wrap);
    field
}

fn populate_settings_overlay(state: &Rc<RefCell<AppState>>) {
    let overlay = state.borrow().settings_overlay.clone();
    overlay.set_focusable(true);
    let scrim = gtk::Box::new(gtk::Orientation::Vertical, 0);
    scrim.add_css_class("settings-backdrop");
    scrim.set_hexpand(true);
    scrim.set_vexpand(true);
    {
        let state = state.clone();
        let click = gtk::GestureClick::new();
        click.connect_released(move |_, _, _, _| {
            state.borrow().settings_overlay.set_visible(false);
        });
        scrim.add_controller(click);
    }
    overlay.set_child(Some(&scrim));

    let card = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    card.add_css_class("settings-modal");
    card.set_size_request(1030, 728);
    card.set_halign(gtk::Align::Center);
    card.set_valign(gtk::Align::Center);
    card.append(&settings_nav());
    card.append(&settings_content(state));
    overlay.add_overlay(&card);

    let keys = gtk::EventControllerKey::new();
    let state = state.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            state.borrow().settings_overlay.set_visible(false);
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    overlay.add_controller(keys);
}

fn settings_nav() -> gtk::Box {
    let nav = gtk::Box::new(gtk::Orientation::Vertical, 0);
    nav.add_css_class("settings-nav");
    nav.set_size_request(226, -1);

    let brand = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    brand.add_css_class("settings-brand");
    brand.append(&brand_logo(42));
    let brand_copy = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let brand_name = gtk::Label::new(Some("Liney"));
    brand_name.add_css_class("settings-brand-name");
    brand_name.set_xalign(0.0);
    let brand_sub = gtk::Label::new(Some("ตัวเลือกแอปพลิเคชัน"));
    brand_sub.add_css_class("settings-brand-sub");
    brand_sub.set_xalign(0.0);
    brand_copy.append(&brand_name);
    brand_copy.append(&brand_sub);
    brand.append(&brand_copy);
    nav.append(&brand);

    settings_nav_group(
        &nav,
        "บัญชีและแอปพลิเคชัน",
        &[
            ("settings", "ทั่วไป", true),
            ("user-round", "โปรไฟล์", false),
            ("monitor", "หน้าตาแอป", false),
        ],
    );
    settings_nav_group(
        &nav,
        "การสื่อสาร",
        &[
            ("message-circle", "แชต", false),
            ("bell", "การแจ้งเตือน", false),
            ("image", "รูปภาพและสื่อ", false),
            ("phone", "การโทร", false),
            ("users", "เพื่อน", false),
            ("sparkles", "บริการ LINE", false),
            ("sparkles", "OpenChat", false),
        ],
    );
    settings_nav_group(
        &nav,
        "ระบบ",
        &[
            ("shield", "ขั้นสูง", false),
            ("link-2", "นักพัฒนา", false),
            ("info", "เกี่ยวกับ Liney", false),
        ],
    );

    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    nav.append(&spacer);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    footer.add_css_class("settings-nav-footer");
    footer.append(&lucide_image("shield-check", 14, "#12b85e"));
    let footer_label = gtk::Label::new(Some("จัดการข้อมูลจากแอป Liney"));
    footer_label.add_css_class("settings-nav-footer-label");
    footer_label.set_xalign(0.0);
    footer.append(&footer_label);
    nav.append(&footer);
    nav
}

fn settings_nav_group(nav: &gtk::Box, label: &str, entries: &[(&str, &str, bool)]) {
    let group = gtk::Box::new(gtk::Orientation::Vertical, 0);
    group.add_css_class("settings-nav-group");
    let title = gtk::Label::new(Some(label));
    title.add_css_class("settings-nav-group-label");
    title.set_xalign(0.0);
    group.append(&title);
    for (icon, label, active) in entries {
        group.append(&settings_nav_button(icon, label, *active));
    }
    nav.append(&group);
}

fn settings_nav_button(icon: &str, label: &str, active: bool) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    content.append(&lucide_image(
        icon,
        17,
        if active { "#6aefaa" } else { "#9aa5b5" },
    ));
    let caption = gtk::Label::new(Some(label));
    caption.set_xalign(0.0);
    content.append(&caption);
    let button = gtk::Button::builder().child(&content).build();
    button.add_css_class("settings-nav-button");
    if active {
        button.add_css_class("active");
    }
    button
}

fn settings_content(state: &Rc<RefCell<AppState>>) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("settings-content");
    content.set_hexpand(true);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("settings-header");
    let copy = gtk::Box::new(gtk::Orientation::Vertical, 0);
    copy.set_hexpand(true);
    let breadcrumb = gtk::Label::new(Some("ตั้งค่า / บัญชีและแอปพลิเคชัน"));
    breadcrumb.add_css_class("settings-breadcrumb");
    breadcrumb.set_xalign(0.0);
    let title = gtk::Label::new(Some("ทั่วไป"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    let description = gtk::Label::new(Some("ภาษา ฟอนต์ และการเริ่มต้นแอป"));
    description.add_css_class("settings-description");
    description.set_xalign(0.0);
    copy.append(&breadcrumb);
    copy.append(&title);
    copy.append(&description);
    header.append(&copy);

    let close_image = lucide_image("x", 18, "#9aa5b5");
    let close = gtk::Button::builder().child(&close_image).build();
    close.add_css_class("settings-close");
    close.set_valign(gtk::Align::Start);
    {
        let state = state.clone();
        close.connect_clicked(move |_| {
            state.borrow().settings_overlay.set_visible(false);
        });
    }
    header.append(&close);
    content.append(&header);

    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.add_css_class("settings-scroll");
    let (language_group, language_card) = settings_group("ภาษาและฟอนต์");
    let language = gtk::DropDown::from_strings(&["ไทย", "English", "中文 (繁體)"]);
    language.set_selected(0);
    language.add_css_class("settings-select");
    language.set_valign(gtk::Align::Center);
    language.set_size_request(125, 34);
    language_card.append(&setting_row(
        "ภาษา",
        "ภาษาที่ใช้แสดงในแอป",
        language.upcast_ref(),
    ));
    language_card.append(&settings_separator());
    let font = gtk::Label::new(Some("System UI"));
    font.add_css_class("settings-badge");
    font.set_valign(gtk::Align::Center);
    font.set_size_request(80, 34);
    language_card.append(&setting_row(
        "ฟอนต์",
        "ใช้ฟอนต์ของระบบเป็นค่าเริ่มต้น",
        font.upcast_ref(),
    ));
    page.append(&language_group);

    let (startup_group, startup_card) = settings_group("เริ่มต้นระบบ");
    startup_card.append(&setting_row(
        "เปิดแอปพร้อมระบบ",
        "เริ่ม Liney เมื่อเข้าสู่ระบบ",
        settings_switch(false).upcast_ref(),
    ));
    startup_card.append(&settings_separator());
    startup_card.append(&setting_row(
        "ย่อไว้ใน System Tray",
        "ปิดหน้าต่างโดยไม่ปิดการทำงาน",
        settings_switch(false).upcast_ref(),
    ));
    page.append(&startup_group);

    let (appearance_group, appearance_card) = settings_group("หน้าตาแอป");
    appearance_card.append(&setting_row(
        "ซ่อนแชทที่ยังไม่อ่าน",
        "ซ่อนห้องว่างและกลุ่มที่ LINE ไม่ส่งประวัติกลับมา · OpenChat แสดงเสมอ",
        settings_switch(true).upcast_ref(),
    ));
    appearance_card.append(&settings_separator());
    appearance_card.append(&setting_row(
        "ปรับตามธีมระบบ",
        "ติดตาม Light / Dark ของเครื่องอัตโนมัติในนาทีถัดไป",
        settings_switch(true).upcast_ref(),
    ));
    page.append(&appearance_group);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&page)
        .vexpand(true)
        .build();
    content.append(&scroller);
    content
}

fn settings_group(title: &str) -> (gtk::Box, gtk::Box) {
    let group = gtk::Box::new(gtk::Orientation::Vertical, 0);
    group.add_css_class("settings-group");
    let label = gtk::Label::new(Some(title));
    label.add_css_class("settings-group-title");
    label.set_xalign(0.0);
    group.append(&label);
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("settings-card");
    group.append(&card);
    (group, card)
}

fn setting_row(title: &str, subtitle: &str, control: &gtk::Widget) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    row.add_css_class("setting-row");
    let copy = gtk::Box::new(gtk::Orientation::Vertical, 3);
    copy.set_hexpand(true);
    let title = gtk::Label::new(Some(title));
    title.add_css_class("setting-title");
    title.set_xalign(0.0);
    let subtitle = gtk::Label::new(Some(subtitle));
    subtitle.add_css_class("setting-subtitle");
    subtitle.set_xalign(0.0);
    subtitle.set_wrap(true);
    subtitle.set_max_width_chars(64);
    copy.append(&title);
    copy.append(&subtitle);
    row.append(&copy);
    row.append(control);
    row
}

fn settings_separator() -> gtk::Box {
    let separator = gtk::Box::new(gtk::Orientation::Vertical, 0);
    separator.add_css_class("setting-separator");
    separator.set_size_request(-1, 1);
    separator
}

fn settings_switch(active: bool) -> gtk::Switch {
    let toggle = gtk::Switch::new();
    toggle.set_active(active);
    toggle.add_css_class("settings-switch");
    toggle.set_valign(gtk::Align::Center);
    toggle
}

fn select_chat_row(state: &Rc<RefCell<AppState>>, chat_id: Option<&str>) {
    let (list, target) = {
        let state = state.borrow();
        let target = chat_id
            .map(str::to_string)
            .or_else(|| state.chats.first().map(|chat| chat.id.clone()));
        (state.list.clone(), target)
    };
    let Some(target) = target else {
        return;
    };
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row.widget_name() == target {
            list.select_row(Some(&row));
            return;
        }
        index += 1;
    }
}

fn handle_core_event(state: &Rc<RefCell<AppState>>, event: CoreEvent) {
    match event {
        CoreEvent::ChatsChanged(chats) => {
            let current = {
                let mut state = state.borrow_mut();
                state.chats = chats.clone();
                state.set_chat_rows(&chats);
                state.current_chat.clone()
            };
            select_chat_row(state, current.as_deref());
        }
        CoreEvent::AvatarReady { chat_id, path } => {
            if let Ok(source) = Pixbuf::from_file(&path)
                && let Some(pixbuf) =
                    source.scale_simple(96, 96, gtk::gdk_pixbuf::InterpType::Bilinear)
            {
                let current = {
                    let mut state = state.borrow_mut();
                    state.avatars.insert(chat_id, pixbuf);
                    let chats = state.chats.clone();
                    state.set_chat_rows(&chats);
                    state.current_chat.clone()
                };
                select_chat_row(state, current.as_deref());
            }
        }
        CoreEvent::ChatUpdated(chat) => {
            let current = {
                let mut state = state.borrow_mut();
                if let Some(existing) = state
                    .chats
                    .iter_mut()
                    .find(|existing| existing.id == chat.id)
                {
                    *existing = chat;
                } else {
                    state.chats.push(chat);
                }
                state.chats.sort_by(|left, right| {
                    right
                        .last_message_time
                        .cmp(&left.last_message_time)
                        .then_with(|| left.id.cmp(&right.id))
                });
                let chats = state.chats.clone();
                state.set_chat_rows(&chats);
                state.current_chat.clone()
            };
            select_chat_row(state, current.as_deref());
        }
        CoreEvent::MessagesChanged { chat_id, messages } => {
            let mut state = state.borrow_mut();
            if state.current_chat.as_deref() == Some(chat_id.as_str()) {
                state.set_messages(&messages);
            }
        }
        CoreEvent::MediaReady {
            chat_id,
            message_id,
            path,
        } => {
            if let Ok(pixbuf) = Pixbuf::from_file(&path) {
                let mut state = state.borrow_mut();
                state.media.insert(message_id, pixbuf);
                if state.current_chat.as_deref() == Some(chat_id.as_str()) {
                    let messages = state.current_messages.clone();
                    state.set_messages(&messages);
                }
            }
        }
        CoreEvent::QrCode { url } => {
            if let Ok(qr) = qrcodegen::QrCode::encode_text(&url, qrcodegen::QrCodeEcc::Medium) {
                *state.borrow().qr_slot.borrow_mut() = Some(qr);
            }
            let state = state.borrow();
            state.stack.set_visible_child_name("login");
            state.login_area.queue_draw();
            state.qr_stack.set_visible_child_name("qr");
            state.login_status.set_text("สแกน QR ด้วยแอป LINE บนมือถือ");
            state.login_error.set_visible(false);
            state.pin_card.set_visible(false);
        }
        CoreEvent::PinCode { code } => {
            let state = state.borrow();
            state.login_pin.set_text(&code);
            state.pin_card.set_visible(true);
            state.login_status.set_text("กรอก PIN นี้ในแอป LINE บนมือถือ");
        }
        CoreEvent::AuthState {
            authenticated,
            account_id: _,
        } => {
            let (chats_empty, stack) = {
                let state = state.borrow();
                (state.chats.is_empty(), state.stack.clone())
            };
            if authenticated {
                let mut state = state.borrow_mut();
                state.authenticated = true;
                state.login_busy = false;
                state.auth_button.set_visible(false);
                state.history_pill.set_visible(false);
                state.refresh_login_buttons();
                state.refresh_composer();
                stack.set_visible_child_name("main");
            } else if chats_empty {
                let mut state = state.borrow_mut();
                state.login_busy = false;
                state.login_idle_title.set_text("LINE engine พร้อม");
                state
                    .login_status
                    .set_text("สร้าง QR Code แล้วสแกนจากมือถือเพียงครั้งแรก");
                state.login_error.set_visible(false);
                state.refresh_login_buttons();
                stack.set_visible_child_name("login");
            } else {
                let mut state = state.borrow_mut();
                state.authenticated = false;
                state.auth_button.set_visible(true);
                state.refresh_composer();
                stack.set_visible_child_name("main");
            }
        }
        CoreEvent::LoginState {
            state: login_state,
            detail,
        } => {
            let mut state = state.borrow_mut();
            match login_state {
                LoginState::Required => {
                    if state.chats.is_empty() {
                        state.login_idle_title.set_text("LINE engine พร้อม");
                        state
                            .login_status
                            .set_text("สร้าง QR Code แล้วสแกนจากมือถือเพียงครั้งแรก");
                        state.login_busy = false;
                        state.refresh_login_buttons();
                        state.stack.set_visible_child_name("login");
                    } else {
                        state.auth_button.set_visible(true);
                        state.refresh_composer();
                    }
                }
                LoginState::Waiting => {
                    state.login_busy = true;
                    state.login_idle_title.set_text("กำลังสร้าง QR Code");
                    state.login_status.set_text("รอการยืนยันจาก LINE…");
                    state.login_error.set_visible(false);
                    state.refresh_login_buttons();
                }
                LoginState::Failed => {
                    state.login_busy = false;
                    state.login_idle_title.set_text("เข้าสู่ระบบไม่สำเร็จ");
                    state
                        .login_error
                        .set_text(&format!("เข้าสู่ระบบไม่สำเร็จ: {detail}"));
                    state.login_error.set_visible(true);
                    state.pin_card.set_visible(false);
                    set_auth_button_content(&state.email_button, "log-in", "เข้าสู่ระบบด้วย Email");
                    state.refresh_login_buttons();
                }
            }
        }
        CoreEvent::Error(error) => {
            tracing::warn!(%error, "core error");
        }
        CoreEvent::ConnectionChanged { connected, detail } => {
            tracing::debug!(connected, %detail, "connection changed");
        }
        CoreEvent::Message(_) | CoreEvent::MessageUpdated(_) | CoreEvent::SyncProgress { .. } => {}
    }
}

impl AppState {
    fn set_chat_rows(&self, chats: &[Chat]) {
        self.list.remove_all();
        for chat in chats {
            let row = chat_row(chat, &self.avatars);
            row.set_widget_name(&chat.id);
            self.list.append(&row);
        }
        self.list_stack
            .set_visible_child_name(if chats.is_empty() { "empty" } else { "list" });
        let unread = chats.iter().filter(|chat| chat.unread > 0).count();
        self.list_unread.set_text(&unread.min(99).to_string());
        self.list_unread.set_visible(unread > 0);
        self.list_mark_read.set_visible(unread > 0);
        let unread_messages: u32 = chats.iter().map(|chat| chat.unread).sum();
        self.rail_badge
            .set_text(&unread_messages.min(99).to_string());
        self.rail_badge.set_visible(unread_messages > 0);
        self.apply_filter();
    }

    fn apply_filter(&self) {
        let query = self.search.text().to_lowercase();
        let mut index = 0;
        while let Some(row) = self.list.row_at_index(index) {
            let id = row.widget_name();
            let visible = self
                .chats
                .iter()
                .find(|chat| chat.id == id)
                .map(|chat| {
                    query.is_empty()
                        || chat.name.to_lowercase().contains(&query)
                        || chat.preview.to_lowercase().contains(&query)
                })
                .unwrap_or(true);
            row.set_visible(visible);
            index += 1;
        }
    }

    fn set_conversation(&self, chat: &Chat) {
        while let Some(child) = self.header_slot.first_child() {
            self.header_slot.remove(&child);
        }
        self.header_slot
            .append(&chat_avatar(chat, &self.avatars, 40));
        self.header_name.set_text(&chat.name);
        self.header_status.set_text(&if !chat.preview.is_empty() {
            chat.preview.clone()
        } else if chat.name.eq_ignore_ascii_case("LINE") {
            "บัญชีทางการ · LINE".to_string()
        } else {
            match chat.kind {
                ChatKind::Dm => "แชทส่วนตัว · LINE".to_string(),
                ChatKind::Group => "กลุ่ม · LINE".to_string(),
                ChatKind::OpenChat => "OpenChat".to_string(),
            }
        });
        self.refresh_composer();
    }

    fn refresh_login_buttons(&self) {
        let idle = !self.login_busy;
        self.qr_tab.set_sensitive(idle);
        self.email_tab.set_sensitive(idle);
        self.consent.set_sensitive(idle);
        self.email_entry.set_sensitive(idle);
        self.password_entry.set_sensitive(idle);
        let ready = self.consent.is_active() && idle;
        self.login_button.set_sensitive(ready);
        let email_ready = ready
            && !self.email_entry.text().trim().is_empty()
            && !self.password_entry.text().is_empty();
        self.email_button.set_sensitive(email_ready);
    }

    fn refresh_composer(&self) {
        let placeholder = if self.authenticated {
            self.current_chat
                .as_ref()
                .and_then(|id| self.chats.iter().find(|chat| &chat.id == id))
                .map(|chat| format!("ส่งข้อความถึง {}", chat.name))
                .unwrap_or_else(|| "เลือกแชทเพื่ออ่านข้อความ".to_string())
        } else {
            "เข้าสู่ระบบ LINE เพื่อเริ่มแชท".to_string()
        };
        self.composer.set_placeholder_text(Some(&placeholder));
        let ready = self.authenticated && self.current_chat.is_some();
        self.composer.set_sensitive(ready);
        self.send_button.set_sensitive(ready);
    }

    fn show_empty_conversation(&self) {
        while let Some(child) = self.messages.first_child() {
            self.messages.remove(&child);
        }
        let empty = gtk::Box::new(gtk::Orientation::Vertical, 10);
        empty.add_css_class("empty-conversation");
        empty.set_halign(gtk::Align::Center);
        empty.set_valign(gtk::Align::Center);
        empty.set_vexpand(true);
        empty.set_margin_top(120);
        let logo = brand_logo(64);
        logo.add_css_class("empty-logo");
        empty.append(&logo);
        let title = gtk::Label::new(Some("ยังไม่มีข้อความ"));
        title.add_css_class("empty-title");
        empty.append(&title);
        let detail = gtk::Label::new(Some("ข้อความจะแสดงที่นี่เมื่อมีประวัติการสนทนา"));
        detail.add_css_class("empty-detail");
        detail.set_wrap(true);
        detail.set_justify(gtk::Justification::Center);
        empty.append(&detail);
        self.messages.append(&empty);
    }

    fn clear_messages(&self, placeholder: &str) {
        self.history_pill.set_visible(false);
        while let Some(child) = self.messages.first_child() {
            self.messages.remove(&child);
        }
        if !placeholder.is_empty() {
            let label = gtk::Label::new(Some(placeholder));
            label.add_css_class("message-placeholder");
            label.set_halign(gtk::Align::Center);
            label.set_margin_top(24);
            self.messages.append(&label);
        }
    }

    fn set_messages(&mut self, messages: &[Message]) {
        self.current_messages = messages.to_vec();
        self.clear_messages("");
        self.history_pill
            .set_visible(!self.authenticated && !messages.is_empty());
        if messages.is_empty() {
            self.show_empty_conversation();
            return;
        }
        let show_sender = self
            .current_chat
            .as_ref()
            .and_then(|id| self.chats.iter().find(|chat| &chat.id == id))
            .map(|chat| chat.kind != ChatKind::Dm)
            .unwrap_or(false);
        let unread = self
            .current_chat
            .as_ref()
            .and_then(|id| self.chats.iter().find(|chat| &chat.id == id))
            .map(|chat| chat.unread as usize)
            .unwrap_or(0);
        let mut seen = 0;
        let mut first_unread = None;
        if unread > 0 {
            for (index, message) in messages.iter().enumerate().rev() {
                if !message.is_mine {
                    seen += 1;
                    if seen == unread {
                        first_unread = Some(index);
                        break;
                    }
                }
            }
        }
        for (index, message) in messages.iter().enumerate() {
            let with_divider = Some(index) == first_unread;
            let compact_image =
                self.compact && matches!(message.content_type.as_str(), "IMAGE" | "VIDEO");
            if with_divider && !compact_image {
                self.messages.append(&new_messages_divider());
            }
            self.messages.append(&message_row(
                message,
                show_sender,
                self.core.clone(),
                &self.avatars,
                &self.media,
                self.compact,
                with_divider,
            ));
        }
        scroll_to_bottom(&self.messages_scroller);
    }
}

fn chat_row(chat: &Chat, avatars: &HashMap<String, Pixbuf>) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(true);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.add_css_class("chat-row");
    content.append(&chat_avatar(chat, avatars, 42));

    let copy = gtk::Box::new(gtk::Orientation::Vertical, 4);
    copy.set_hexpand(true);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let name = gtk::Label::new(Some(&chat.name));
    name.add_css_class("chat-name");
    name.set_xalign(0.0);
    name.set_hexpand(true);
    name.set_ellipsize(pango::EllipsizeMode::End);
    let time = gtk::Label::new(Some(&format_chat_time(chat.last_message_time)));
    time.add_css_class("chat-time");
    top.append(&name);
    if chat.name.eq_ignore_ascii_case("LINE") {
        let badge = gtk::Label::new(Some("บอท"));
        badge.add_css_class("chat-bot-badge");
        top.append(&badge);
    }
    top.append(&time);
    copy.append(&top);

    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let preview = gtk::Label::new(Some(if chat.preview.is_empty() {
        "ยังไม่มีข้อความ"
    } else {
        &chat.preview
    }));
    preview.add_css_class("chat-preview");
    preview.set_xalign(0.0);
    preview.set_hexpand(true);
    preview.set_ellipsize(pango::EllipsizeMode::End);
    bottom.append(&preview);
    if chat.unread > 0 {
        let badge = gtk::Label::new(Some(&chat.unread.min(99).to_string()));
        badge.add_css_class("unread-badge");
        bottom.append(&badge);
    }
    copy.append(&bottom);
    content.append(&copy);
    row.set_child(Some(&content));
    row
}

fn message_row(
    message: &Message,
    show_sender: bool,
    core: Rc<CoreHandle>,
    avatars: &HashMap<String, Pixbuf>,
    media: &HashMap<String, Pixbuf>,
    compact: bool,
    with_divider: bool,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    row.add_css_class("message-row");
    if message.is_mine {
        row.add_css_class("mine");
        row.set_halign(gtk::Align::End);
    }
    let sender = message
        .sender_name
        .clone()
        .or_else(|| message.sender_id.clone())
        .unwrap_or_default();
    if !message.is_mine {
        row.append(&sender_avatar(
            message.sender_id.as_deref().unwrap_or(""),
            &sender,
            avatars,
            30,
        ));
    }
    let cluster = gtk::Box::new(gtk::Orientation::Vertical, 4);
    cluster.add_css_class("message-cluster");
    if !message.is_mine
        && show_sender
        && let Some(name) = &message.sender_name
    {
        let label = gtk::Label::new(Some(name));
        label.add_css_class("message-sender");
        label.set_xalign(0.0);
        cluster.append(&label);
    }
    match message.content_type.as_str() {
        "STICKER" => {
            if let Some(pixbuf) = media.get(&message.id) {
                let texture = gdk::Texture::for_pixbuf(pixbuf);
                let sticker = gtk::Image::from_paintable(Some(&texture));
                sticker.set_size_request(150, 150);
                sticker.set_pixel_size(150);
                sticker.add_css_class("message-sticker");
                cluster.append(&sticker);
            } else {
                let placeholder = gtk::Label::new(Some("สติกเกอร์"));
                placeholder.add_css_class("sticker-placeholder");
                placeholder.set_size_request(150, 150);
                cluster.append(&placeholder);
            }
        }
        "IMAGE" | "VIDEO" if compact => {}
        "IMAGE" | "VIDEO" => {
            if let Some(pixbuf) = media.get(&message.id) {
                cluster.append(&photo_card(pixbuf, 280, 190));
            } else {
                let placeholder = gtk::Label::new(Some(if message.content_type == "VIDEO" {
                    "วิดีโอ"
                } else {
                    "รูปภาพ"
                }));
                placeholder.add_css_class("photo-placeholder");
                placeholder.set_size_request(280, 190);
                cluster.append(&placeholder);
            }
        }
        _ => {
            let bubble = gtk::Label::new(Some(&message_text(message)));
            bubble.add_css_class("bubble");
            bubble.set_wrap(true);
            bubble.set_wrap_mode(pango::WrapMode::WordChar);
            bubble.set_max_width_chars(60);
            bubble.set_xalign(0.0);
            bubble.set_selectable(true);
            cluster.append(&bubble);
        }
    }
    if let Some(reaction) = &message.reaction
        && message.reaction_count > 0
    {
        let pill = gtk::Label::new(Some(&format!(
            "{} {}",
            reaction_symbol(reaction),
            message.reaction_count
        )));
        pill.add_css_class("reaction-pill");
        pill.set_halign(if message.is_mine {
            gtk::Align::End
        } else {
            gtk::Align::Start
        });
        cluster.append(&pill);
    }
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    footer.set_halign(if message.is_mine {
        gtk::Align::End
    } else {
        gtk::Align::Start
    });
    let time = gtk::Label::new(Some(&format_time(message.created_time)));
    time.add_css_class("message-time");
    footer.append(&time);
    if message.failed {
        let retry = gtk::Button::with_label("ลองใหม่");
        retry.add_css_class("retry-button");
        let local_id = message.id.clone();
        retry.connect_clicked(move |_| {
            core.send(CoreCommand::RetryOutbox {
                local_id: local_id.clone(),
            });
        });
        footer.append(&retry);
    } else if !message.sent {
        let pending = gtk::Label::new(Some("กำลังส่ง..."));
        pending.add_css_class("message-pending");
        footer.append(&pending);
    }
    cluster.append(&footer);
    row.append(&cluster);

    let compact_image = compact && matches!(message.content_type.as_str(), "IMAGE" | "VIDEO");
    let wrapper = gtk::Box::new(gtk::Orientation::Vertical, 0);
    wrapper.add_css_class("message-wrap");
    if compact_image {
        wrapper.set_size_request(-1, 107);
        if with_divider {
            wrapper.append(&vertical_spacer(24));
            wrapper.append(&new_messages_divider());
            wrapper.append(&vertical_spacer(17));
        } else {
            wrapper.append(&vertical_spacer(64));
        }
        wrapper.append(&row);
        wrapper.append(&vertical_spacer(5));
    } else {
        if compact {
            wrapper.set_size_request(-1, 91);
        }
        row.set_margin_top(11);
        row.set_margin_bottom(11);
        wrapper.append(&row);
    }
    wrapper
}

fn vertical_spacer(height: i32) -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_size_request(-1, height);
    spacer
}

fn reaction_symbol(kind: &str) -> &'static str {
    match kind {
        "LOVE" => "♡",
        "NICE" => "👍",
        "FUN" => "😄",
        "AMAZING" => "😮",
        "SAD" => "😢",
        "OMG" => "😱",
        _ => "♡",
    }
}

fn new_messages_divider() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("new-messages-divider");
    row.set_valign(gtk::Align::Center);
    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.add_css_class("new-messages-line");
    left.set_size_request(-1, 1);
    left.set_hexpand(true);
    left.set_valign(gtk::Align::Center);
    let label = gtk::Label::new(Some("ข้อความใหม่"));
    label.add_css_class("new-messages-label");
    let right = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right.add_css_class("new-messages-line");
    right.set_size_request(-1, 1);
    right.set_hexpand(true);
    right.set_valign(gtk::Align::Center);
    row.append(&left);
    row.append(&label);
    row.append(&right);
    row
}

fn message_text(message: &Message) -> String {
    let text = message.text.trim();
    if text.starts_with("Call History") {
        return "ประวัติการโทร".into();
    }
    if !text.is_empty() {
        return text.to_string();
    }
    match message.content_type.as_str() {
        "IMAGE" => "รูปภาพ".into(),
        "VIDEO" => "วิดีโอ".into(),
        "AUDIO" => "เสียง".into(),
        "FILE" => "ไฟล์".into(),
        "STICKER" => "สติกเกอร์".into(),
        "CONTACT" => "ผู้ติดต่อ".into(),
        "LOCATION" => "ตำแหน่ง".into(),
        _ => "ข้อความ".into(),
    }
}

fn icon_button_colored(icon: &str, label: &str, size: i32, color: &str) -> gtk::Button {
    let image = lucide_image(icon, size, color);
    let button = gtk::Button::builder().child(&image).build();
    button.add_css_class("icon-button");
    button.set_tooltip_text(Some(label));
    let hover = if color == "#9aa5b5" {
        "#12b85e"
    } else {
        "#edf2f7"
    };
    attach_hover_icon(&button, &image, icon, size, 2.0, color, hover);
    button
}

fn avatar(initials: &str, color: &str, size: i32) -> gtk::Box {
    let avatar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    avatar.add_css_class("avatar");
    avatar.set_size_request(size, size);
    avatar.set_halign(gtk::Align::Center);
    avatar.set_valign(gtk::Align::Center);
    avatar.add_css_class(color);
    let label = gtk::Label::new(Some(initials));
    label.add_css_class("avatar-initials");
    avatar.append(&label);
    avatar
}

fn chat_avatar(chat: &Chat, avatars: &HashMap<String, Pixbuf>, size: i32) -> gtk::Widget {
    if let Some(pixbuf) = avatars.get(&chat.id) {
        return photo_avatar(pixbuf, size);
    }
    avatar(&initials_for(&chat.name), color_for(&chat.id), size).upcast()
}

fn sender_avatar(
    sender_id: &str,
    sender_name: &str,
    avatars: &HashMap<String, Pixbuf>,
    size: i32,
) -> gtk::Widget {
    if let Some(pixbuf) = avatars.get(sender_id) {
        return photo_avatar(pixbuf, size);
    }
    avatar(&initials_for(sender_name), color_for(sender_id), size).upcast()
}

fn photo_card(pixbuf: &Pixbuf, width: i32, height: i32) -> gtk::Widget {
    let area = gtk::DrawingArea::new();
    area.set_content_width(width);
    area.set_content_height(height);
    area.set_size_request(width, height);
    area.add_css_class("message-photo");
    let pixbuf = pixbuf.clone();
    area.set_draw_func(move |_, cr, width, height| {
        let w = width as f64;
        let h = height as f64;
        rounded_rect(cr, 0.0, 0.0, w, h, 18.0);
        cr.clip();
        let pw = pixbuf.width().max(1) as f64;
        let ph = pixbuf.height().max(1) as f64;
        let scale = (w / pw).max(h / ph);
        let dw = pw * scale;
        let dh = ph * scale;
        cr.translate((w - dw) / 2.0, (h - dh) / 2.0);
        cr.scale(scale, scale);
        cr.set_source_pixbuf(&pixbuf, 0.0, 0.0);
        let _ = cr.paint();
    });
    area.upcast()
}

fn rounded_rect(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    let r = radius.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

fn photo_avatar(pixbuf: &Pixbuf, size: i32) -> gtk::Widget {
    let area = gtk::DrawingArea::new();
    area.set_content_width(size);
    area.set_content_height(size);
    area.set_size_request(size, size);
    area.add_css_class("avatar-photo");
    let pixbuf = pixbuf.clone();
    area.set_draw_func(move |_, cr, width, height| {
        let side = width.min(height) as f64;
        let radius = side / 2.0;
        cr.arc(radius, radius, radius, 0.0, std::f64::consts::TAU);
        cr.clip();
        let w = pixbuf.width().max(1) as f64;
        let h = pixbuf.height().max(1) as f64;
        let scale = side / w.min(h);
        let dx = (side - w * scale) / 2.0;
        let dy = (side - h * scale) / 2.0;
        cr.translate(dx, dy);
        cr.scale(scale, scale);
        cr.set_source_pixbuf(&pixbuf, 0.0, 0.0);
        let _ = cr.paint();
    });
    area.upcast()
}

fn initials_for(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "?".into();
    }
    let mut chars = trimmed.chars();
    let first = chars.next().unwrap_or('?');
    match chars.next() {
        Some(second) if first.is_ascii_alphabetic() && second.is_ascii_alphabetic() => {
            format!("{first}{second}").to_uppercase()
        }
        _ => first.to_uppercase().to_string(),
    }
}

fn color_for(seed: &str) -> &'static str {
    const CLASSES: [&str; 8] = [
        "avatar-c0",
        "avatar-c1",
        "avatar-c2",
        "avatar-c3",
        "avatar-c4",
        "avatar-c5",
        "avatar-c6",
        "avatar-c7",
    ];
    let hash = seed.bytes().fold(0usize, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(byte as usize)
    });
    CLASSES[hash % CLASSES.len()]
}

fn client_identity_label() -> String {
    let pretty = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|contents| {
            contents
                .lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                .map(|value| value.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "Linux".to_string());
    let label: String = pretty
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | ' ' | '-'))
        .collect();
    let label = label.trim().replace(' ', "-");
    format!("Liney-{label}")
}

fn format_chat_time(ms: i64) -> String {
    let Some(date) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let today = chrono::Local::now().date_naive();
    let day = date.date_naive();
    let delta = today.signed_duration_since(day).num_days();
    if delta == 0 {
        date.format("%H:%M").to_string()
    } else if (1..7).contains(&delta) {
        match day.weekday() {
            chrono::Weekday::Mon => "จ.",
            chrono::Weekday::Tue => "อ.",
            chrono::Weekday::Wed => "พ.",
            chrono::Weekday::Thu => "พฤ.",
            chrono::Weekday::Fri => "ศ.",
            chrono::Weekday::Sat => "ส.",
            chrono::Weekday::Sun => "อา.",
        }
        .to_string()
    } else {
        format!("{} {}", day.day(), thai_month_short(day.month()))
    }
}

fn thai_month_short(month: u32) -> &'static str {
    match month {
        1 => "ม.ค.",
        2 => "ก.พ.",
        3 => "มี.ค.",
        4 => "เม.ย.",
        5 => "พ.ค.",
        6 => "มิ.ย.",
        7 => "ก.ค.",
        8 => "ส.ค.",
        9 => "ก.ย.",
        10 => "ต.ค.",
        11 => "พ.ย.",
        _ => "ธ.ค.",
    }
}

fn format_time(ms: i64) -> String {
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|date| date.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn scroll_to_bottom(scroller: &gtk::ScrolledWindow) {
    let adjustment = scroller.vadjustment();
    glib::idle_add_local_once(move || {
        adjustment.set_value((adjustment.upper() - adjustment.page_size()).max(0.0));
    });
}

fn draw_qr(
    slot: &Rc<RefCell<Option<qrcodegen::QrCode>>>,
    cr: &gtk::cairo::Context,
    width: i32,
    height: i32,
) {
    cr.set_source_rgb(1.0, 1.0, 1.0);
    let _ = cr.paint();
    let slot = slot.borrow();
    let Some(qr) = slot.as_ref() else {
        return;
    };
    let modules = qr.size() as f64;
    let quiet = 4.0;
    let total = modules + quiet * 2.0;
    let scale = (width.min(height) as f64) / total;
    let offset_x = (width as f64 - modules * scale) / 2.0;
    let offset_y = (height as f64 - modules * scale) / 2.0;
    cr.set_source_rgb(0.04, 0.06, 0.08);
    for y in 0..qr.size() {
        for x in 0..qr.size() {
            if qr.get_module(x, y) {
                cr.rectangle(
                    offset_x + x as f64 * scale,
                    offset_y + y as f64 * scale,
                    scale,
                    scale,
                );
            }
        }
    }
    let _ = cr.fill();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_draw_handles_a_real_code() {
        let qr =
            qrcodegen::QrCode::encode_text("https://line.me/R/test", qrcodegen::QrCodeEcc::Medium)
                .expect("qr");
        let slot = Rc::new(RefCell::new(Some(qr)));
        let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 260, 260)
            .expect("surface");
        let cr = gtk::cairo::Context::new(&surface).expect("context");
        draw_qr(&slot, &cr, 260, 260);
    }
}
