<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import {
  AlertTriangleIcon,
  AppWindowIcon,
  BarChart3Icon,
  CheckCircle2Icon,
  CheckIcon,
  CopyIcon,
  EyeIcon,
  EyeOffIcon,
  FileTextIcon,
  FolderSearchIcon,
  GaugeIcon,
  GlobeIcon,
  LoaderCircleIcon,
  MoonIcon,
  PlayIcon,
  PlugZapIcon,
  PlusIcon,
  RefreshCwIcon,
  SettingsIcon,
  ShieldAlertIcon,
  ShieldCheckIcon,
  ShieldIcon,
  SunIcon,
  TerminalIcon,
  Trash2Icon,
  WifiIcon,
  WifiOffIcon,
} from "@lucide/vue";
import { useLauncher, type NewAppInput } from "@/composables/useLauncher";
import { useUsageGlobalSummary } from "@/composables/useUsage";
import { usageApi } from "@/lib/usageApi";
import { resolveUsageRange } from "@/lib/usageRange";
import type { AppKind, AppProfile, RunningAppPolicy } from "@/lib/api";
import AppBrandIcon from "@/components/usage/AppBrandIcon.vue";
import UsageView from "@/components/usage/UsageView.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";

const {
  settings,
  selected,
  selectedIndex,
  allLogs,
  latestLog,
  loading,
  busy,
  pendingProfile,
  systemProxy,
  clashStatus,
  selectedRunning,
  networkReport,
  lastInspectTime,
  proxyAddress,
  init,
  save,
  detectPort,
  detectExecutable,
  inspectNetwork,
  launchSelected,
  confirmRunningLaunch,
  cancelRunningLaunch,
  addProgram,
  removeSelected,
  setPolicy,
  setCloseToTray,
  clearAllLogs,
  refreshRuntimeStatus,
} = useLauncher();

const THEME_KEY = "proxy-lane:theme";
const initialTheme = (() => {
  const saved = localStorage.getItem(THEME_KEY);
  if (saved === "dark" || saved === "light") return saved;
  return window.matchMedia?.("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
})();
const theme = ref<"light" | "dark">(initialTheme);

function applyTheme(next: "light" | "dark") {
  document.documentElement.classList.toggle("dark", next === "dark");
  localStorage.setItem(THEME_KEY, next);
}

watch(theme, applyTheme, { immediate: true });

function toggleTheme() {
  theme.value = theme.value === "dark" ? "light" : "dark";
}

const SIDEBAR_MIN = 200;
const SIDEBAR_MAX = 320;
const SIDEBAR_KEY = "proxy-lane:sidebar-width";

function clampSidebar(width: number) {
  return Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, width));
}

const storedSidebarWidth = Number(localStorage.getItem(SIDEBAR_KEY));
const sidebarWidth = ref(
  Number.isFinite(storedSidebarWidth) && storedSidebarWidth > 0
    ? clampSidebar(storedSidebarWidth)
    : 232,
);

function persistSidebarWidth() {
  localStorage.setItem(SIDEBAR_KEY, String(sidebarWidth.value));
}

function resetSidebarWidth() {
  sidebarWidth.value = 232;
  persistSidebarWidth();
}

function nudgeSidebar(delta: number) {
  sidebarWidth.value = clampSidebar(sidebarWidth.value + delta);
  persistSidebarWidth();
}

function startSidebarResize(event: PointerEvent) {
  if (event.button !== 0) return;
  event.preventDefault();
  const startX = event.clientX;
  const startWidth = sidebarWidth.value;
  const controller = new AbortController();

  document.body.style.userSelect = "none";
  document.body.style.cursor = "col-resize";

  const finish = () => {
    controller.abort();
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
    persistSidebarWidth();
  };

  window.addEventListener(
    "pointermove",
    (moveEvent) => {
      sidebarWidth.value = clampSidebar(
        startWidth + moveEvent.clientX - startX,
      );
    },
    { signal: controller.signal },
  );
  window.addEventListener("pointerup", finish, { signal: controller.signal });
  window.addEventListener("pointercancel", finish, {
    signal: controller.signal,
  });
}

const showAdd = ref(false);
const showSettings = ref(false);
const showFullLogs = ref(false);
const hideIp = ref(false);
const ipCopied = ref(false);

const newApp = reactive<NewAppInput>({
  name: "",
  executable: "",
  kind: "desktop",
  probeUrl: "https://www.google.com/generate_204",
  electronArgs: false,
});

interface IndexedApp {
  profile: AppProfile;
  index: number;
}

const desktopApps = computed<IndexedApp[]>(() =>
  settings.value.apps
    .map((profile, index) => ({ profile, index }))
    .filter((item) => item.profile.kind === "desktop"),
);

const cliApps = computed<IndexedApp[]>(() =>
  settings.value.apps
    .map((profile, index) => ({ profile, index }))
    .filter((item) => item.profile.kind === "cli"),
);

const isSelectedGemini = computed(() => selected.value?.id === "gemini");

const targetHost = computed(() => {
  const raw = selected.value?.probeUrl?.trim();
  if (!raw) return "未设置目标";
  try {
    return new URL(raw).host;
  } catch {
    return raw;
  }
});

const clashModeLabel = computed(() => {
  const mode = clashStatus.value?.mode?.toLowerCase();
  if (mode === "rule") return "规则模式";
  if (mode === "global") return "全局模式";
  if (mode === "direct") return "直连模式";
  return clashStatus.value?.mode ?? null;
});

const ipInfo = computed(() => networkReport.value?.ipInfo ?? null);

const maskedIp = computed(() => {
  const ip = ipInfo.value?.ip;
  if (!ip) return "—";
  if (!hideIp.value) return ip;
  const parts = ip.split(".");
  if (parts.length === 4) return `${parts[0]}.${parts[1]}.*.*`;
  return ip.slice(0, 6) + "••••";
});

const countryDisplay = computed(() => {
  const info = ipInfo.value;
  if (!info) return "等待检测";
  const parts = [info.country, info.city].filter(Boolean);
  return parts.length ? parts.join(" · ") : info.countryCode ?? "未知地区";
});

const ipTypeLabel = computed(() => {
  const info = ipInfo.value;
  if (!info) return "—";
  if (info.isMobile) return "移动网络";
  if (info.isDatacenter) return "机房 / 数据中心";
  if (info.isResidential === true) return "原生住宅宽带";
  if (info.isResidential === false) return "非住宅 / 商宽";
  if (info.isDatacenter === false) return "非机房网络";
  return "未知";
});

const proxyFlagLabel = computed(() => {
  const info = ipInfo.value;
  if (!info) return "—";
  const flags: string[] = [];
  if (info.isTor) flags.push("Tor");
  if (info.isVpn) flags.push("VPN");
  if (info.isProxy) flags.push("代理");
  if (!flags.length) return "未标记";
  return flags.join(" / ");
});

const purityBadgeClass = computed(() => {
  switch (ipInfo.value?.purityLevel) {
    case "clean":
      return "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400";
    case "moderate":
      return "border-sky-500/30 bg-sky-500/10 text-sky-700 dark:text-sky-400";
    case "risky":
      return "border-amber-500/35 bg-amber-500/10 text-amber-700 dark:text-amber-400";
    case "high_risk":
      return "border-destructive/35 bg-destructive/10 text-destructive";
    default:
      return "border-border bg-muted/50 text-muted-foreground";
  }
});

const latencyQuality = computed(() => {
  if (busy.value === "probe") {
    return {
      label: "检测中…",
      percent: 0,
      barClass: "bg-primary/50",
      textClass: "text-muted-foreground",
    };
  }
  const report = networkReport.value;
  if (!report) {
    return {
      label: "未测速",
      percent: 0,
      barClass: "bg-muted-foreground/30",
      textClass: "text-muted-foreground",
    };
  }
  if (!report.proxyReachable) {
    return {
      label: "代理离线",
      percent: 0,
      barClass: "bg-destructive",
      textClass: "text-destructive",
    };
  }
  const ms = report.targetLatencyMs;
  if (!report.targetOk || ms == null) {
    return {
      label: "连接失败",
      percent: 0,
      barClass: "bg-destructive",
      textClass: "text-destructive",
    };
  }
  if (ms < 250) {
    return {
      label: "极速流畅",
      percent: 92,
      barClass: "bg-emerald-500",
      textClass: "text-emerald-600 dark:text-emerald-400",
    };
  }
  if (ms < 600) {
    return {
      label: "正常可用",
      percent: 68,
      barClass: "bg-sky-500",
      textClass: "text-sky-600 dark:text-sky-400",
    };
  }
  if (ms < 1200) {
    return {
      label: "延迟偏高",
      percent: 42,
      barClass: "bg-amber-500",
      textClass: "text-amber-600 dark:text-amber-400",
    };
  }
  return {
    label: "连接较慢",
    percent: 20,
    barClass: "bg-destructive",
    textClass: "text-destructive",
  };
});

const proxyHandshakeLabel = computed(() => {
  const ms = networkReport.value?.proxyLatencyMs;
  if (ms == null) return "—";
  return ms === 0 ? "< 1 ms" : `${ms} ms`;
});

const systemProxySummary = computed(() => {
  const status = systemProxy.value;
  if (!status) {
    return { ok: false, mismatch: false, label: "系统代理未知" };
  }
  if (status.enabled && status.server) {
    const expected = proxyAddress.value.trim().toLowerCase();
    const actual = status.server.trim().toLowerCase();
    const matched = actual === expected || actual.includes(expected);
    return {
      ok: true,
      mismatch: !matched,
      label: matched
        ? `系统代理 ${status.server}`
        : `系统代理 ${status.server} (端口不一致)`,
    };
  }
  if (status.autoConfigUrl) {
    return { ok: true, mismatch: false, label: "系统 PAC 代理已开" };
  }
  return { ok: false, mismatch: false, label: "系统代理未开启" };
});

const fullLogText = computed(() =>
  allLogs.value
    .map((entry) => `[${entry.time}] [${entry.source}] ${entry.message}`)
    .join("\n"),
);

function countryCodeToFlag(code: string | null | undefined): string {
  if (!code || code.length !== 2) return "";
  const upper = code.toUpperCase();
  const base = 0x1f1e6;
  return String.fromCodePoint(
    base + upper.charCodeAt(0) - 65,
    base + upper.charCodeAt(1) - 65,
  );
}

function brandIconKey(profile: AppProfile): string | null {
  if (profile.id === "antigravity") return "agy";
  if (profile.id === "gemini") return "gemini";
  if (profile.id === "codex" || profile.id === "chatgpt") return "codex";
  if (profile.id === "claude" || profile.id === "claude-desktop") return "claude";
  return null;
}

const POLICY_OPTIONS: { value: RunningAppPolicy; label: string }[] = [
  { value: "ask", label: "每次询问" },
  { value: "restart", label: "自动重启" },
  { value: "ignore", label: "仅提示" },
];

function selectApp(index: number) {
  selectedIndex.value = index;
  activeSection.value = "launcher";
}

async function copyIp() {
  const ip = ipInfo.value?.ip;
  if (!ip) return;
  try {
    await navigator.clipboard.writeText(ip);
    ipCopied.value = true;
    setTimeout(() => {
      ipCopied.value = false;
    }, 1500);
  } catch {
    // ignore clipboard failure
  }
}

async function saveAndCloseSettings() {
  await save(true);
  showSettings.value = false;
  void inspectNetwork(true);
}

async function applyProxyChange() {
  await save(false);
  void inspectNetwork(false);
}

function submitNewApp() {
  void addProgram({ ...newApp }).then(() => {
    showAdd.value = false;
    Object.assign(newApp, {
      name: "",
      executable: "",
      kind: "desktop" as AppKind,
      probeUrl: "https://www.google.com/generate_204",
      electronArgs: false,
    });
  });
}

const activeSection = ref<"launcher" | "usage">("launcher");
const { prefs: usagePrefs, todayCostUsd, todayCostFormatted } =
  useUsageGlobalSummary();

let unlistenUsageBadge: (() => void) | null = null;
async function refreshTodayBadge() {
  try {
    usagePrefs.value = await usageApi.getUsagePreferences();
    const today = resolveUsageRange({ preset: "today" });
    const summary = await usageApi.getUsageSummary(
      today.startDate,
      today.endDate,
    );
    todayCostUsd.value = summary.totalCost;
  } catch {
    // ignore background badge failure
  }
}

function handleRunningDialog(open: boolean) {
  if (!open && pendingProfile.value) cancelRunningLaunch();
}

onMounted(() => {
  void init();
  void refreshTodayBadge();
  void usageApi
    .onUsageLogRecorded(() => {
      void refreshTodayBadge();
    })
    .then((fn) => {
      unlistenUsageBadge = fn;
    })
    .catch(() => {});
});

onUnmounted(() => {
  unlistenUsageBadge?.();
});
</script>

<template>
  <TooltipProvider :delay-duration="220">
    <div class="flex h-screen overflow-hidden bg-background text-foreground">
      <!-- Left Navigation Rail -->
      <aside
        class="relative flex shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground"
        :style="{ width: `${sidebarWidth}px` }"
      >
        <div
          class="flex h-15 items-center justify-between gap-2.5 border-b border-sidebar-border/80 px-4"
        >
          <div class="flex min-w-0 items-center gap-2.5">
            <div
              class="flex size-8 shrink-0 items-center justify-center rounded-xl bg-primary text-primary-foreground shadow-sm"
            >
              <svg class="size-4" viewBox="0 0 28 28" aria-hidden="true">
                <path
                  d="M7 19.5 14 6l7 13.5-7-3.6-7 3.6Z"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  stroke-linejoin="round"
                />
                <circle cx="14" cy="16.2" r="1.8" fill="currentColor" />
              </svg>
            </div>
            <div class="min-w-0">
              <div class="truncate text-[14px] font-semibold tracking-tight">
                ProxyLane
              </div>
              <div
                class="flex items-center gap-1.5 truncate font-mono text-[10.5px] text-muted-foreground"
              >
                <span
                  class="size-1.5 rounded-full"
                  :class="
                    networkReport?.proxyReachable
                      ? 'bg-emerald-500'
                      : networkReport === null
                        ? 'bg-muted-foreground/40'
                        : 'bg-destructive'
                  "
                />
                <span>{{ proxyAddress }}</span>
              </div>
            </div>
          </div>
        </div>

        <div class="flex-1 overflow-y-auto px-2.5 py-3.5 space-y-5">
          <!-- Desktop apps -->
          <section v-if="desktopApps.length">
            <div class="mb-1.5 flex items-center justify-between px-2.5">
              <span class="text-[11px] font-medium text-muted-foreground">
                桌面应用
              </span>
              <span class="font-mono text-[10.5px] text-muted-foreground/80">
                {{ desktopApps.length }}
              </span>
            </div>
            <nav class="space-y-0.5">
              <button
                v-for="item in desktopApps"
                :key="item.profile.id"
                type="button"
                class="group relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition-all"
                :class="
                  activeSection === 'launcher' && item.index === selectedIndex
                    ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium shadow-[0_1px_2px_rgba(15,23,42,0.06)] ring-1 ring-border/80'
                    : 'text-muted-foreground hover:bg-sidebar-accent/55 hover:text-sidebar-foreground'
                "
                @click="selectApp(item.index)"
              >
                <span
                  v-if="
                    activeSection === 'launcher' && item.index === selectedIndex
                  "
                  class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-primary"
                />
                <span
                  class="flex size-6 shrink-0 items-center justify-center rounded-md border border-border/60 bg-background/80"
                >
                  <AppBrandIcon
                    v-if="brandIconKey(item.profile)"
                    :app="brandIconKey(item.profile)!"
                    :size="15"
                  />
                  <AppWindowIcon v-else class="size-3.5 text-muted-foreground" />
                </span>
                <span class="min-w-0 flex-1 truncate text-[13px]">
                  {{ item.profile.name }}
                </span>
              </button>
            </nav>
          </section>

          <!-- CLI apps -->
          <section v-if="cliApps.length">
            <div class="mb-1.5 flex items-center justify-between px-2.5">
              <span class="text-[11px] font-medium text-muted-foreground">
                命令行工具
              </span>
              <span class="font-mono text-[10.5px] text-muted-foreground/80">
                {{ cliApps.length }}
              </span>
            </div>
            <nav class="space-y-0.5">
              <button
                v-for="item in cliApps"
                :key="item.profile.id"
                type="button"
                class="group relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition-all"
                :class="
                  activeSection === 'launcher' && item.index === selectedIndex
                    ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium shadow-[0_1px_2px_rgba(15,23,42,0.06)] ring-1 ring-border/80'
                    : 'text-muted-foreground hover:bg-sidebar-accent/55 hover:text-sidebar-foreground'
                "
                @click="selectApp(item.index)"
              >
                <span
                  v-if="
                    activeSection === 'launcher' && item.index === selectedIndex
                  "
                  class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-primary"
                />
                <span
                  class="flex size-6 shrink-0 items-center justify-center rounded-md border border-border/60 bg-background/80"
                >
                  <AppBrandIcon
                    v-if="brandIconKey(item.profile)"
                    :app="brandIconKey(item.profile)!"
                    :size="15"
                  />
                  <TerminalIcon v-else class="size-3.5 text-muted-foreground" />
                </span>
                <span class="min-w-0 flex-1 truncate text-[13px]">
                  {{ item.profile.name }}
                </span>
                <span
                  class="rounded border border-border/70 bg-background/60 px-1 py-0.5 font-mono text-[9.5px] text-muted-foreground"
                >
                  CLI
                </span>
              </button>
            </nav>
          </section>

          <div class="pt-1">
            <button
              type="button"
              class="flex w-full items-center justify-center gap-1.5 rounded-lg border border-dashed border-border/90 px-2.5 py-2 text-xs text-muted-foreground transition-colors hover:border-primary/50 hover:bg-sidebar-accent/60 hover:text-foreground"
              @click="showAdd = true"
            >
              <PlusIcon class="size-3.5" />
              <span>添加程序</span>
            </button>
          </div>
        </div>

        <!-- Bottom Dock -->
        <div class="border-t border-sidebar-border/80 p-2.5 space-y-1">
          <button
            type="button"
            class="relative flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs transition-all"
            :class="
              activeSection === 'usage'
                ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium shadow-[0_1px_2px_rgba(15,23,42,0.06)] ring-1 ring-border/80'
                : 'text-muted-foreground hover:bg-sidebar-accent/55 hover:text-sidebar-foreground'
            "
            @click="activeSection = 'usage'"
          >
            <span
              v-if="activeSection === 'usage'"
              class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-primary"
            />
            <span class="flex items-center gap-2">
              <BarChart3Icon class="size-4 shrink-0" />
              <span class="text-[12.5px]">用量统计</span>
            </span>
            <span
              class="rounded-md border border-border/60 bg-background/80 px-1.5 py-0.5 font-mono text-[10.5px] text-muted-foreground tabular-nums"
            >
              {{ todayCostFormatted }}
            </span>
          </button>

          <button
            type="button"
            class="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs text-muted-foreground transition-colors hover:bg-sidebar-accent/55 hover:text-sidebar-foreground"
            @click="toggleTheme"
          >
            <span class="flex items-center gap-2">
              <SunIcon v-if="theme === 'dark'" class="size-3.5 shrink-0" />
              <MoonIcon v-else class="size-3.5 shrink-0" />
              <span>{{ theme === "dark" ? "浅色外观" : "深色外观" }}</span>
            </span>
            <span class="font-mono text-[10px] opacity-70">
              {{ theme === "dark" ? "Dark" : "Light" }}
            </span>
          </button>
        </div>

        <!-- Sidebar Resize Handle -->
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label="调整侧边栏宽度"
          :aria-valuemin="SIDEBAR_MIN"
          :aria-valuemax="SIDEBAR_MAX"
          :aria-valuenow="Math.round(sidebarWidth)"
          tabindex="0"
          title="拖动调整侧边栏宽度，双击恢复默认"
          class="group absolute inset-y-0 -right-1 z-20 w-2 cursor-col-resize touch-none select-none focus-visible:outline-none"
          @pointerdown="startSidebarResize"
          @dblclick="resetSidebarWidth"
          @keydown.left.prevent="nudgeSidebar(-8)"
          @keydown.right.prevent="nudgeSidebar(8)"
        >
          <div
            class="absolute inset-y-0 left-1/2 w-px -translate-x-1/2 bg-transparent transition-colors group-hover:bg-primary/50 group-focus-visible:bg-primary/70"
          />
        </div>
      </aside>

      <!-- Main Workspace -->
      <main class="flex min-w-0 flex-1 flex-col bg-background">
        <UsageView v-if="activeSection === 'usage'" />

        <template v-else>
          <!-- Clean Command Header -->
          <header
            class="flex h-16 shrink-0 items-center justify-between gap-4 border-b bg-card/85 px-6 backdrop-blur-sm"
          >
            <div class="flex min-w-0 items-center gap-3">
              <div
                v-if="selected"
                class="flex size-10 shrink-0 items-center justify-center rounded-xl border border-border/80 bg-background shadow-[0_1px_2px_rgba(15,23,42,0.04)]"
              >
                <AppBrandIcon
                  v-if="brandIconKey(selected)"
                  :app="brandIconKey(selected)!"
                  :size="22"
                />
                <TerminalIcon
                  v-else-if="selected.kind === 'cli'"
                  class="size-5 text-muted-foreground"
                />
                <AppWindowIcon v-else class="size-5 text-muted-foreground" />
              </div>

              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <h1 class="truncate text-[17px] font-semibold tracking-tight">
                    {{ selected?.name ?? "加载中" }}
                  </h1>
                  <button
                    v-if="selected?.kind === 'desktop' && selectedRunning !== null"
                    type="button"
                    class="inline-flex h-5 items-center gap-1.5 rounded-full border px-2 text-[11px] font-medium transition-colors"
                    :class="
                      selectedRunning
                        ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400'
                        : 'border-border bg-muted/50 text-muted-foreground hover:text-foreground'
                    "
                    title="点击刷新运行状态"
                    @click="refreshRuntimeStatus()"
                  >
                    <span
                      class="size-1.5 rounded-full"
                      :class="
                        selectedRunning
                          ? 'bg-emerald-500'
                          : 'bg-muted-foreground/50'
                      "
                    />
                    <span>{{ selectedRunning ? "运行中" : "未运行" }}</span>
                  </button>
                </div>
                <p
                  v-if="lastInspectTime"
                  class="mt-0.5 text-[11.5px] text-muted-foreground"
                >
                  上次网络检测 {{ lastInspectTime }}
                </p>
              </div>
            </div>

            <div class="flex shrink-0 items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                class="h-8.5 gap-1.5 rounded-lg px-3 text-xs"
                :disabled="busy === 'probe' || !selected"
                @click="inspectNetwork(false)"
              >
                <RefreshCwIcon
                  class="size-3.5"
                  :class="{ 'animate-spin': busy === 'probe' }"
                />
                <span>{{ busy === "probe" ? "检测中..." : "刷新检测" }}</span>
              </Button>

              <Tooltip>
                <TooltipTrigger as-child>
                  <Button
                    variant="outline"
                    size="sm"
                    class="h-8.5 gap-1.5 rounded-lg px-3 text-xs"
                    :disabled="!selected"
                    @click="showSettings = true"
                  >
                    <SettingsIcon class="size-3.5" />
                    <span>配置</span>
                  </Button>
                </TooltipTrigger>
                <TooltipContent>程序路径、探测地址与启动偏好</TooltipContent>
              </Tooltip>

              <Button
                size="sm"
                class="h-8.5 gap-1.5 rounded-lg px-4 text-xs font-medium shadow-xs"
                :disabled="!selected || busy === 'launch'"
                @click="launchSelected"
              >
                <LoaderCircleIcon
                  v-if="busy === 'launch'"
                  class="size-3.5 animate-spin"
                />
                <PlayIcon v-else class="size-3.5 fill-current" />
                <span>{{ busy === "launch" ? "启动中..." : "启动" }}</span>
              </Button>
            </div>
          </header>

          <!-- Main Content: VPN / IP Purity / Speed -->
          <div class="min-h-0 flex-1 overflow-auto">
            <div
              v-if="loading"
              class="flex h-full items-center justify-center gap-2 text-sm text-muted-foreground"
            >
              <LoaderCircleIcon class="size-4 animate-spin" />
              <span>正在加载配置</span>
            </div>

            <div v-else class="mx-auto max-w-5xl space-y-4 p-6">
              <!-- Missing executable alert (only shown when needed) -->
              <div
                v-if="selected && !selected.executable.trim()"
                class="flex items-center justify-between gap-3 rounded-xl border border-amber-500/35 bg-amber-500/8 px-4 py-3 text-xs text-amber-800 dark:text-amber-300"
              >
                <div class="flex items-center gap-2">
                  <AlertTriangleIcon class="size-4 shrink-0" />
                  <span>尚未定位到 {{ selected.name }} 的可执行文件，请先定位后再启动。</span>
                </div>
                <div class="flex items-center gap-2 shrink-0">
                  <Button
                    variant="outline"
                    size="sm"
                    class="h-7 px-2.5 text-xs bg-background"
                    :disabled="busy === 'detect'"
                    @click="detectExecutable"
                  >
                    自动定位
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    class="h-7 px-2.5 text-xs"
                    @click="showSettings = true"
                  >
                    手动配置
                  </Button>
                </div>
              </div>

              <!-- 1. VPN & Proxy Tunnel Card -->
              <section
                class="rounded-xl border bg-card p-4 shadow-[0_1px_2px_rgba(15,23,42,0.04)]"
              >
                <div
                  class="flex flex-wrap items-center justify-between gap-3"
                >
                  <div class="flex flex-wrap items-center gap-3">
                    <div
                      class="flex size-9 shrink-0 items-center justify-center rounded-lg border"
                      :class="
                        networkReport?.proxyReachable
                          ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400'
                          : networkReport === null
                            ? 'border-border bg-muted/40 text-muted-foreground'
                            : 'border-destructive/30 bg-destructive/10 text-destructive'
                      "
                    >
                      <WifiIcon
                        v-if="networkReport?.proxyReachable !== false"
                        class="size-4"
                      />
                      <WifiOffIcon v-else class="size-4" />
                    </div>

                    <div>
                      <div class="flex flex-wrap items-center gap-2">
                        <span class="text-[13px] font-semibold">
                          VPN / 代理通道
                        </span>
                        <Badge
                          v-if="networkReport"
                          variant="outline"
                          class="h-5 rounded-md px-1.5 text-[11px] font-normal"
                          :class="
                            networkReport.proxyReachable
                              ? 'border-emerald-500/30 bg-emerald-500/8 text-emerald-700 dark:text-emerald-400'
                              : 'border-destructive/30 bg-destructive/8 text-destructive'
                          "
                        >
                          {{
                            networkReport.proxyReachable
                              ? "代理在线"
                              : "端口不可达"
                          }}
                        </Badge>
                      </div>

                      <!-- Clash & System Proxy Live Pills -->
                      <div
                        class="mt-1 flex flex-wrap items-center gap-1.5 text-[11.5px] text-muted-foreground"
                      >
                        <template v-if="clashStatus?.detected">
                          <span class="font-medium text-foreground/80">
                            Clash Verge
                          </span>
                          <span v-if="clashModeLabel" class="opacity-40">/</span>
                          <span v-if="clashModeLabel">{{ clashModeLabel }}</span>
                          <span class="opacity-40">/</span>
                          <span>
                            TUN
                            {{ clashStatus.tunMode ? "已开启" : "未开启" }}
                          </span>
                        </template>
                        <template v-else>
                          <span>本地 HTTP 代理入口</span>
                        </template>

                        <span class="opacity-40">/</span>
                        <span
                          :class="
                            isSelectedGemini && !systemProxySummary.ok
                              ? 'font-medium text-amber-600 dark:text-amber-400'
                              : ''
                          "
                        >
                          {{ systemProxySummary.label }}
                        </span>

                        <template v-if="isSelectedGemini">
                          <span class="opacity-40">/</span>
                          <span
                            class="inline-flex items-center gap-1"
                            :class="
                              systemProxy?.geminiProxyResolverEnabled
                                ? 'text-emerald-600 dark:text-emerald-400'
                                : 'text-muted-foreground'
                            "
                          >
                            <ShieldCheckIcon class="size-3" />
                            免 TUN 适配{{
                              systemProxy?.geminiProxyResolverEnabled
                                ? "已就绪"
                                : "（启动时自动开启）"
                            }}
                          </span>
                        </template>
                      </div>
                    </div>
                  </div>

                  <!-- Compact Proxy Address Control -->
                  <div class="flex items-center gap-2">
                    <div
                      class="flex items-center overflow-hidden rounded-lg border bg-background focus-within:ring-2 focus-within:ring-ring"
                    >
                      <input
                        id="proxy-host"
                        v-model="settings.proxyHost"
                        aria-label="代理地址"
                        class="h-8 w-24 bg-transparent px-2.5 font-mono text-xs text-foreground outline-none"
                        placeholder="127.0.0.1"
                        @change="applyProxyChange"
                      />
                      <span class="font-mono text-xs text-muted-foreground">:</span>
                      <input
                        id="proxy-port"
                        v-model.number="settings.proxyPort"
                        aria-label="代理端口"
                        type="number"
                        min="1"
                        max="65535"
                        class="h-8 w-16 bg-transparent px-2 font-mono text-xs text-foreground outline-none tabular-nums"
                        @change="applyProxyChange"
                      />
                    </div>
                    <Button
                      variant="secondary"
                      size="sm"
                      class="h-8 gap-1.5 rounded-lg px-2.5 text-xs"
                      :disabled="busy === 'port'"
                      @click="detectPort"
                    >
                      <LoaderCircleIcon
                        v-if="busy === 'port'"
                        class="size-3.5 animate-spin"
                      />
                      <PlugZapIcon v-else class="size-3.5" />
                      <span>识别 Clash</span>
                    </Button>
                  </div>
                </div>
              </section>

              <!-- 2. Hero Focus: Exit IP & IP Purity Grid -->
              <div class="grid gap-4 md:grid-cols-2">
                <!-- Exit IP & Geo Card -->
                <section
                  class="flex min-w-0 flex-col justify-between overflow-hidden rounded-xl border bg-card p-5 shadow-[0_1px_2px_rgba(15,23,42,0.04)]"
                >
                  <div>
                    <div class="flex items-center justify-between gap-2">
                      <div class="flex items-center gap-2 text-xs font-medium text-muted-foreground">
                        <GlobeIcon class="size-3.5" />
                        <span>当前出口 IP 与归属</span>
                      </div>
                      <div v-if="ipInfo" class="flex items-center gap-1">
                        <button
                          type="button"
                          class="rounded-md p-1 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                          :title="hideIp ? '显示 IP' : '隐藏 IP'"
                          @click="hideIp = !hideIp"
                        >
                          <EyeOffIcon v-if="hideIp" class="size-3.5" />
                          <EyeIcon v-else class="size-3.5" />
                        </button>
                        <button
                          type="button"
                          class="rounded-md p-1 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                          title="复制出口 IP"
                          @click="copyIp"
                        >
                          <CheckIcon
                            v-if="ipCopied"
                            class="size-3.5 text-emerald-500"
                          />
                          <CopyIcon v-else class="size-3.5" />
                        </button>
                      </div>
                    </div>

                    <div v-if="ipInfo" class="mt-3.5 space-y-2.5">
                      <div class="flex items-center gap-2.5">
                        <span
                          v-if="countryCodeToFlag(ipInfo.countryCode)"
                          class="text-2xl leading-none"
                        >
                          {{ countryCodeToFlag(ipInfo.countryCode) }}
                        </span>
                        <div class="min-w-0">
                          <div class="truncate text-lg font-semibold tracking-tight">
                            {{ countryDisplay }}
                          </div>
                          <div
                            class="font-mono text-[13px] text-muted-foreground tabular-nums"
                          >
                            {{ maskedIp }}
                          </div>
                        </div>
                      </div>

                      <div
                        class="rounded-lg border border-border/70 bg-muted/30 px-3 py-2 text-xs"
                      >
                        <div class="flex items-center justify-between gap-2">
                          <span class="text-muted-foreground">运营商 / ASN</span>
                          <span class="truncate font-mono text-[11.5px] font-medium">
                            {{ ipInfo.asn ?? "—" }}
                          </span>
                        </div>
                        <div
                          class="mt-1 truncate text-[12px] text-foreground/90"
                          :title="ipInfo.org || ipInfo.isp || ''"
                        >
                          {{ ipInfo.org || ipInfo.isp || "未知运营商" }}
                        </div>
                      </div>
                    </div>

                    <div
                      v-else
                      class="mt-6 flex min-h-24 w-full min-w-0 flex-col items-center justify-center gap-2 px-2 text-center text-xs text-muted-foreground"
                    >
                      <LoaderCircleIcon
                        v-if="busy === 'probe'"
                        class="size-4 animate-spin text-primary"
                      />
                      <AlertTriangleIcon
                        v-else-if="networkReport?.ipError"
                        class="size-4 text-amber-500"
                      />
                      <p class="w-full min-w-0 break-words leading-relaxed">
                        {{
                          busy === "probe"
                            ? "正在通过代理查询出口 IP…"
                            : networkReport?.ipError ?? "点击右上角「刷新检测」获取出口 IP"
                        }}
                      </p>
                    </div>
                  </div>

                  <div
                    v-if="ipInfo?.isBroadcast"
                    class="mt-3 flex items-center gap-1.5 rounded-lg border border-amber-500/30 bg-amber-500/8 px-3 py-1.5 text-[11.5px] text-amber-700 dark:text-amber-400"
                  >
                    <AlertTriangleIcon class="size-3.5 shrink-0" />
                    <span>
                      检测到跨区广播 IP（路由归属 {{ ipInfo.countryCode }}，注册库
                      {{ ipInfo.altCountryCode }}）
                    </span>
                  </div>
                </section>

                <!-- IP Purity Assessment Card -->
                <section
                  class="flex min-w-0 flex-col justify-between overflow-hidden rounded-xl border bg-card p-5 shadow-[0_1px_2px_rgba(15,23,42,0.04)]"
                >
                  <div>
                    <div class="flex items-center justify-between gap-2">
                      <div class="flex items-center gap-2 text-xs font-medium text-muted-foreground">
                        <ShieldIcon class="size-3.5" />
                        <span>IP 纯净度评估</span>
                      </div>
                      <span
                        v-if="ipInfo"
                        class="inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11.5px] font-medium"
                        :class="purityBadgeClass"
                      >
                        <ShieldCheckIcon
                          v-if="ipInfo.purityLevel === 'clean'"
                          class="size-3"
                        />
                        <ShieldAlertIcon v-else class="size-3" />
                        <span>{{ ipInfo.purityLabel }}</span>
                      </span>
                    </div>

                    <div
                      v-if="ipInfo"
                      class="mt-3.5 grid grid-cols-2 gap-2.5 text-xs"
                    >
                      <div
                        class="rounded-lg border border-border/70 bg-muted/25 px-3 py-2"
                      >
                        <div class="text-[11px] text-muted-foreground">
                          IP 类型
                        </div>
                        <div
                          class="mt-0.5 font-medium"
                          :class="
                            ipInfo.isDatacenter || ipInfo.isResidential === false
                              ? 'text-amber-700 dark:text-amber-400'
                              : 'text-emerald-700 dark:text-emerald-400'
                          "
                        >
                          {{ ipTypeLabel }}
                        </div>
                      </div>

                      <div
                        class="rounded-lg border border-border/70 bg-muted/25 px-3 py-2"
                      >
                        <div class="text-[11px] text-muted-foreground">
                          代理 / VPN 标记
                        </div>
                        <div
                          class="mt-0.5 font-medium"
                          :class="
                            ipInfo.isProxy || ipInfo.isVpn || ipInfo.isTor
                              ? 'text-amber-700 dark:text-amber-400'
                              : 'text-emerald-700 dark:text-emerald-400'
                          "
                        >
                          {{ proxyFlagLabel }}
                        </div>
                      </div>

                      <div
                        class="rounded-lg border border-border/70 bg-muted/25 px-3 py-2"
                      >
                        <div class="text-[11px] text-muted-foreground">
                          风险评分
                        </div>
                        <div class="mt-0.5 font-mono font-medium tabular-nums">
                          {{
                            ipInfo.riskScore != null
                              ? `${ipInfo.riskScore} / 100`
                              : "—"
                          }}
                        </div>
                      </div>

                      <div
                        class="rounded-lg border border-border/70 bg-muted/25 px-3 py-2"
                      >
                        <div class="text-[11px] text-muted-foreground">
                          地区一致性
                        </div>
                        <div
                          class="mt-0.5 font-medium"
                          :class="
                            ipInfo.isBroadcast
                              ? 'text-amber-700 dark:text-amber-400'
                              : 'text-emerald-700 dark:text-emerald-400'
                          "
                        >
                          {{
                            ipInfo.isBroadcast
                              ? `跨区 (${ipInfo.countryCode}/${ipInfo.altCountryCode})`
                              : "一致"
                          }}
                        </div>
                      </div>
                    </div>

                    <div
                      v-else
                      class="mt-6 flex min-h-24 w-full min-w-0 flex-col items-center justify-center gap-2 px-2 text-center text-xs text-muted-foreground"
                    >
                      <LoaderCircleIcon
                        v-if="busy === 'probe'"
                        class="size-4 animate-spin text-primary"
                      />
                      <p class="w-full min-w-0 break-words leading-relaxed">
                        {{
                          busy === "probe"
                            ? "正在交叉验证机房 / 代理 / 风险标记…"
                            : networkReport?.ipError
                              ? "暂无法评估（当前出口 IP 获取失败）"
                              : "等待出口 IP 纯净度检测结果"
                        }}
                      </p>
                    </div>
                  </div>

                  <div
                    v-if="ipInfo?.sources.length"
                    class="mt-3 flex items-center justify-between text-[11px] text-muted-foreground"
                  >
                    <span>数据来源：{{ ipInfo.sources.join(" + ") }}</span>
                  </div>
                </section>
              </div>

              <!-- 3. Target Service Latency & Reachability Card -->
              <section
                class="min-w-0 overflow-hidden rounded-xl border bg-card p-5 shadow-[0_1px_2px_rgba(15,23,42,0.04)]"
              >
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <div class="flex items-center gap-2 text-xs font-medium text-muted-foreground">
                    <GaugeIcon class="size-3.5" />
                    <span>目标服务速度与可达性</span>
                    <span
                      class="rounded-md bg-muted px-1.5 py-0.5 font-mono text-[11px] text-foreground/80"
                    >
                      {{ targetHost }}
                    </span>
                  </div>

                  <span
                    class="text-xs font-medium"
                    :class="latencyQuality.textClass"
                  >
                    {{ latencyQuality.label }}
                  </span>
                </div>

                <div class="mt-4 grid grid-cols-3 gap-4">
                  <div>
                    <div class="text-[11px] text-muted-foreground">
                      本地代理握手
                    </div>
                    <div class="mt-1 font-mono text-xl font-semibold tabular-nums">
                      {{ proxyHandshakeLabel }}
                    </div>
                  </div>

                  <div>
                    <div class="text-[11px] text-muted-foreground">
                      端到端延迟
                    </div>
                    <div class="mt-1 font-mono text-xl font-semibold tabular-nums">
                      {{
                        networkReport?.targetLatencyMs != null
                          ? `${networkReport.targetLatencyMs} ms`
                          : "—"
                      }}
                    </div>
                  </div>

                  <div>
                    <div class="text-[11px] text-muted-foreground">
                      目标响应状态
                    </div>
                    <div class="mt-1 flex items-center gap-1.5">
                      <CheckCircle2Icon
                        v-if="networkReport?.targetOk"
                        class="size-4 text-emerald-500"
                      />
                      <AlertTriangleIcon
                        v-else-if="networkReport && !networkReport.targetOk"
                        class="size-4 text-destructive"
                      />
                      <span class="font-mono text-xl font-semibold tabular-nums">
                        {{
                          networkReport?.targetStatus != null
                            ? `HTTP ${networkReport.targetStatus}`
                            : networkReport
                              ? "失败"
                              : "—"
                        }}
                      </span>
                    </div>
                  </div>
                </div>

                <!-- Latency Quality Meter -->
                <div class="mt-4 space-y-2">
                  <div class="h-1.5 w-full overflow-hidden rounded-full bg-muted">
                    <div
                      class="h-full rounded-full transition-all duration-300"
                      :class="latencyQuality.barClass"
                      :style="{ width: `${latencyQuality.percent}%` }"
                    />
                  </div>
                  <p class="break-words text-xs leading-relaxed text-muted-foreground">
                    {{
                      networkReport?.targetMessage ??
                      "正在自动测量代理到目标服务的真实延迟与 TLS 连通性…"
                    }}
                  </p>
                </div>
              </section>
            </div>
          </div>

          <!-- Minimal 1-Line Live Status Footer -->
          <footer
            class="flex h-10 shrink-0 items-center justify-between gap-3 border-t bg-card/70 px-6 text-xs"
          >
            <div class="flex min-w-0 items-center gap-2">
              <span
                class="size-2 shrink-0 rounded-full"
                :class="
                  latestLog?.tone === 'error'
                    ? 'bg-destructive'
                    : latestLog?.tone === 'warning'
                      ? 'bg-amber-500'
                      : latestLog?.tone === 'success'
                        ? 'bg-emerald-500'
                        : 'bg-primary/60'
                "
              />
              <span
                v-if="latestLog"
                class="shrink-0 font-mono text-[11px] text-muted-foreground tabular-nums"
              >
                {{ latestLog.time }}
              </span>
              <span class="truncate text-muted-foreground">
                {{ latestLog?.message ?? "就绪" }}
              </span>
            </div>

            <button
              type="button"
              class="inline-flex shrink-0 items-center gap-1.5 rounded-md px-2 py-1 text-[11.5px] text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="showFullLogs = true"
            >
              <FileTextIcon class="size-3.5" />
              <span>运行日志 ({{ allLogs.length }})</span>
            </button>
          </footer>
        </template>
      </main>

      <!-- App & Launch Settings Modal (all low-frequency config lives cleanly here) -->
      <Dialog v-model:open="showSettings">
        <DialogContent class="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle class="flex items-center gap-2 text-base">
              <SettingsIcon class="size-4 text-muted-foreground" />
              <span>{{ selected?.name }} · 启动与高级配置</span>
            </DialogTitle>
          </DialogHeader>

          <div v-if="selected" class="space-y-4 py-1">
            <div class="space-y-1.5">
              <Label for="cfg-executable" class="text-xs font-medium">
                可执行文件路径
              </Label>
              <div class="flex gap-2">
                <Input
                  id="cfg-executable"
                  v-model="selected.executable"
                  class="h-9 min-w-0 font-mono text-xs"
                  placeholder="选择 .exe 或 .cmd 文件路径"
                />
                <Button
                  variant="outline"
                  size="sm"
                  class="h-9 shrink-0 gap-1.5 px-3 text-xs"
                  :disabled="busy === 'detect'"
                  @click="detectExecutable"
                >
                  <LoaderCircleIcon
                    v-if="busy === 'detect'"
                    class="size-3.5 animate-spin"
                  />
                  <FolderSearchIcon v-else class="size-3.5" />
                  <span>自动定位</span>
                </Button>
              </div>
            </div>

            <div class="space-y-1.5">
              <Label for="cfg-probe-url" class="text-xs font-medium">
                连通性探测地址
              </Label>
              <Input
                id="cfg-probe-url"
                v-model="selected.probeUrl"
                class="h-9 font-mono text-xs"
              />
            </div>

            <div
              v-if="isSelectedGemini"
              class="rounded-lg border bg-primary/[0.04] p-3 text-xs leading-relaxed text-muted-foreground"
            >
              <div class="mb-1 flex items-center gap-1.5 font-medium text-foreground">
                <ShieldCheckIcon class="size-3.5 text-primary" />
                <span>Gemini 桌面端代理机制</span>
              </div>
              Gemini 官方打包版禁止
              <code class="rounded bg-muted px-1 font-mono text-[11px]"
                >--proxy-server</code
              >，启动时会自动写入
              <code class="rounded bg-muted px-1 font-mono text-[11px]"
                >EnableProxyResolver=1</code
              >
              使原生登录复用 Windows 系统代理，并同步向子进程注入代理环境变量。
            </div>

            <div
              v-else-if="selected.kind === 'desktop'"
              class="flex items-center justify-between gap-4 rounded-lg border px-3.5 py-2.5"
            >
              <div class="space-y-0.5">
                <Label
                  for="cfg-electron-args"
                  class="cursor-pointer text-xs font-medium"
                >
                  Electron 命令行代理参数
                </Label>
                <p class="text-[11px] text-muted-foreground">
                  启动时附加 --proxy-server 走独立代理
                </p>
              </div>
              <Switch id="cfg-electron-args" v-model="selected.electronArgs" />
            </div>

            <div
              class="flex flex-wrap items-center justify-between gap-3 rounded-lg border px-3.5 py-2.5"
            >
              <div class="text-xs font-medium">已在运行策略</div>
              <div class="inline-flex rounded-lg border bg-muted/50 p-0.5">
                <button
                  v-for="option in POLICY_OPTIONS"
                  :key="option.value"
                  type="button"
                  class="rounded-md px-2.5 py-1 text-xs transition-all"
                  :class="
                    settings.runningAppPolicy === option.value
                      ? 'bg-card text-foreground font-medium shadow-2xs ring-1 ring-border/70'
                      : 'text-muted-foreground hover:text-foreground'
                  "
                  @click="setPolicy(option.value)"
                >
                  {{ option.label }}
                </button>
              </div>
            </div>

            <div
              class="flex items-center justify-between gap-4 rounded-lg border px-3.5 py-2.5"
            >
              <Label
                for="cfg-close-to-tray"
                class="cursor-pointer text-xs font-medium"
              >
                关闭窗口时最小化到系统托盘
              </Label>
              <Switch
                id="cfg-close-to-tray"
                :model-value="settings.closeToTray"
                @update:model-value="setCloseToTray"
              />
            </div>
          </div>

          <DialogFooter class="flex items-center justify-between gap-2 pt-2">
            <div>
              <Button
                v-if="selected?.custom"
                variant="ghost"
                size="sm"
                class="h-8 gap-1 px-2 text-xs text-destructive hover:bg-destructive/10 hover:text-destructive"
                @click="removeSelected(); showSettings = false"
              >
                <Trash2Icon class="size-3.5" />
                <span>移除程序</span>
              </Button>
            </div>
            <div class="flex items-center gap-2">
              <DialogClose as-child>
                <Button variant="outline" size="sm" class="h-8 text-xs">
                  取消
                </Button>
              </DialogClose>
              <Button
                size="sm"
                class="h-8 text-xs"
                :disabled="busy === 'save'"
                @click="saveAndCloseSettings"
              >
                保存配置
              </Button>
            </div>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <!-- Full Logs Dialog -->
      <Dialog v-model:open="showFullLogs">
        <DialogContent
          class="flex h-[78vh] flex-col gap-0 overflow-hidden p-0 sm:max-w-4xl"
        >
          <DialogHeader class="border-b px-6 py-4">
            <DialogTitle class="flex items-center gap-2 text-base">
              <FileTextIcon class="size-4" />
              完整输出日志
            </DialogTitle>
          </DialogHeader>

          <div
            class="flex items-center justify-between border-b bg-muted/30 px-6 py-2"
          >
            <span class="text-xs text-muted-foreground">
              最多保留最近 5000 条记录（当前 {{ allLogs.length }} 条）
            </span>
            <Button
              v-if="allLogs.length"
              variant="ghost"
              size="sm"
              class="h-7 px-2 text-xs"
              @click="clearAllLogs"
            >
              清空日志
            </Button>
          </div>

          <ScrollArea class="min-h-0 flex-1">
            <div
              v-if="!allLogs.length"
              class="flex h-full min-h-52 items-center justify-center text-sm text-muted-foreground"
            >
              暂无日志
            </div>
            <pre
              v-else
              class="select-text whitespace-pre-wrap break-words p-4 font-mono text-xs leading-relaxed text-foreground"
              >{{ fullLogText }}</pre
            >
          </ScrollArea>

          <DialogFooter
            class="mx-0 mb-0 shrink-0 rounded-none border-t bg-muted/40 px-5 py-3.5"
          >
            <DialogClose as-child>
              <Button variant="outline" class="h-8 min-w-20 bg-background text-xs">
                关闭
              </Button>
            </DialogClose>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <!-- Add Custom Program Dialog -->
      <Dialog v-model:open="showAdd">
        <DialogContent class="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>添加新程序</DialogTitle>
          </DialogHeader>
          <form class="space-y-4" @submit.prevent="submitNewApp">
            <div class="space-y-1.5">
              <Label for="new-name" class="text-xs">显示名称</Label>
              <Input
                id="new-name"
                v-model="newApp.name"
                placeholder="例如 Cursor"
                class="h-9 text-xs"
              />
            </div>
            <div class="space-y-1.5">
              <Label for="new-path" class="text-xs">程序路径</Label>
              <Input
                id="new-path"
                v-model="newApp.executable"
                class="h-9 font-mono text-xs"
                placeholder="C:\Program Files\App\App.exe"
              />
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div class="space-y-1.5">
                <Label class="text-xs">程序类型</Label>
                <div class="grid grid-cols-2 gap-1 rounded-lg border bg-muted/50 p-1">
                  <Button
                    type="button"
                    size="sm"
                    class="h-7 text-xs"
                    :variant="newApp.kind === 'desktop' ? 'secondary' : 'ghost'"
                    @click="newApp.kind = 'desktop'"
                  >
                    桌面
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    class="h-7 text-xs"
                    :variant="newApp.kind === 'cli' ? 'secondary' : 'ghost'"
                    @click="newApp.kind = 'cli'"
                  >
                    CLI
                  </Button>
                </div>
              </div>
              <div class="flex items-end justify-between gap-3 pb-1.5">
                <Label for="new-electron" class="text-xs font-medium">
                  Electron 代理
                </Label>
                <Switch
                  id="new-electron"
                  v-model="newApp.electronArgs"
                  :disabled="newApp.kind === 'cli'"
                />
              </div>
            </div>
            <div class="space-y-1.5">
              <Label for="new-probe" class="text-xs">连接探测地址</Label>
              <Input
                id="new-probe"
                v-model="newApp.probeUrl"
                class="h-9 font-mono text-xs"
              />
            </div>
            <DialogFooter class="pt-2">
              <DialogClose as-child>
                <Button type="button" variant="outline" size="sm" class="h-8 text-xs">
                  取消
                </Button>
              </DialogClose>
              <Button type="submit" size="sm" class="h-8 text-xs">
                确认添加
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <!-- Running App Confirmation -->
      <AlertDialog
        :open="Boolean(pendingProfile)"
        @update:open="handleRunningDialog"
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>程序已在运行</AlertDialogTitle>
            <AlertDialogDescription>
              {{ pendingProfile?.name }} 正在运行。旧进程无法继承新的代理配置，是否结束
              {{
                pendingProfile?.id === "gemini"
                  ? "主进程及后台辅助进程（GeminiAppLauncher / GeminiConnector）"
                  : "旧进程及其子进程"
              }}
              后重新启动？
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <Button
              variant="outline"
              size="sm"
              class="h-8 text-xs"
              @click="cancelRunningLaunch"
            >
              取消
            </Button>
            <Button
              variant="destructive"
              size="sm"
              class="h-8 text-xs"
              @click="confirmRunningLaunch"
            >
              结束进程并重启
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  </TooltipProvider>
</template>
