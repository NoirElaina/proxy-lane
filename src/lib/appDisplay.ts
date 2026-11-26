import type { AppType } from "@/types/usage";

export interface AppDisplayMeta {
  id: AppType;
  label: string;
  shortLabel: string;
  badgeText: string;
  accentClass: string;
}

export const APP_DISPLAY_MAP: Record<AppType, AppDisplayMeta> = {
  claude: {
    id: "claude",
    label: "Claude Code",
    shortLabel: "Claude",
    badgeText: "CC",
    accentClass: "bg-orange-500/15 text-orange-600 dark:text-orange-400",
  },
  codex: {
    id: "codex",
    label: "Codex",
    shortLabel: "Codex",
    badgeText: "CX",
    accentClass: "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400",
  },
  gemini: {
    id: "gemini",
    label: "Gemini CLI",
    shortLabel: "Gemini",
    badgeText: "GM",
    accentClass: "bg-sky-500/15 text-sky-600 dark:text-sky-400",
  },
  grokbuild: {
    id: "grokbuild",
    label: "Grok Build",
    shortLabel: "Grok",
    badgeText: "GK",
    accentClass: "bg-zinc-500/15 text-zinc-700 dark:text-zinc-300",
  },
  opencode: {
    id: "opencode",
    label: "OpenCode",
    shortLabel: "OpenCode",
    badgeText: "OC",
    accentClass: "bg-indigo-500/15 text-indigo-600 dark:text-indigo-400",
  },
  pi: {
    id: "pi",
    label: "Pi",
    shortLabel: "Pi",
    badgeText: "Pi",
    accentClass: "bg-amber-500/15 text-amber-600 dark:text-amber-400",
  },
  mcode: {
    id: "mcode",
    label: "MiniMax Code",
    shortLabel: "MCode",
    badgeText: "MM",
    accentClass: "bg-pink-500/15 text-pink-600 dark:text-pink-400",
  },
  kimi: {
    id: "kimi",
    label: "Kimi Code",
    shortLabel: "Kimi",
    badgeText: "KM",
    accentClass: "bg-blue-500/15 text-blue-600 dark:text-blue-400",
  },
  dsh: {
    id: "dsh",
    label: "DeepSeek Harness",
    shortLabel: "DeepSeek",
    badgeText: "DS",
    accentClass: "bg-cyan-500/15 text-cyan-600 dark:text-cyan-400",
  },
  agy: {
    id: "agy",
    label: "Antigravity",
    shortLabel: "Antigravity",
    badgeText: "AG",
    accentClass: "bg-violet-500/15 text-violet-600 dark:text-violet-400",
  },
  omp: {
    id: "omp",
    label: "Oh My Pi",
    shortLabel: "OMP",
    badgeText: "OM",
    accentClass: "bg-purple-500/15 text-purple-600 dark:text-purple-400",
  },
  copilot: {
    id: "copilot",
    label: "Copilot CLI",
    shortLabel: "Copilot",
    badgeText: "CP",
    accentClass: "bg-teal-500/15 text-teal-600 dark:text-teal-400",
  },
  workbuddy: {
    id: "workbuddy",
    label: "WorkBuddy",
    shortLabel: "WorkBuddy",
    badgeText: "WB",
    accentClass: "bg-lime-500/15 text-lime-600 dark:text-lime-400",
  },
  codebuddy: {
    id: "codebuddy",
    label: "CodeBuddy",
    shortLabel: "CodeBuddy",
    badgeText: "CB",
    accentClass: "bg-green-500/15 text-green-600 dark:text-green-400",
  },
};

export function getAppDisplayMeta(appType: string): AppDisplayMeta {
  const normalized = appType === "claude-desktop" ? "claude" : appType;
  if (normalized in APP_DISPLAY_MAP) {
    return APP_DISPLAY_MAP[normalized as AppType];
  }
  return {
    id: normalized as AppType,
    label: appType,
    shortLabel: appType,
    badgeText: appType.slice(0, 2).toUpperCase() || "??",
    accentClass: "bg-muted text-muted-foreground",
  };
}

const SESSION_PLACEHOLDER_LABELS = new Set([
  "_session",
  "_codex_session",
  "_gemini_session",
  "_grokbuild_session",
  "_opencode_session",
  "_pi_session",
  "_omp_session",
  "_mcode_session",
  "_kimi_session",
  "_copilot_session",
  "_agy_session",
  "_workbuddy_session",
  "_codebuddy_session",
  "_dsh_session",
  "Claude (Session)",
  "Codex (Session)",
  "Gemini (Session)",
  "GrokBuild (Session)",
  "OpenCode (Session)",
  "Pi (Session)",
  "OMP (Session)",
  "MiniMax Code (Session)",
  "Kimi (Session)",
  "Copilot (Session)",
  "Antigravity (Session)",
  "WorkBuddy (Session)",
  "CodeBuddy (Session)",
  "DeepSeek (Session)",
]);

export function getUsageProviderLabel(
  name: string | undefined | null,
  fallbackId?: string,
): string {
  const raw = (name || fallbackId || "").trim();
  if (!raw || raw.startsWith("_") || SESSION_PLACEHOLDER_LABELS.has(raw)) {
    return "会话日志";
  }
  return raw;
}
