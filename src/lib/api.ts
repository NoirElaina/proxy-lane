import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type AppKind = "desktop" | "cli";
export type RunningAppPolicy = "ask" | "restart" | "ignore";

export interface AppProfile {
  id: string;
  name: string;
  kind: AppKind;
  executable: string;
  electronArgs: boolean;
  probeUrl: string;
  custom: boolean;
}

export interface Settings {
  proxyHost: string;
  proxyPort: number;
  runningAppPolicy: RunningAppPolicy;
  closeToTray: boolean;
  apps: AppProfile[];
}

export interface ProcessLogEvent {
  app: string;
  stream: "stdout" | "stderr";
  line: string;
}

export interface ProcessExitEvent {
  app: string;
  success: boolean;
  code: number | null;
}

export interface SettingsPayload {
  settings: Settings;
  configPath: string;
  warning: string | null;
}

export const api = {
  loadSettings: () => invoke<SettingsPayload>("load_settings"),
  saveSettings: (settings: Settings) =>
    invoke<string>("save_settings", { settings }),
  detectClashPort: () => invoke<number | null>("detect_clash_port"),
  detectExecutable: (profile: AppProfile) =>
    invoke<string | null>("detect_executable", { profile }),
  isAppRunning: (profile: AppProfile) =>
    invoke<boolean>("is_app_running", { profile }),
  launchApp: (profile: AppProfile, proxyUrl: string, stopExisting: boolean) =>
    invoke<void>("launch_app", { profile, proxyUrl, stopExisting }),
  probeApp: (profile: AppProfile, proxyUrl: string, address: string) =>
    invoke<string>("probe_app", { profile, proxyUrl, address }),
  onProcessLog: (handler: (event: ProcessLogEvent) => void) =>
    listen<ProcessLogEvent>("process-log", (event) => handler(event.payload)),
  onProcessExit: (handler: (event: ProcessExitEvent) => void) =>
    listen<ProcessExitEvent>("process-exit", (event) => handler(event.payload)),
};
