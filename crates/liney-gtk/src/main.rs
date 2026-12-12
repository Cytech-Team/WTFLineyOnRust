use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

const APP_ID: &str = liney_core::APP_ID;

fn main() -> gtk::glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wtf_liney=debug".into()),
        )
        .init();

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("WTF Liney on Rust")
        .default_width(980)
        .default_height(720)
        .build();

    let header = adw::HeaderBar::new();

    let title = gtk::Label::builder()
        .label("WTF Liney on Rust")
        .css_classes(["title-1"])
        .build();
    let subtitle = gtk::Label::builder()
        .label("Rust-native LINE client · GTK4 + libadwaita + line-rs")
        .css_classes(["dim-label"])
        .build();
    let sign_in = gtk::Button::builder()
        .label("Sign in with QR")
        .halign(gtk::Align::Center)
        .css_classes(["suggested-action", "pill"])
        .build();
    sign_in.set_sensitive(false);
    sign_in.set_tooltip_text(Some("Core session wiring is the next milestone"));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_valign(gtk::Align::Center);
    content.set_halign(gtk::Align::Center);
    content.append(&title);
    content.append(&subtitle);
    content.append(&sign_in);

    let clamp = adw::Clamp::builder()
        .maximum_size(560)
        .child(&content)
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&clamp));

    window.set_content(Some(&toolbar));
    window.present();
}
