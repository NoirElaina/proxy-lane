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

export interface SystemProxyStatus {
  enabled: boolean;
  server: string | null;
  autoConfigUrl: string | null;
  geminiProxyResolverEnabled: boolean;
}

export interface ClashStatus {
  detected: boolean;
  mixedPort: number | null;
  mode: string | null;
  systemProxy: boolean | null;
  tunMode: boolean | null;
  core: string | null;
}

export interface IpPurityInfo {
  ip: string;
  country: string | null;
  countryCode: string | null;
  region: string | null;
  city: string | null;
  isp: string | null;
  org: string | null;
  asn: string | null;
  isResidential: boolean | null;
  isDatacenter: boolean | null;
  isProxy: boolean | null;
  isVpn: boolean | null;
  isTor: boolean | null;
  isMobile: boolean | null;
  riskScore: number | null;
  altCountryCode: string | null;
  isBroadcast: boolean;
  purityLevel: "clean" | "moderate" | "risky" | "high_risk";
  purityLabel: string;
  sources: string[];
}

export interface NetworkInspectResult {
  proxyReachable: boolean;
  proxyLatencyMs: number | null;
  targetOk: boolean;
  targetStatus: number | null;
  targetLatencyMs: number | null;
  targetMessage: string;
  ipInfo: IpPurityInfo | null;
  ipError: string | null;
}

export interface LaunchResponse {
  message: string;
  tone: "success" | "warning";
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
  getClashStatus: () => invoke<ClashStatus>("get_clash_status"),
  detectExecutable: (profile: AppProfile) =>
    invoke<string | null>("detect_executable", { profile }),
  isAppRunning: (profile: AppProfile) =>
    invoke<boolean>("is_app_running", { profile }),
  getSystemProxyStatus: () =>
    invoke<SystemProxyStatus>("get_system_proxy_status"),
  launchApp: (profile: AppProfile, proxyUrl: string, stopExisting: boolean) =>
    invoke<LaunchResponse>("launch_app", { profile, proxyUrl, stopExisting }),
  probeApp: (profile: AppProfile, proxyUrl: string, address: string) =>
    invoke<string>("probe_app", { profile, proxyUrl, address }),
  inspectNetwork: (profile: AppProfile, proxyUrl: string, address: string) =>
    invoke<NetworkInspectResult>("inspect_network", {
      profile,
      proxyUrl,
      address,
    }),
  onProcessLog: (handler: (event: ProcessLogEvent) => void) =>
    listen<ProcessLogEvent>("process-log", (event) => handler(event.payload)),
  onProcessExit: (handler: (event: ProcessExitEvent) => void) =>
    listen<ProcessExitEvent>("process-exit", (event) => handler(event.payload)),
};
