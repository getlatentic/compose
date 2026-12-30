/**
 * The page-side half of the Tauri IPC: what `@tauri-apps/api` finds on
 * `window.__TAURI_INTERNALS__`, with every command forwarded to the host
 * process through `window.__e2eInvoke` (Playwright's `exposeFunction`).
 * Events are handled in the page, as `@tauri-apps/api/mocks` does.
 *
 * Plain JavaScript in a string: it runs in the page before the app's scripts.
 */
export const tauriShim = (label: string): string => String.raw`
(() => {
  const label = ${JSON.stringify(label)};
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
  // The system draws native menus, so a test cannot see them. This keeps the
  // items the app asked for and lets a test choose one by its label.
  const menuResources = new Map();
  const channelCounts = new Map();
  let nextResource = 1;
  let poppedUp = [];
  const menuPlugin = (cmd, args) => {
    if (cmd === "plugin:menu|new") {
      const rid = nextResource++;
      menuResources.set(rid, { kind: args.kind, options: args.options ?? {}, handler: args.handler });
      return [rid, args.options?.id ?? String(rid)];
    }
    if (cmd === "plugin:menu|popup") {
      const menu = menuResources.get(args.rid);
      poppedUp = (menu?.options.items ?? [])
        .map(([rid]) => menuResources.get(rid))
        .filter((item) => item && item.kind === "MenuItem")
        .map((item) => ({ id: item.options.id, label: item.options.text, enabled: item.options.enabled !== false, handler: item.handler }));
      return null;
    }
    return null;
  };
  const chooseMenuItem = (label) => {
    const item = poppedUp.find((entry) => entry.label === label);
    if (!item) throw new Error("no native menu item " + JSON.stringify(label) + " in " + JSON.stringify(poppedUp.map((entry) => entry.label)));
    const channel = typeof item.handler === "object" ? item.handler.id : Number(String(item.handler).replace("__CHANNEL__:", ""));
    const index = channelCounts.get(channel) ?? 0;
    channelCounts.set(channel, index + 1);
    run(channel, { index, message: item.id });
  };
  const invoke = async (cmd, args) => {
    if (cmd.startsWith("plugin:event|")) return eventPlugin(cmd, args);
    if (cmd.startsWith("plugin:menu|")) return menuPlugin(cmd, args);
    if (cmd === "plugin:resources|close") return null;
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
    metadata: { currentWindow: { label }, currentWebview: { windowLabel: label, label } },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_event, id) => callbacks.delete(id) };
  window.__e2e = { emit, chooseMenuItem, menuLabels: () => poppedUp.map((entry) => entry.label) };
})();
`;
