import { invoke } from "@tauri-apps/api/core";

import { isTauriRuntime, requireDesktop } from "../runtime/desktopRuntime";

export interface CliCommandStatus {
  /** The link that runs this copy of the app; `null` when it is not installed. */
  path: string | null;
}

/** The `compose` command's state; `null` when this copy cannot install it. */
export async function cliCommandStatus(): Promise<CliCommandStatus | null> {
  if (!isTauriRuntime()) return null;
  return invoke<CliCommandStatus | null>("cli_command_status");
}

export async function installCliCommand(): Promise<CliCommandStatus | null> {
  requireDesktop("The compose command");
  return invoke<CliCommandStatus | null>("cli_command_install");
}

export async function removeCliCommand(): Promise<CliCommandStatus | null> {
  requireDesktop("The compose command");
  return invoke<CliCommandStatus | null>("cli_command_remove");
}
