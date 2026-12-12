# WTF Liney on Rust

A **pure Rust** rewrite of Liney for Linux: GTK4 + libadwaita, line-rs for the
LINE protocol, SQLite for local state. There is no Electron, no Tauri, no
webview and no JavaScript.

- UI: GTK4 + libadwaita, rewritten in Rust, styled to match Liney
- Protocol: [line-rs](https://github.com/softnetics/line-rs) (Rust port of LINEJS)
- Storage: SQLite cache + line-rs JSON session, own XDG data directory
- Status: **M0 shell** — navigation rail, chat list, conversation, composer and
  mock data render. Engine wiring (login, real chats, messages) is next.

> [!WARNING]
> Unofficial client. LINE's terms can change and a third-party client can put
> the account at risk. Use an account you can afford to lose. This app never
> reads Liney's Electron data directory.

## Build

```sh
cargo run -p liney-gtk
```

Requires Rust 1.88+, GTK 4.20+ and libadwaita 1.7+ development packages.

## Layout

```text
crates/liney-gtk/   pure Rust GTK4/libadwaita UI
  src/main.rs       shell, rail, chat list, conversation, composer
  src/mock.rs       mock rows (replaced by liney-core queries)
  resources/        CSS and assets
crates/liney-core/  line-rs session, SQLite, sync, outbox, media, events
docs/ARCHITECTURE.md
```

The parent Liney repository marks this experiment with the `WTFLineyOnRust`
tag. It lives in its own repository so the Electron release pipeline is
untouched.
