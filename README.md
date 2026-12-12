# WTF Liney on Rust

A separate, Rust-native LINE desktop client experiment for Linux. It is **not**
the Electron Liney codebase and does not share its session, database, or
single-instance lock.

- UI: GTK4 + libadwaita
- Protocol: [line-rs](https://github.com/softnetics/line-rs) (Rust port of LINEJS)
- Storage: SQLite cache + line-rs JSON session
- Status: architecture + scaffold. The GTK window and workspace build; QR login,
  chat list, messages and media are the next milestones.

> [!WARNING]
> Unofficial client. LINE's terms can change and using a third-party client can
> put the account at risk. Test with an account you can afford to lose.

## Build

```sh
cargo check --workspace
cargo run -p liney-gtk
```

Requires Rust 1.88+, GTK 4.20+ and libadwaita 1.7+ development packages.

## Layout

```text
crates/liney-core   LINE session, SQLite cache, sync, outbox, media, events
crates/liney-gtk    GTK4/libadwaita shell
docs/ARCHITECTURE.md
```

The parent Liney repository marks this experiment with the `WTFLineyOnRust`
tag. This project lives in its own repository so the Electron build and its
release pipeline are untouched.
