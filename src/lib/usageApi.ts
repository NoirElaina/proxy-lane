import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DailyStats,
  FetchedExchangeRates,
  LogFilters,
  ModelPricing,
  ModelsDevSyncConfig,
  ModelsDevSyncState,
  ModelStats,
  PaginatedLogs,
  ProviderStats,
  RequestLog,
  SessionSyncResult,
  UsagePreferences,
  UsageSummary,
  UsageSummaryByApp,
} from "@/types/usage";

export const usageApi = {
  getUsagePreferences: (): Promise<UsagePreferences> =>
    invoke("get_usage_preferences"),

  saveUsagePreferences: (prefs: UsagePreferences): Promise<void> =>
    invoke("save_usage_preferences", { prefs }),

  getUsageSummary: (
    startDate?: number,
    endDate?: number,
    appType?: string,
    providerName?: string,
    model?: string,
  ): Promise<UsageSummary> =>
    invoke("get_usage_summary", {
      startDate,
      endDate,
      appType,
      providerName,
      model,
    }),

  getSessionUsageSummary: (
    appType: string,
    sessionId: string,
  ): Promise<UsageSummary> =>
    invoke("get_session_usage_summary", { appType, sessionId }),

  getUsageSummaryByApp: (
    startDate?: number,
    endDate?: number,
    providerName?: string,
    model?: string,
  ): Promise<UsageSummaryByApp[]> =>
    invoke("get_usage_summary_by_app", {
      startDate,
      endDate,
      providerName,
      model,
    }),

  getUsageTrends: (
    startDate?: number,
    endDate?: number,
    appType?: string,
    providerName?: string,
    model?: string,
  ): Promise<DailyStats[]> =>
    invoke("get_usage_trends", {
      startDate,
      endDate,
      appType,
      providerName,
      model,
    }),

  getUsageFirstDate: (
    appType?: string,
    providerName?: string,
    model?: string,
  ): Promise<string | null> =>
    invoke("get_usage_first_date", { appType, providerName, model }),

  getProviderStats: (
    startDate?: number,
    endDate?: number,
    appType?: string,
    providerName?: string,
    model?: string,
  ): Promise<ProviderStats[]> =>
    invoke("get_provider_stats", {
      startDate,
      endDate,
      appType,
      providerName,
      model,
    }),

  getModelStats: (
    startDate?: number,
    endDate?: number,
    appType?: string,
    providerName?: string,
    model?: string,
  ): Promise<ModelStats[]> =>
    invoke("get_model_stats", {
      startDate,
      endDate,
      appType,
      providerName,
      model,
    }),

  getRequestLogs: (
    filters: LogFilters,
    page = 0,
    pageSize = 20,
  ): Promise<PaginatedLogs> =>
    invoke("get_request_logs", { filters, page, pageSize }),

  getRequestDetail: (requestId: string): Promise<RequestLog | null> =>
    invoke("get_request_detail", { requestId }),

  getModelPricing: (): Promise<ModelPricing[]> => invoke("get_model_pricing"),

  updateModelPricing: (
    modelId: string,
    displayName: string,
    inputCost: string,
    outputCost: string,
    cacheReadCost: string,
    cacheCreationCost: string,
  ): Promise<void> =>
    invoke("update_model_pricing", {
      modelId,
      displayName,
      inputCost,
      outputCost,
      cacheReadCost,
      cacheCreationCost,
    }),

  updateModelPricingBatch: (entries: ModelPricing[]): Promise<number> =>
    invoke("update_model_pricing_batch", { entries }),

  deleteModelPricing: (modelId: string): Promise<void> =>
    invoke("delete_model_pricing", { modelId }),

  getModelsDevSyncConfig: (): Promise<ModelsDevSyncState> =>
    invoke("get_models_dev_sync_config"),

  saveModelsDevSyncConfig: (config: ModelsDevSyncConfig): Promise<void> =>
    invoke("save_models_dev_sync_config", { config }),

  recordModelsDevSyncResult: (
    syncedAt: number | null,
    error: string | null,
  ): Promise<void> =>
    invoke("record_models_dev_sync_result", { syncedAt, error }),

  fetchModelsDev: (): Promise<string> => invoke("fetch_models_dev"),

  syncSessionUsage: (): Promise<SessionSyncResult> =>
    invoke("sync_session_usage"),

  getSessionUsageLastSync: (): Promise<number | null> =>
    invoke("get_session_usage_last_sync"),

  rebuildCodexUsage: (): Promise<SessionSyncResult> =>
    invoke("rebuild_codex_usage"),

  fetchExchangeRates: (): Promise<FetchedExchangeRates> =>
    invoke("fetch_exchange_rates"),

  onUsageLogRecorded: (handler: () => void): Promise<UnlistenFn> =>
    listen("usage-log-recorded", () => handler()),
};
