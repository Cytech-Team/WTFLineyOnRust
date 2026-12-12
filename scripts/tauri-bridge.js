/* Maps the narrow Electron preload bridge onto Tauri commands.
 * The React UI stays exactly the production Liney bundle. */
(() => {
  const tauri = window.__TAURI__;
  if (!tauri) {
    console.error("Tauri global API missing; cannot install lineyDesktop");
    return;
  }
  const invoke = tauri.core.invoke;
  const listen = tauri.event.listen;
  const report = (message, stack) => {
    try { invoke("report_error", { message: String(message ?? ""), stack: String(stack ?? "") }); } catch {}
  };
  window.addEventListener("error", (event) => report(event.message, event.error?.stack));
  window.addEventListener("unhandledrejection", (event) => report(event.reason?.message ?? event.reason, event.reason?.stack));
  const subscribe = (name, callback) => {
    let unlisten = null;
    let closed = false;
    listen(name, (event) => callback(event.payload)).then((fn) => {
      if (closed) fn();
      else unlisten = fn;
    });
    return () => {
      closed = true;
      if (unlisten) unlisten();
    };
  };

  // Keep the native window title identical to the React document title.
  const syncTitle = () => {
    if (document.title) invoke("set_window_title", { title: document.title }).catch(() => {});
  };
  window.addEventListener("DOMContentLoaded", () => {
    const title = document.querySelector("title");
    if (title) new MutationObserver(syncTitle).observe(title, { childList: true });
    syncTitle();
  });

  window.lineyDesktop = Object.freeze({
    start: () => invoke("engine_start"),
    request: (method, params, timeout) => invoke("engine_request", { method, params: params ?? {}, timeout }),
    stop: () => invoke("engine_stop"),
    onEngine: (callback) => subscribe("liney:engine:event", callback),
    invoke: (command, args) => invoke("desktop_command", { command, args: args ?? {} }),
    pathForFile: () => "",
    openDialog: (options) => invoke("open_dialog", { options: options ?? {} }),
    window: (cmd, label, options) => invoke("window_command", { cmd, label, options: options ?? {} }),
    emit: (label, name, payload) => invoke("desktop_emit", { label, name, payload: payload ?? null }),
    onEvent: (callback) => subscribe("liney:desktop:event", callback),
  });
})();
