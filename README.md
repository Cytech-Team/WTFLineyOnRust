# WTF Liney on Rust

A separate Rust port path for Liney that keeps the **exact React UI** and
replaces the Electron/Node shell and engine with Rust.

- Shell: **Tauri 2** (Rust, WebKitGTK)
- UI: the production Liney React bundle, reused verbatim
- Protocol: [line-rs](https://github.com/softnetics/line-rs) (Rust port of LINEJS)
- Storage: SQLite cache, line-rs JSON session, own XDG data directory
- Status: **M0 scaffold + login UI renders**; engine RPCs are being ported.

The React UI is not rewritten. A small bridge maps the existing
`window.lineyDesktop` preload contract onto Tauri commands, so the UI source
and its behaviour stay identical while the engine moves to Rust behind it.

> [!WARNING]
> Unofficial client. LINE's terms can change and a third-party client can put
> the account at risk. Use an account you can afford to lose. This experiment
> uses its own session and never opens Liney's Electron data directory.

## Build

Requirements: Rust 1.88+, `webkit2gtk-4.1`, GTK3 development headers, and a
built Liney web bundle.

```sh
# Copy the exact production Liney UI and inject the Tauri bridge
LINEY_UI_DIST=/home/namkrub/liney/dist ./scripts/sync-ui.sh

cargo run -p wtf-liney
```

For headless verification on Xvfb, WebKit needs its sandbox disabled (only in
that test environment): `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1`.

## Layout

```text
src-tauri/           Tauri shell, commands, capabilities
scripts/             sync-ui.sh + tauri-bridge.js (preload contract shim)
crates/liney-core/   line-rs session, SQLite, sync, outbox, media, events
crates/liney-gtk/    experimental native GTK shell (reference spike, not product)
docs/ARCHITECTURE.md
```

The parent Liney repository marks this experiment with the `WTFLineyOnRust`
tag. It lives in its own repository so the Electron release pipeline is
untouched.
