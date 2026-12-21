/**
 * The page-side half of the Tauri IPC: what `@tauri-apps/api` finds on
 * `window.__TAURI_INTERNALS__`, with every command forwarded to the host
 * process through `window.__e2eInvoke` (Playwright's `exposeFunction`).
 * Events are handled in the page, as `@tauri-apps/api/mocks` does.
 *
 * Plain JavaScript in a string: it runs in the page before the app's scripts.
 */
export const TAURI_SHIM = String.raw`
(() => {
  const callbacks = new Map();
  const listeners = new Map();
  const register = (callback, once = false) => {
    const id = crypto.getRandomValues(new Uint32Array(1))[0];
    callbacks.set(id, (data) => {
      if (once) callbacks.delete(id);
      return callback && callback(data);
    });
    return id;
  };
  const run = (id, data) => callbacks.get(id)?.(data);
  const emit = (event, payload) => {
    for (const handler of [...(listeners.get(event) ?? [])]) run(handler, { event, id: handler, payload });
  };
  const eventPlugin = (cmd, args) => {
    if (cmd === "plugin:event|listen") {
      if (!listeners.has(args.event)) listeners.set(args.event, []);
      listeners.get(args.event).push(args.handler);
      return args.handler;
    }
    if (cmd === "plugin:event|emit") return emit(args.event, args.payload) ?? null;
    if (cmd === "plugin:event|unlisten") {
      const list = listeners.get(args.event) ?? [];
      const at = list.indexOf(args.eventId);
      if (at !== -1) list.splice(at, 1);
      return null;
    }
    return null;
  };
  const invoke = async (cmd, args) => {
    if (cmd.startsWith("plugin:event|")) return eventPlugin(cmd, args);
    const reply = await window.__e2eInvoke(cmd, args ?? {});
    if ("err" in reply) throw reply.err;
    return reply.ok;
  };
  window.__TAURI_INTERNALS__ = {
    invoke,
    transformCallback: register,
    unregisterCallback: (id) => callbacks.delete(id),
    runCallback: run,
    callbacks,
    convertFileSrc: (path, protocol = "asset") => protocol + "://localhost/" + encodeURIComponent(path),
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_event, id) => callbacks.delete(id) };
  window.__e2e = { emit };
})();
`;
