import { computed, ref, watch } from "vue";
import {
  api,
  type AppKind,
  type AppProfile,
  type RunningAppPolicy,
  type Settings,
} from "@/lib/api";

export type LogTone = "info" | "success" | "error";

export interface LogEntry {
  id: number;
  time: string;
  message: string;
  tone: LogTone;
  source: string;
}

export interface NewAppInput {
  name: string;
  executable: string;
  kind: AppKind;
  probeUrl: string;
  electronArgs: boolean;
}

export interface ProbeState {
  ok: boolean;
  message: string;
}

const emptySettings: Settings = {
  proxyHost: "127.0.0.1",
  proxyPort: 7897,
  runningAppPolicy: "ask",
  closeToTray: true,
  apps: [],
};

export function useLauncher() {
  const settings = ref<Settings>({ ...emptySettings, apps: [] });
  const selectedIndex = ref(0);
  const configPath = ref("");
  const logs = ref<LogEntry[]>([]);
  const allLogs = ref<LogEntry[]>([]);
  const loading = ref(true);
  const busy = ref<"probe" | "launch" | "detect" | "save" | "port" | null>(null);
  const probeState = ref<ProbeState | null>(null);
  const pendingProfile = ref<AppProfile | null>(null);
  let logId = 0;

  const selected = computed(() => settings.value.apps[selectedIndex.value] ?? null);
  const proxyUrl = computed(
    () => `http://${settings.value.proxyHost}:${settings.value.proxyPort}`,
  );

  function createLog(
    message: string,
    tone: LogTone,
    source = "启动器",
  ): LogEntry {
    return {
      id: ++logId,
      time: new Date().toLocaleTimeString("zh-CN", {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hour12: false,
      }),
      message,
      tone,
      source,
    };
  }

  function addAllLog(entry: LogEntry) {
    allLogs.value.push(entry);
    if (allLogs.value.length > 5000) allLogs.value.shift();
  }

  function addLog(message: string, tone: LogTone = "info", source = "启动器") {
    const entry = createLog(message, tone, source);
    logs.value.push(entry);
    if (logs.value.length > 120) logs.value.shift();
    addAllLog(entry);
  }

  function appendProcessLine(app: string, stream: string, line: string) {
    if (!line.trim()) return;
    addAllLog(
      createLog(
        `[${stream}] ${line}`,
        stream === "stderr" ? "error" : "info",
        app,
      ),
    );
  }

  function errorText(error: unknown) {
    return error instanceof Error ? error.message : String(error);
  }

  let listenersStarted = false;

  async function startListeners() {
    if (listenersStarted) return;
    listenersStarted = true;
    try {
      await api.onProcessLog((event) => {
        appendProcessLine(event.app, event.stream, event.line);
      });
      await api.onProcessExit((event) => {
        addLog(
          event.success
            ? `${event.app} 已退出（代码 ${event.code ?? 0}）。`
            : `${event.app} 已退出，退出代码 ${event.code ?? "未知"}。`,
          event.success ? "info" : "error",
          event.app,
        );
      });
    } catch (error) {
      addLog(`无法订阅进程日志：${errorText(error)}`, "error");
    }
  }

  async function init() {
    loading.value = true;
    try {
      await startListeners();
      const payload = await api.loadSettings();
      settings.value = payload.settings;
      configPath.value = payload.configPath;
      selectedIndex.value = Math.min(
        selectedIndex.value,
        Math.max(settings.value.apps.length - 1, 0),
      );
      addLog("配置已加载，代理仅注入目标进程。", "success");
      if (payload.warning) addLog(payload.warning, "error");
    } catch (error) {
      addLog(`无法读取配置：${errorText(error)}`, "error");
    } finally {
      loading.value = false;
    }
  }

  async function save(announce = true) {
    busy.value = "save";
    try {
      configPath.value = await api.saveSettings(settings.value);
      if (announce) addLog("配置已保存。", "success");
    } catch (error) {
      addLog(`保存失败：${errorText(error)}`, "error");
    } finally {
      busy.value = null;
    }
  }

  async function detectPort() {
    busy.value = "port";
    try {
      const port = await api.detectClashPort();
      if (port) {
        settings.value.proxyPort = port;
        addLog(`已读取 Clash 混合端口 ${port}。`, "success");
        await save(false);
      } else {
        addLog("没有找到 Clash Verge 端口配置，请手动填写。", "error");
      }
    } catch (error) {
      addLog(`读取端口失败：${errorText(error)}`, "error");
    } finally {
      busy.value = null;
    }
  }

  async function detectExecutable() {
    const profile = selected.value;
    if (!profile) return;
    busy.value = "detect";
    try {
      const path = await api.detectExecutable(profile);
      if (path) {
        profile.executable = path;
        addLog(`已定位 ${profile.name}。`, "success");
        await save(false);
      } else {
        addLog(`未找到 ${profile.name}，请手动选择完整路径。`, "error");
      }
    } catch (error) {
      addLog(`定位失败：${errorText(error)}`, "error");
    } finally {
      busy.value = null;
    }
  }

  async function probe() {
    const profile = selected.value;
    if (!profile) return;
    busy.value = "probe";
    probeState.value = null;
    addLog(`正在检测 ${profile.name} 的代理链路…`);
    try {
      const message = await api.probeApp(
        { ...profile },
        proxyUrl.value,
        `${settings.value.proxyHost}:${settings.value.proxyPort}`,
      );
      probeState.value = { ok: true, message };
      addLog(message, "success");
    } catch (error) {
      const message = errorText(error);
      probeState.value = { ok: false, message };
      addLog(message, "error");
    } finally {
      busy.value = null;
    }
  }

  async function performLaunch(profile: AppProfile, stopExisting: boolean) {
    busy.value = "launch";
    try {
      await api.launchApp({ ...profile }, proxyUrl.value, stopExisting);
      addLog(`${profile.name} 已启动，代理仅作用于该进程。`, "success");
      await save(false);
    } catch (error) {
      addLog(`${profile.name}：${errorText(error)}`, "error");
    } finally {
      busy.value = null;
    }
  }

  async function launchSelected() {
    const profile = selected.value;
    if (!profile) return;
    busy.value = "launch";
    try {
      const running = await api.isAppRunning({ ...profile });
      if (!running) {
        await performLaunch(profile, false);
        return;
      }
      if (settings.value.runningAppPolicy === "restart") {
        addLog(`正在结束 ${profile.name} 的旧进程…`);
        await performLaunch(profile, true);
        return;
      }
      if (settings.value.runningAppPolicy === "ignore") {
        addLog(`${profile.name} 已在运行，当前策略为仅提示。`, "error");
        return;
      }
      pendingProfile.value = { ...profile };
    } catch (error) {
      addLog(`启动检查失败：${errorText(error)}`, "error");
    } finally {
      if (busy.value === "launch") busy.value = null;
    }
  }

  async function confirmRunningLaunch() {
    const profile = pendingProfile.value;
    pendingProfile.value = null;
    if (!profile) return;
    addLog(`正在结束 ${profile.name} 的旧进程…`);
    await performLaunch(profile, true);
  }

  function cancelRunningLaunch() {
    const profile = pendingProfile.value;
    pendingProfile.value = null;
    if (profile) addLog(`已取消启动 ${profile.name}，旧进程保持运行。`);
  }

  async function addProgram(input: NewAppInput) {
    if (!input.name.trim() || !input.executable.trim()) {
      addLog("添加程序需要名称和完整路径。", "error");
      return;
    }
    settings.value.apps.push({
      id: `custom-${Date.now()}`,
      name: input.name.trim(),
      kind: input.kind,
      executable: input.executable.trim(),
      electronArgs: input.electronArgs,
      probeUrl: input.probeUrl.trim(),
      custom: true,
    });
    selectedIndex.value = settings.value.apps.length - 1;
    addLog(`已添加 ${input.name.trim()}。`, "success");
    await save(false);
  }

  async function removeSelected() {
    const profile = selected.value;
    if (!profile || !profile.custom) return;
    settings.value.apps.splice(selectedIndex.value, 1);
    selectedIndex.value = Math.max(0, selectedIndex.value - 1);
    addLog(`已移除 ${profile.name}。`);
    await save(false);
  }

  function setPolicy(policy: RunningAppPolicy) {
    settings.value.runningAppPolicy = policy;
    void save(false);
  }

  function setCloseToTray(enabled: boolean) {
    settings.value.closeToTray = enabled;
    void save(false);
  }

  function clearLogs() {
    logs.value = [];
  }

  function clearAllLogs() {
    logs.value = [];
    allLogs.value = [];
  }

  watch(
    () => [settings.value.proxyHost, settings.value.proxyPort],
    () => {
      probeState.value = null;
    },
  );

  return {
    settings,
    selected,
    selectedIndex,
    configPath,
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
    addLog,
  };
}
