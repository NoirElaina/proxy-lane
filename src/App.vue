<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref } from "vue";
import {
  ActivityIcon,
  BarChart3Icon,
  BotIcon,
  BoxesIcon,
  CircleAlertIcon,
  CircleCheckIcon,
  FileTextIcon,
  FolderSearchIcon,
  LoaderCircleIcon,
  NetworkIcon,
  PlusIcon,
  RocketIcon,
  SaveIcon,
  Settings2Icon,
  SparklesIcon,
  TerminalIcon,
  Trash2Icon,
  PlugZapIcon,
} from "@lucide/vue";
import { useLauncher, type NewAppInput } from "@/composables/useLauncher";
import { useUsageGlobalSummary } from "@/composables/useUsage";
import { usageApi } from "@/lib/usageApi";
import { resolveUsageRange } from "@/lib/usageRange";
import type { AppKind, AppProfile, RunningAppPolicy } from "@/lib/api";
import UsageView from "@/components/usage/UsageView.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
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
  logs,
  allLogs,
  loading,
  busy,
  probeState,
  pendingProfile,
  proxyUrl,
  init,
  save,
  detectPort,
  detectExecutable,
  probe,
  launchSelected,
  confirmRunningLaunch,
  cancelRunningLaunch,
  addProgram,
  removeSelected,
  setPolicy,
  setCloseToTray,
  clearLogs,
  clearAllLogs,
} = useLauncher();

const SIDEBAR_MIN = 180;
const SIDEBAR_MAX = 360;
const SIDEBAR_KEY = "proxy-lane:sidebar-width";

function clampSidebar(width: number) {
  return Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, width));
}

const storedSidebarWidth = Number(localStorage.getItem(SIDEBAR_KEY));
const sidebarWidth = ref(
  Number.isFinite(storedSidebarWidth) && storedSidebarWidth > 0
    ? clampSidebar(storedSidebarWidth)
    : 240,
);

function persistSidebarWidth() {
  localStorage.setItem(SIDEBAR_KEY, String(sidebarWidth.value));
}

function resetSidebarWidth() {
  sidebarWidth.value = 240;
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
      sidebarWidth.value = clampSidebar(startWidth + moveEvent.clientX - startX);
    },
    { signal: controller.signal },
  );
  window.addEventListener("pointerup", finish, { signal: controller.signal });
  window.addEventListener("pointercancel", finish, { signal: controller.signal });
}

const showAdd = ref(false);
const showFullLogs = ref(false);
const newApp = reactive<NewAppInput>({
  name: "",
  executable: "",
  kind: "desktop",
  probeUrl: "https://www.google.com/generate_204",
  electronArgs: false,
});

const selectedKindLabel = computed(() =>
  selected.value?.kind === "cli" ? "CLI 工具" : "桌面程序",
);

const fullLogText = computed(() =>
  allLogs.value
    .map((entry) => `[${entry.time}] [${entry.source}] ${entry.message}`)
    .join("\n"),
);

function appIcon(profile: AppProfile) {
  if (profile.id === "antigravity") return SparklesIcon;
  if (profile.id === "codex") return TerminalIcon;
  if (profile.id === "claude") return BotIcon;
  return BoxesIcon;
}

function onPolicyChange(value: unknown) {
  setPolicy(value as RunningAppPolicy);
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
    const summary = await usageApi.getUsageSummary(today.startDate, today.endDate);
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
  <TooltipProvider>
    <div class="flex h-screen overflow-hidden bg-background text-foreground">
      <aside
        class="relative flex shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground"
        :style="{ width: `${sidebarWidth}px` }"
      >
        <div class="flex h-14 items-center gap-3 border-b border-sidebar-border px-4">
          <div class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground">
            <svg class="size-4" viewBox="0 0 28 28" aria-hidden="true">
              <path
                d="M7 19.5 14 6l7 13.5-7-3.6-7 3.6Z"
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linejoin="round"
              />
              <circle cx="14" cy="16.2" r="1.7" fill="currentColor" />
            </svg>
          </div>
          <div class="truncate text-sm font-semibold tracking-tight">ProxyLane</div>
        </div>

        <div class="flex-1 overflow-y-auto p-3">
          <div class="mb-2 flex items-center justify-between px-2">
            <span class="text-xs font-medium text-muted-foreground">程序</span>
            <span class="text-xs text-muted-foreground">{{ settings.apps.length }}</span>
          </div>
          <nav class="space-y-1">
            <button
              v-for="(profile, index) in settings.apps"
              :key="profile.id"
              class="group flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left transition-colors"
              :class="
                activeSection === 'launcher' && index === selectedIndex
                  ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
                  : 'text-muted-foreground hover:bg-sidebar-accent/50 hover:text-sidebar-foreground'
              "
              @click="selectedIndex = index; activeSection = 'launcher'"
            >
              <component :is="appIcon(profile)" class="size-4 shrink-0 text-muted-foreground group-hover:text-sidebar-foreground" />
              <span class="min-w-0 flex-1 truncate text-xs">{{ profile.name }}</span>
              <span v-if="profile.kind === 'cli'" class="rounded border px-1 py-0.5 text-[10px] text-muted-foreground font-mono">CLI</span>
            </button>
          </nav>
          <Button variant="ghost" size="sm" class="mt-2 w-full justify-start gap-2 text-xs text-muted-foreground hover:text-foreground" @click="showAdd = true">
            <PlusIcon class="size-3.5" />
            添加程序
          </Button>
        </div>

        <div class="border-t border-sidebar-border px-3 py-2">
          <button
            type="button"
            class="flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-2 text-left text-xs transition-colors"
            :class="
              activeSection === 'usage'
                ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
                : 'text-muted-foreground hover:bg-sidebar-accent/50 hover:text-sidebar-foreground'
            "
            @click="activeSection = 'usage'"
          >
            <span class="flex items-center gap-2">
              <BarChart3Icon class="size-4 shrink-0" />
              <span>用量统计</span>
            </span>
            <span class="rounded bg-background/70 px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground tabular-nums">
              今日 {{ todayCostFormatted }}
            </span>
          </button>
        </div>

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
          <div class="absolute inset-y-0 left-1/2 w-px -translate-x-1/2 bg-transparent transition-colors group-hover:bg-primary/40 group-focus-visible:bg-primary/60" />
        </div>
      </aside>

      <main class="flex min-w-0 flex-1 flex-col">
        <UsageView v-if="activeSection === 'usage'" />
        <template v-else>
        <header class="flex h-14 shrink-0 items-center justify-between border-b px-6">
          <div class="flex items-center gap-3 min-w-0">
            <h1 class="truncate text-base font-semibold">
              {{ selected?.name ?? "加载中" }}
            </h1>
            <Badge v-if="selected" variant="outline" class="text-xs font-normal">
              {{ selectedKindLabel }}
            </Badge>
            <div v-if="probeState" class="flex items-center gap-1.5 text-xs" :class="probeState.ok ? 'text-emerald-600 dark:text-emerald-400' : 'text-destructive'">
              <CircleCheckIcon v-if="probeState.ok" class="size-3.5" />
              <CircleAlertIcon v-else class="size-3.5" />
              <span>{{ probeState.ok ? '链路正常' : '链路异常' }}</span>
            </div>
          </div>
          <div class="flex items-center gap-2">
            <Tooltip>
              <TooltipTrigger as-child>
                <Button variant="outline" size="sm" :disabled="busy === 'save'" class="h-8 gap-1.5 px-3 text-xs" @click="save()">
                  <LoaderCircleIcon v-if="busy === 'save'" class="size-3.5 animate-spin" />
                  <SaveIcon v-else class="size-3.5" />
                  保存
                </Button>
              </TooltipTrigger>
              <TooltipContent>保存配置</TooltipContent>
            </Tooltip>
            <Button size="sm" :disabled="!selected || busy === 'launch'" class="h-8 gap-1.5 px-3.5 text-xs" @click="launchSelected">
              <LoaderCircleIcon v-if="busy === 'launch'" class="size-3.5 animate-spin" />
              <RocketIcon v-else class="size-3.5" />
              {{ busy === "launch" ? "正在启动..." : "启动" }}
            </Button>
          </div>
        </header>

        <div class="min-h-0 flex-1 overflow-auto">
          <div v-if="loading" class="flex h-full items-center justify-center gap-2 text-sm text-muted-foreground">
            <LoaderCircleIcon class="size-4 animate-spin" />
            正在加载配置
          </div>
          <div v-else class="mx-auto grid max-w-6xl gap-5 p-6 lg:grid-cols-[minmax(0,1fr)_340px]">
            <div class="min-w-0 space-y-5">
              <Card>
                <CardHeader class="pb-3">
                  <div class="flex items-center justify-between">
                    <div class="flex items-center gap-2">
                      <NetworkIcon class="size-4 text-muted-foreground" />
                      <CardTitle class="text-sm font-semibold">代理网络</CardTitle>
                    </div>
                  </div>
                </CardHeader>
                <CardContent class="space-y-3.5">
                  <div class="grid gap-3 sm:grid-cols-[1fr_120px]">
                    <div class="space-y-1.5">
                      <Label for="proxy-host" class="text-xs">代理地址</Label>
                      <Input id="proxy-host" v-model="settings.proxyHost" class="h-8 font-mono text-xs" />
                    </div>
                    <div class="space-y-1.5">
                      <Label for="proxy-port" class="text-xs">端口</Label>
                      <Input id="proxy-port" v-model.number="settings.proxyPort" type="number" min="1" max="65535" class="h-8 font-mono text-xs" />
                    </div>
                  </div>

                  <div class="flex items-center justify-between rounded-md border bg-muted/30 px-3 py-1.5 text-xs">
                    <code class="font-mono text-muted-foreground">{{ proxyUrl }}</code>
                    <div class="flex items-center gap-1">
                      <Button variant="ghost" size="sm" class="h-6 px-2 text-xs gap-1" :disabled="busy === 'port'" @click="detectPort">
                        <LoaderCircleIcon v-if="busy === 'port'" class="size-3 animate-spin" />
                        <PlugZapIcon v-else class="size-3" />
                        识别端口
                      </Button>
                      <Button variant="ghost" size="sm" class="h-6 px-2 text-xs gap-1" :disabled="busy === 'probe' || !selected" @click="probe">
                        <LoaderCircleIcon v-if="busy === 'probe'" class="size-3 animate-spin" />
                        <ActivityIcon v-else class="size-3" />
                        测速
                      </Button>
                    </div>
                  </div>

                  <div
                    v-if="probeState"
                    class="flex items-center gap-2 rounded-md border bg-muted/20 px-3 py-2 text-xs"
                    :class="probeState.ok ? 'text-foreground' : 'border-destructive/30 text-destructive'"
                  >
                    <CircleCheckIcon v-if="probeState.ok" class="size-3.5 shrink-0" />
                    <CircleAlertIcon v-else class="size-3.5 shrink-0" />
                    <span class="truncate">{{ probeState.message }}</span>
                  </div>
                </CardContent>
              </Card>

              <Card>
                <CardHeader class="pb-3">
                  <div class="flex items-center justify-between">
                    <div class="flex items-center gap-2">
                      <Settings2Icon class="size-4 text-muted-foreground" />
                      <CardTitle class="text-sm font-semibold">运行配置</CardTitle>
                    </div>
                    <Button
                      v-if="selected?.custom"
                      variant="ghost"
                      size="sm"
                      class="h-7 gap-1 px-2 text-xs text-destructive hover:text-destructive"
                      @click="removeSelected"
                    >
                      <Trash2Icon class="size-3.5" />
                      移除程序
                    </Button>
                  </div>
                </CardHeader>
                <CardContent v-if="selected" class="space-y-4">
                  <div class="space-y-1.5">
                    <Label for="executable" class="text-xs">可执行文件路径</Label>
                    <div class="flex gap-2">
                      <Input id="executable" v-model="selected.executable" class="h-8 min-w-0 font-mono text-xs" placeholder="选择 exe 或 .cmd 文件" />
                      <Tooltip>
                        <TooltipTrigger as-child>
                          <Button variant="outline" size="sm" class="h-8 px-2.5 shrink-0" :disabled="busy === 'detect'" @click="detectExecutable">
                            <LoaderCircleIcon v-if="busy === 'detect'" class="size-3.5 animate-spin" />
                            <FolderSearchIcon v-else class="size-3.5" />
                          </Button>
                        </TooltipTrigger>
                        <TooltipContent>自动定位安装路径</TooltipContent>
                      </Tooltip>
                    </div>
                  </div>

                  <div class="grid gap-3 sm:grid-cols-2">
                    <div class="space-y-1.5">
                      <Label for="probe-url" class="text-xs">探测测试地址</Label>
                      <Input id="probe-url" v-model="selected.probeUrl" class="h-8 font-mono text-xs" />
                    </div>
                    <div class="space-y-1.5">
                      <Label class="text-xs">已在运行策略</Label>
                      <Select :model-value="settings.runningAppPolicy" @update:model-value="onPolicyChange">
                        <SelectTrigger class="h-8 text-xs w-full">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="ask">每次询问</SelectItem>
                          <SelectItem value="restart">自动结束并重新运行</SelectItem>
                          <SelectItem value="ignore">仅提示，不重复运行</SelectItem>
                        </SelectContent>
                      </Select>
                    </div>
                  </div>

                  <Separator />

                  <div class="flex items-center justify-between gap-4">
                    <Label for="close-to-tray" class="text-xs font-medium cursor-pointer">
                      关闭窗口时最小化到托盘
                    </Label>
                    <Switch
                      id="close-to-tray"
                      :model-value="settings.closeToTray"
                      @update:model-value="setCloseToTray"
                    />
                  </div>
                </CardContent>
              </Card>
            </div>

            <div class="flex flex-col space-y-4">
              <Card class="flex flex-1 flex-col overflow-hidden">
                <CardHeader class="flex flex-row items-center justify-between space-y-0 pb-3">
                  <div class="flex items-center gap-2">
                    <ActivityIcon class="size-4 text-muted-foreground" />
                    <CardTitle class="text-sm font-semibold">活动日志</CardTitle>
                  </div>
                  <div class="flex items-center gap-1">
                    <Button
                      variant="ghost"
                      size="sm"
                      class="h-7 gap-1 px-2 text-xs"
                      @click="showFullLogs = true"
                    >
                      <FileTextIcon class="size-3" />
                      完整日志
                    </Button>
                    <Button v-if="logs.length" variant="ghost" size="sm" class="h-7 px-2 text-xs text-muted-foreground hover:text-foreground" @click="clearLogs">
                      清空
                    </Button>
                  </div>
                </CardHeader>
                <CardContent class="flex-1">
                  <ScrollArea class="h-[360px] pr-2">
                    <div v-if="!logs.length" class="flex h-52 items-center justify-center text-xs text-muted-foreground">
                      暂无操作记录
                    </div>
                    <div v-else class="space-y-2.5 pb-2">
                      <div v-for="entry in logs" :key="entry.id" class="flex gap-2 text-xs">
                        <span
                          class="mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full"
                          :class="entry.tone === 'error' ? 'text-destructive' : entry.tone === 'success' ? 'text-emerald-500' : 'text-muted-foreground'"
                        >
                          <CircleCheckIcon v-if="entry.tone === 'success'" class="size-3" />
                          <CircleAlertIcon v-else-if="entry.tone === 'error'" class="size-3" />
                          <ActivityIcon v-else class="size-3" />
                        </span>
                        <div class="min-w-0 flex-1">
                          <p class="break-words leading-relaxed text-foreground/90">{{ entry.message }}</p>
                          <span class="mt-0.5 block font-mono text-[10px] text-muted-foreground">{{ entry.time }}</span>
                        </div>
                      </div>
                    </div>
                  </ScrollArea>
                </CardContent>
              </Card>
            </div>
          </div>
        </div>
        </template>
      </main>

      <Dialog v-model:open="showFullLogs">
        <DialogContent class="flex h-[78vh] flex-col gap-0 overflow-hidden p-0 sm:max-w-4xl">
          <DialogHeader class="border-b px-6 py-4">
            <DialogTitle class="flex items-center gap-2 text-base">
              <FileTextIcon class="size-4" />
              完整输出日志
            </DialogTitle>
          </DialogHeader>

          <div class="flex items-center justify-between border-b bg-muted/30 px-6 py-2">
            <span class="text-xs text-muted-foreground">最多保留最近 5000 条记录（当前 {{ allLogs.length }} 条）</span>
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
            <div v-if="!allLogs.length" class="flex h-full min-h-52 items-center justify-center text-sm text-muted-foreground">
              暂无日志
            </div>
            <pre
              v-else
              class="select-text whitespace-pre-wrap break-words p-4 font-mono text-xs leading-relaxed text-foreground"
            >{{ fullLogText }}</pre>
          </ScrollArea>

          <DialogFooter class="mx-0 mb-0 shrink-0 rounded-none border-t bg-muted/40 px-5 py-3.5">
            <DialogClose as-child>
              <Button variant="outline" class="min-w-20 bg-background text-xs h-8">关闭</Button>
            </DialogClose>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog v-model:open="showAdd">
        <DialogContent class="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>添加新程序</DialogTitle>
          </DialogHeader>
          <form class="space-y-4" @submit.prevent="submitNewApp">
            <div class="space-y-1.5">
              <Label for="new-name" class="text-xs">显示名称</Label>
              <Input id="new-name" v-model="newApp.name" placeholder="例如 Cursor" class="h-8 text-xs" />
            </div>
            <div class="space-y-1.5">
              <Label for="new-path" class="text-xs">程序路径</Label>
              <Input id="new-path" v-model="newApp.executable" class="h-8 font-mono text-xs" placeholder="C:\Program Files\App\App.exe" />
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div class="space-y-1.5">
                <Label class="text-xs">程序类型</Label>
                <div class="grid grid-cols-2 gap-1 rounded-md border bg-muted p-1">
                  <Button type="button" size="sm" class="h-7 text-xs" :variant="newApp.kind === 'desktop' ? 'secondary' : 'ghost'" @click="newApp.kind = 'desktop'">桌面</Button>
                  <Button type="button" size="sm" class="h-7 text-xs" :variant="newApp.kind === 'cli' ? 'secondary' : 'ghost'" @click="newApp.kind = 'cli'">CLI</Button>
                </div>
              </div>
              <div class="flex items-end justify-between gap-3 pb-1">
                <Label for="new-electron" class="text-xs font-medium">Electron 代理</Label>
                <Switch id="new-electron" v-model="newApp.electronArgs" :disabled="newApp.kind === 'cli'" />
              </div>
            </div>
            <div class="space-y-1.5">
              <Label for="new-probe" class="text-xs">连接探测地址</Label>
              <Input id="new-probe" v-model="newApp.probeUrl" class="h-8 font-mono text-xs" />
            </div>
            <DialogFooter class="pt-2">
              <DialogClose as-child>
                <Button type="button" variant="outline" size="sm" class="h-8 text-xs">取消</Button>
              </DialogClose>
              <Button type="submit" size="sm" class="h-8 text-xs">确认添加</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <AlertDialog :open="Boolean(pendingProfile)" @update:open="handleRunningDialog">
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>程序已在运行</AlertDialogTitle>
            <AlertDialogDescription>
              {{ pendingProfile?.name }} 正在运行。旧进程无法继承新的代理配置，是否结束它及其子进程后重新启动？
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <Button variant="outline" size="sm" class="h-8 text-xs" @click="cancelRunningLaunch">取消</Button>
            <Button variant="destructive" size="sm" class="h-8 text-xs" @click="confirmRunningLaunch">结束进程并继续</Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  </TooltipProvider>
</template>
