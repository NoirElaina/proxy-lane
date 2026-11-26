import { usageApi } from "@/lib/usageApi";
import type { ModelPricing, ModelsDevSyncConfig } from "@/types/usage";

export interface ModelsDevCost {
  input?: number;
  output?: number;
  cache_read?: number;
  cache_write?: number;
}

export interface ModelsDevModalities {
  input?: string[];
  output?: string[];
}

export interface ModelsDevModel {
  id?: string;
  name?: string;
  release_date?: string;
  cost?: ModelsDevCost;
  modalities?: ModelsDevModalities;
  status?: string;
}

export interface ModelsDevProvider {
  id?: string;
  name?: string;
  api?: string;
  models?: Record<string, ModelsDevModel>;
}

export type ModelsDevResponse = Record<string, ModelsDevProvider>;

export interface ModelsDevEntry {
  key: string;
  providerId: string;
  providerName: string;
  modelId: string;
  normalizedId: string;
  modelName: string;
  releaseDate: string;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
}

export async function fetchModelsDevCatalog(): Promise<ModelsDevResponse> {
  const raw = await usageApi.fetchModelsDev();
  return JSON.parse(raw) as ModelsDevResponse;
}

export function normalizeModelsDevModelId(modelId: string): string {
  const afterSlash = modelId.slice(modelId.lastIndexOf("/") + 1);
  const beforeColon = afterSlash.split(":")[0] ?? "";
  let normalized = beforeColon.trim().replace(/@/g, "-").toLowerCase();
  if (normalized.endsWith("[1m]")) {
    normalized = normalized.slice(0, -"[1m]".length).trim();
  }
  return normalized;
}

const NON_TEXT_MODEL_MARKERS = [
  "audio",
  "deprecated",
  "embedding",
  "image",
  "moderation",
  "realtime",
  "transcribe",
  "tts",
  "video",
];
const NON_TEXT_OUTPUT_MODALITIES = new Set(["audio", "image", "video"]);

function isTextPricingModel(modelId: string, model?: ModelsDevModel): boolean {
  if (model?.status?.toLowerCase() === "deprecated") return false;
  const outputModalities = model?.modalities?.output
    ?.filter((m): m is string => typeof m === "string")
    .map((m) => m.toLowerCase());
  if (
    outputModalities?.length &&
    (!outputModalities.includes("text") ||
      outputModalities.some((m) => NON_TEXT_OUTPUT_MODALITIES.has(m)))
  ) {
    return false;
  }
  const searchable = `${modelId} ${model?.name ?? ""}`.toLowerCase();
  return !NON_TEXT_MODEL_MARKERS.some((marker) => searchable.includes(marker));
}

export function formatModelsDevPrice(value: number): string {
  if (!Number.isFinite(value) || value <= 0 || value >= 1e12) return "0";
  const trimmed = value.toFixed(6).replace(/0+$/, "").replace(/\.$/, "");
  return trimmed || "0";
}

export function flattenModelsDevCatalog(data: ModelsDevResponse): ModelsDevEntry[] {
  const entries: ModelsDevEntry[] = [];
  for (const [providerId, provider] of Object.entries(data)) {
    if (!provider || typeof provider !== "object") continue;
    const providerName = provider.name || providerId;
    for (const [modelId, model] of Object.entries(provider.models ?? {})) {
      if (!isTextPricingModel(modelId, model)) continue;
      const cost = model?.cost;
      const input = typeof cost?.input === "number" ? cost.input : null;
      const output = typeof cost?.output === "number" ? cost.output : null;
      if (input === null && output === null) continue;
      const normalizedId = normalizeModelsDevModelId(modelId);
      if (!normalizedId) continue;
      entries.push({
        key: `${providerId}/${modelId}`,
        providerId,
        providerName,
        modelId,
        normalizedId,
        modelName: model?.name || modelId,
        releaseDate:
          typeof model?.release_date === "string" ? model.release_date : "",
        input: input ?? 0,
        output: output ?? 0,
        cacheRead: typeof cost?.cache_read === "number" ? cost.cache_read : 0,
        cacheWrite: typeof cost?.cache_write === "number" ? cost.cache_write : 0,
      });
    }
  }
  entries.sort(
    (a, b) =>
      b.releaseDate.localeCompare(a.releaseDate) ||
      a.modelName.localeCompare(b.modelName),
  );
  return entries;
}

const COMMON_MODEL_LIMIT_PER_FAMILY = 6;
const COMMON_FAMILY_RULES: Array<{
  providers: ReadonlySet<string>;
  matches: (id: string) => boolean;
}> = [
  { providers: new Set(["anthropic"]), matches: (id) => id.startsWith("claude-") },
  {
    providers: new Set(["openai"]),
    matches: (id) =>
      id.startsWith("gpt-") ||
      id.startsWith("o1-") ||
      id.startsWith("o3-") ||
      id.startsWith("o4-"),
  },
  { providers: new Set(["google"]), matches: (id) => id.startsWith("gemini-") },
  { providers: new Set(["xai"]), matches: (id) => id.startsWith("grok-") },
  { providers: new Set(["deepseek"]), matches: (id) => id.startsWith("deepseek-") },
  { providers: new Set(["alibaba"]), matches: (id) => id.startsWith("qwen") },
  { providers: new Set(["xiaomi"]), matches: (id) => id.startsWith("mimo-") },
  { providers: new Set(["longcat"]), matches: (id) => id.startsWith("longcat-") },
  { providers: new Set(["moonshotai"]), matches: (id) => id.startsWith("kimi-") },
  { providers: new Set(["minimax-cn"]), matches: (id) => id.startsWith("minimax-m") },
  { providers: new Set(["zai"]), matches: (id) => id.startsWith("glm-") },
];

export function getCommonModelKeys(entries: ModelsDevEntry[]): Set<string> {
  const keys = new Set<string>();
  for (const rule of COMMON_FAMILY_RULES) {
    let count = 0;
    for (const entry of entries) {
      if (
        rule.providers.has(entry.providerId) &&
        rule.matches(entry.modelId.toLowerCase())
      ) {
        keys.add(entry.key);
        count += 1;
        if (count >= COMMON_MODEL_LIMIT_PER_FAMILY) break;
      }
    }
  }
  return keys;
}

export function resolveModelsDevSelection(
  entries: ModelsDevEntry[],
  config: ModelsDevSyncConfig,
): ModelsDevEntry[] {
  const explicit = new Set(config.selectedModelKeys);
  const excluded = new Set(config.excludedCommonModelKeys);
  const common = config.includeCommonModels
    ? getCommonModelKeys(entries)
    : new Set<string>();
  return entries.filter(
    (entry) =>
      explicit.has(entry.key) ||
      (common.has(entry.key) && !excluded.has(entry.key)),
  );
}

export function toModelPricingEntries(entries: ModelsDevEntry[]): ModelPricing[] {
  const byModelId = new Map<string, ModelPricing>();
  for (const entry of entries) {
    if (byModelId.has(entry.normalizedId)) continue;
    byModelId.set(entry.normalizedId, {
      modelId: entry.normalizedId,
      displayName: entry.modelName,
      inputCostPerMillion: formatModelsDevPrice(entry.input),
      outputCostPerMillion: formatModelsDevPrice(entry.output),
      cacheReadCostPerMillion: formatModelsDevPrice(entry.cacheRead),
      cacheCreationCostPerMillion: formatModelsDevPrice(entry.cacheWrite),
    });
  }
  return Array.from(byModelId.values());
}
