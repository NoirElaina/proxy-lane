import { computed, onUnmounted, reactive, ref } from "vue";
import {
  flattenModelsDevCatalog,
  fetchModelsDevCatalog,
  resolveModelsDevSelection,
  toModelPricingEntries,
} from "@/lib/modelsDev";
import { usageApi } from "@/lib/usageApi";
import { formatMoney, formatRelativeSyncTime } from "@/lib/usageFormat";
import { resolveUsageRange } from "@/lib/usageRange";
import type {
  AppTypeFilter,
  DailyStats,
  ModelStats,
  PaginatedLogs,
  ProviderStats,
  SessionSyncResult,
  UsagePreferences,
  UsageRangeSelection,
  UsageSummary,
  UsageSummaryByApp,
} from "@/types/usage";

const DEFAULT_PREFS: UsagePreferences = {
  sessionAutoSyncEnabled: true,
  refreshIntervalMs: 60_000,
  currency: "USD",
  rateSource: "manual",
  rateFetchedAt: null,
  exchangeRates: {},
  autoExchangeRates: {},
};

const MODELS_DEV_AUTO_SYNC_INTERVAL_MS = 24 * 60 * 60 * 1000;

const prefs = ref<UsagePreferences>({ ...DEFAULT_PREFS });
const todayCostUsd = ref<string>("0");
const lastSyncMs = ref<number | null>(null);
const relativeTick = ref(0);
const initialized = ref(false);

export const REFRESH_INTERVAL_OPTIONS = [
  { value: 0, label: "关闭" },
  { value: 5_000, label: "5 秒" },
  { value: 10_000, label: "10 秒" },
  { value: 30_000, label: "30 秒" },
  { value: 60_000, label: "60 秒" },
] as const;

export function useUsageGlobalSummary() {
  const todayCostFormatted = computed(() =>
    formatMoney(todayCostUsd.value, prefs.value),
  );
  return {
    prefs,
    todayCostUsd,
    todayCostFormatted,
    lastSyncMs,
  };
}

export function useUsageDashboard() {
  const loading = ref(false);
  const syncing = ref(false);
  const rebuildingCodex = ref(false);
  const syncBanner = ref<{ text: string; tone: "ok" | "err" } | null>(null);

  const rangeSelection = reactive<UsageRangeSelection>({
    preset: "today",
    liveEndTime: false,
  });

  const appFilter = ref<AppTypeFilter>("all");
  const providerFilter = ref<string | undefined>(undefined);
  const modelFilter = ref<string | undefined>(undefined);
  const statusFilter = ref<"all" | "2xx" | "err">("all");
  const page = ref(0);
  const pageSize = ref(20);

  const summary = ref<UsageSummary | null>(null);
  const summaryByApp = ref<UsageSummaryByApp[]>([]);
  const trends = ref<DailyStats[]>([]);
  const firstDate = ref<string | null>(null);
  const providerStats = ref<ProviderStats[]>([]);
  const modelStats = ref<ModelStats[]>([]);
  const paginatedLogs = ref<PaginatedLogs>({
    data: [],
    total: 0,
    page: 0,
    pageSize: 20,
  });

  let refreshTimer: number | null = null;
  let clockTimer: number | null = null;
  let unlistenUsage: (() => void) | null = null;
  let inFlightRefresh: Promise<void> | null = null;
  let refreshQueued = false;

  const syncedLabel = computed(() => {
    void relativeTick.value;
    return formatRelativeSyncTime(lastSyncMs.value);
  });

  const activeAppTypeArg = computed(() =>
    appFilter.value === "all" ? undefined : appFilter.value,
  );

  async function loadTodaySidebarSummary() {
    try {
      const today = resolveUsageRange({ preset: "today" });
      const res = await usageApi.getUsageSummary(today.startDate, today.endDate);
      todayCostUsd.value = res.totalCost;
    } catch {
      // ignore initial sidebar badge failure
    }
  }

  async function refreshAll() {
    if (inFlightRefresh) {
      refreshQueued = true;
      return inFlightRefresh;
    }
    inFlightRefresh = (async () => {
      loading.value = summary.value == null;
      try {
        const range = resolveUsageRange(rangeSelection);
        const appType = activeAppTypeArg.value;
        const prov = providerFilter.value;
        const mod = modelFilter.value;
        const statusCode =
          statusFilter.value === "2xx"
            ? 200
            : statusFilter.value === "err"
              ? 500
              : undefined;

        const [
          nextSummary,
          nextByApp,
          nextTrends,
          nextProviders,
          nextModels,
          nextLogs,
          nextFirstDate,
          nextLastSync,
          todaySum,
        ] = await Promise.all([
          usageApi.getUsageSummary(
            range.startDate,
            range.endDate,
            appType,
            prov,
            mod,
          ),
          usageApi.getUsageSummaryByApp(
            range.startDate,
            range.endDate,
            prov,
            mod,
          ),
          usageApi.getUsageTrends(
            range.startDate,
            range.endDate,
            appType,
            prov,
            mod,
          ),
          usageApi.getProviderStats(
            range.startDate,
            range.endDate,
            appType,
            prov,
            mod,
          ),
          usageApi.getModelStats(
            range.startDate,
            range.endDate,
            appType,
            prov,
            mod,
          ),
          usageApi.getRequestLogs(
            {
              appType,
              providerName: prov,
              model: mod,
              statusCode,
              startDate: range.startDate,
              endDate: range.endDate,
            },
            page.value,
            pageSize.value,
          ),
          usageApi.getUsageFirstDate(appType, prov, mod),
          usageApi.getSessionUsageLastSync(),
          rangeSelection.preset === "today" && !appType && !prov && !mod
            ? Promise.resolve(null)
            : (() => {
                const today = resolveUsageRange({ preset: "today" });
                return usageApi.getUsageSummary(today.startDate, today.endDate);
              })(),
        ]);

        summary.value = nextSummary;
        summaryByApp.value = nextByApp;
        trends.value = nextTrends;
        providerStats.value = nextProviders;
        modelStats.value = nextModels;
        paginatedLogs.value = nextLogs;
        firstDate.value = nextFirstDate;
        lastSyncMs.value = nextLastSync;
        todayCostUsd.value = todaySum ? todaySum.totalCost : nextSummary.totalCost;
      } finally {
        loading.value = false;
        inFlightRefresh = null;
        if (refreshQueued) {
          refreshQueued = false;
          void refreshAll();
        }
      }
    })();
    return inFlightRefresh;
  }

  function resetRefreshTimer() {
    if (refreshTimer != null) {
      window.clearInterval(refreshTimer);
      refreshTimer = null;
    }
    const interval = prefs.value.refreshIntervalMs;
    if (interval > 0) {
      refreshTimer = window.setInterval(() => {
        void refreshAll();
      }, interval);
    }
  }

  async function savePrefs(next: UsagePreferences) {
    prefs.value = { ...next };
    await usageApi.saveUsagePreferences(prefs.value);
    resetRefreshTimer();
  }

  async function syncNow(silent = false): Promise<SessionSyncResult | null> {
    if (syncing.value) return null;
    syncing.value = true;
    try {
      const res = await usageApi.syncSessionUsage();
      lastSyncMs.value =
        (await usageApi.getSessionUsageLastSync()) ?? Date.now();
      await refreshAll();
      if (!silent) {
        if (res.errors.length > 0) {
          syncBanner.value = {
            text: `已导入 ${res.imported} 条（部分失败：${res.errors[0]}）`,
            tone: "err",
          };
        } else {
          syncBanner.value = {
            text:
              res.imported > 0
                ? `已同步 ${res.filesScanned} 个文件，新增/更新 ${res.imported} 条记录`
                : `已扫描 ${res.filesScanned} 个文件，暂无新增用量`,
            tone: "ok",
          };
        }
      }
      return res;
    } catch (error) {
      if (!silent) {
        syncBanner.value = {
          text: `同步失败：${error instanceof Error ? error.message : String(error)}`,
          tone: "err",
        };
      }
      return null;
    } finally {
      syncing.value = false;
    }
  }

  async function rebuildCodex(): Promise<SessionSyncResult | null> {
    if (rebuildingCodex.value) return null;
    rebuildingCodex.value = true;
    try {
      const res = await usageApi.rebuildCodexUsage();
      lastSyncMs.value =
        (await usageApi.getSessionUsageLastSync()) ?? Date.now();
      await refreshAll();
      syncBanner.value = {
        text: `Codex 重建完成：导入 ${res.imported} 条记录`,
        tone: "ok",
      };
      return res;
    } catch (error) {
      syncBanner.value = {
        text: `重建 Codex 用量失败：${error instanceof Error ? error.message : String(error)}`,
        tone: "err",
      };
      return null;
    } finally {
      rebuildingCodex.value = false;
    }
  }

  async function maybeAutoSyncModelsDev() {
    try {
      const state = await usageApi.getModelsDevSyncConfig();
      const cfg = state.config;
      if (!cfg.autoSyncEnabled) return;
      const due =
        cfg.lastSyncAt == null ||
        Date.now() - cfg.lastSyncAt >= MODELS_DEV_AUTO_SYNC_INTERVAL_MS;
      if (!due) return;
      const catalog = await fetchModelsDevCatalog();
      const flat = flattenModelsDevCatalog(catalog);
      const selected = resolveModelsDevSelection(flat, cfg);
      const entries = toModelPricingEntries(selected);
      if (entries.length > 0) {
        await usageApi.updateModelPricingBatch(entries);
      }
      await usageApi.recordModelsDevSyncResult(Date.now(), null);
      await refreshAll();
    } catch (error) {
      await usageApi
        .recordModelsDevSyncResult(
          null,
          error instanceof Error ? error.message : String(error),
        )
        .catch(() => {});
    }
  }

  async function init() {
    if (!initialized.value) {
      initialized.value = true;
      try {
        prefs.value = await usageApi.getUsagePreferences();
      } catch {
        // fallback defaults
      }
    }
    if (!unlistenUsage) {
      unlistenUsage = await usageApi.onUsageLogRecorded(() => {
        void refreshAll();
      });
    }
    if (clockTimer == null) {
      clockTimer = window.setInterval(() => {
        relativeTick.value += 1;
      }, 30_000);
    }
    resetRefreshTimer();
    await refreshAll();
    void maybeAutoSyncModelsDev();
  }

  function dispose() {
    if (refreshTimer != null) {
      window.clearInterval(refreshTimer);
      refreshTimer = null;
    }
    if (clockTimer != null) {
      window.clearInterval(clockTimer);
      clockTimer = null;
    }
    if (unlistenUsage) {
      unlistenUsage();
      unlistenUsage = null;
    }
  }

  onUnmounted(dispose);

  return {
    prefs,
    loading,
    syncing,
    rebuildingCodex,
    syncBanner,
    syncedLabel,
    rangeSelection,
    appFilter,
    providerFilter,
    modelFilter,
    statusFilter,
    page,
    pageSize,
    summary,
    summaryByApp,
    trends,
    firstDate,
    providerStats,
    modelStats,
    paginatedLogs,
    init,
    dispose,
    refreshAll,
    savePrefs,
    syncNow,
    rebuildCodex,
    loadTodaySidebarSummary,
  };
}
