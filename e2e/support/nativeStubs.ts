/**
 * Answers for the commands only the native shell can serve: windows, agent
 * processes, login items, Spotlight and the like. A test run has none of them,
 * so each gets the answer an idle, freshly installed Mac would give. A command
 * with no entry here and none in the bridge is recorded and fails loudly.
 */
export type Stub = (args: Record<string, unknown>) => unknown;

const idle: Record<string, Stub> = {
  harness_list: () => [],
  harness_discover: () => [],
  harness_readiness: () => null,
  harness_list_custom: () => [],
  harness_credential_status: () => ({ configured: false }),
  harness_list_models: () => [],
  harness_installed_models: () => [],
  harness_model_management: () => null,
  system_readiness: () => [],
  system_font_families: () => [],
  login_item_status: () => "disabled",
  login_item_settings: () => ({ enabled: false }),
  launch_window_ready: () => null,
  launch_document_parsed: () => null,
  ollama_installed: () => false,
  share_inbox_pending: () => [],
  drain_pending_open_urls: () => [],
  drain_pending_service_text: () => [],
  report_client_error: () => null,
  quit_waits_for_window: () => null,
  quit_saved: () => null,
  external_list: () => ({ files: [], openPaths: [], activePath: "" }),
  external_save_tabs: () => null,
  finder_extension_enabled: () => false,
  finder_extension_settings: () => null,
  spotlight_enabled: () => false,
  markdown_handler_status: () => ({ isDefault: false }),
  capture_shortcuts: () => ({ notes: { current: null, default: "" }, clipboard: { current: null, default: "" } }),
  background_image_allow: () => null,
  solid_window_frame: () => null,
  clipboard_privacy_settings: () => null,
  "plugin:window|set_theme": () => null,
  quick_note_folder: () => "/nonexistent/quick-note-images",
  "plugin:aptabase|track_event": () => null,
  "plugin:updater|check": () => null,
  "plugin:opener|open_path": () => null,
  "plugin:opener|reveal_item_in_dir": () => null,
};

export function nativeStub(cmd: string): Stub | undefined {
  return idle[cmd];
}
