import { computed, ref, watch } from "vue";
import {
  api,
  type AppKind,
  type AppProfile,
  type ClashStatus,
  type NetworkInspectResult,
  type RunningAppPolicy,
  type Settings,
  type SystemProxyStatus,
} from "@/lib/api";

export type LogTone = "info" | "success" | "warning" | "error";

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
  const busy = ref<"probe" | "launch" | "detect" | "save" | "port" | null>(
    null,
  );
  const pendingProfile = ref<AppProfile | null>(null);
  const systemProxy = ref<SystemProxyStatus | null>(null);
  const clashStatus = ref<ClashStatus | null>(null);
  const selectedRunning = ref<boolean | null>(null);
  const networkReport = ref<NetworkInspectResult | null>(null);
  const lastInspectTime = ref<string | null>(null);
  let logId = 0;
  let inspectSeq = 0;

  const selected = computed(
    () => settings.value.apps[selectedIndex.value] ?? null,
  );
  const proxyUrl = computed(
    () => `http://${settings.value.proxyHost}:${settings.value.proxyPort}`,
  );
  const proxyAddress = computed(
    () => `${settings.value.proxyHost}:${settings.value.proxyPort}`,
  );
  const latestLog = computed(() => logs.value[logs.value.length - 1] ?? null);

  function nowTimeStr() {
    return new Date().toLocaleTimeString("zh-CN", {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hour12: false,
    });
  }

  function createLog(
    message: string,
    tone: LogTone,
    source = "启动器",
  ): LogEntry {
    return {
      id: ++logId,
      time: nowTimeStr(),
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

  async function refreshRuntimeStatus() {
    try {
      const [sysProxy, clash] = await Promise.all([
        api.getSystemProxyStatus(),
        api.getClashStatus(),
      ]);
      systemProxy.value = sysProxy;
      clashStatus.value = clash;
    } catch {
      // ignore if invoked outside Tauri
    }

    const profile = selected.value;
    if (!profile || profile.kind !== "desktop" || !profile.executable.trim()) {
      selectedRunning.value = null;
      return;
    }
    try {
      selectedRunning.value = await api.isAppRunning({ ...profile });
    } catch {
      selectedRunning.value = null;
    }
  }

  async function inspectNetwork(silent = false) {
    const profile = selected.value;
    if (!profile) return;
    const seq = ++inspectSeq;
    busy.value = "probe";
    if (!silent) addLog(`正在检测代理链路与出口 IP（${profile.name}）…`);
    try {
      await refreshRuntimeStatus();
      const report = await api.inspectNetwork(
        { ...profile },
        proxyUrl.value,
        proxyAddress.value,
      );
      if (seq !== inspectSeq) return;
      networkReport.value = report;
      lastInspectTime.value = nowTimeStr();
      if (!silent) {
        if (!report.proxyReachable) {
          addLog(report.targetMessage, "error");
        } else if (report.targetOk) {
          const ipTag = report.ipInfo
            ? ` · 出口 ${report.ipInfo.ip} (${report.ipInfo.countryCode ?? "?"})`
            : "";
          addLog(`${report.targetMessage}${ipTag}`, "success");
        } else {
          addLog(report.targetMessage, "warning");
        }
      }
    } catch (error) {
      if (seq !== inspectSeq) return;
      addLog(`网络检测失败：${errorText(error)}`, "error");
    } finally {
      if (busy.value === "probe") busy.value = null;
    }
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
        void refreshRuntimeStatus();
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
      if (payload.warning) addLog(payload.warning, "error");
      await refreshRuntimeStatus();
      void inspectNetwork(true);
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
        addLog(`已识别 Clash 混合端口 ${port}。`, "success");
        await save(false);
        void inspectNetwork(true);
      } else {
        addLog("未检测到 Clash Verge 端口配置，请手动填写。", "error");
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
        await refreshRuntimeStatus();
      } else {
        addLog(`未找到 ${profile.name}，请手动填写完整路径。`, "error");
      }
    } catch (error) {
      addLog(`定位失败：${errorText(error)}`, "error");
    } finally {
      busy.value = null;
    }
  }

  async function performLaunch(profile: AppProfile, stopExisting: boolean) {
    busy.value = "launch";
    try {
      const result = await api.launchApp(
        { ...profile },
        proxyUrl.value,
        stopExisting,
      );
      addLog(result.message, result.tone, profile.name);
      await save(false);
      setTimeout(() => {
        void refreshRuntimeStatus();
      }, 600);
    } catch (error) {
      addLog(`${profile.name}：${errorText(error)}`, "error");
    } finally {
      busy.value = null;
    }
  }

  async function launchSelected() {
    const profile = selected.value;
    if (!profile) return;
    if (!profile.executable.trim()) {
      addLog(`请先定位或填写 ${profile.name} 的可执行文件路径。`, "error");
      return;
    }
    busy.value = "launch";
    try {
      const running = await api.isAppRunning({ ...profile });
      selectedRunning.value = profile.kind === "desktop" ? running : null;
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
        addLog(`${profile.name} 已在运行，当前策略为仅提示。`, "warning");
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
      electronArgs: input.kind === "desktop" ? input.electronArgs : false,
      probeUrl: input.probeUrl.trim(),
      custom: true,
    });
    selectedIndex.value = settings.value.apps.length - 1;
    addLog(`已添加 ${input.name.trim()}。`, "success");
    await save(false);
    void inspectNetwork(true);
  }

  async function removeSelected() {
    const profile = selected.value;
    if (!profile || !profile.custom) return;
    settings.value.apps.splice(selectedIndex.value, 1);
    selectedIndex.value = Math.max(0, selectedIndex.value - 1);
    addLog(`已移除 ${profile.name}。`);
    await save(false);
    await refreshRuntimeStatus();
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

  watch(selectedIndex, () => {
    void inspectNetwork(true);
  });

  return {
    settings,
    selected,
    selectedIndex,
    configPath,
    logs,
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
    proxyUrl,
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
    clearLogs,
    clearAllLogs,
    refreshRuntimeStatus,
    addLog,
  };
}
