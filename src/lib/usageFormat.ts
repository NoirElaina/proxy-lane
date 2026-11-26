import type { UsagePreferences } from "@/types/usage";

export const CURRENCY_META: Record<
  string,
  { symbol: string; label: string; decimals: number }
> = {
  USD: { symbol: "$", label: "美元 (USD)", decimals: 2 },
  CNY: { symbol: "¥", label: "人民币 (CNY)", decimals: 2 },
  EUR: { symbol: "€", label: "欧元 (EUR)", decimals: 2 },
  JPY: { symbol: "¥", label: "日元 (JPY)", decimals: 0 },
  TWD: { symbol: "NT$", label: "新台币 (TWD)", decimals: 2 },
  TRY: { symbol: "₺", label: "土耳其里拉 (TRY)", decimals: 2 },
  KRW: { symbol: "₩", label: "韩元 (KRW)", decimals: 0 },
};

export const CURRENCY_DEFAULT_RATES: Record<string, number> = {
  USD: 1,
  CNY: 7.25,
  EUR: 0.92,
  JPY: 155,
  TWD: 32.5,
  TRY: 36,
  KRW: 1450,
};

export function resolveCurrencyRate(
  prefs: UsagePreferences | undefined,
): { code: string; symbol: string; rate: number; decimals: number } {
  const code = (prefs?.currency || "USD").toUpperCase();
  const meta = CURRENCY_META[code] ?? CURRENCY_META.USD;
  if (code === "USD") {
    return { code: "USD", symbol: meta.symbol, rate: 1, decimals: meta.decimals };
  }
  const sourceMap =
    prefs?.rateSource === "auto"
      ? prefs.autoExchangeRates
      : prefs?.exchangeRates;
  const candidate = sourceMap?.[code] ?? CURRENCY_DEFAULT_RATES[code] ?? 1;
  const rate = Number.isFinite(candidate) && candidate > 0 ? candidate : 1;
  return { code, symbol: meta.symbol, rate, decimals: meta.decimals };
}

export function parseFiniteNumber(
  value: number | string | null | undefined,
): number | null {
  if (value == null) return null;
  const num = typeof value === "number" ? value : Number.parseFloat(value);
  return Number.isFinite(num) ? num : null;
}

export function formatMoney(
  usdAmount: number | string | null | undefined,
  prefs?: UsagePreferences,
  options?: { minDecimals?: number; maxDecimals?: number },
): string {
  const raw = parseFiniteNumber(usdAmount) ?? 0;
  const { symbol, rate, decimals } = resolveCurrencyRate(prefs);
  const converted = raw * rate;
  const minD = options?.minDecimals ?? decimals;
  const maxD = options?.maxDecimals ?? Math.max(minD, decimals);
  if (converted > 0 && converted < Math.pow(10, -minD) && maxD < 4) {
    return `${symbol}${converted.toFixed(4)}`;
  }
  return `${symbol}${converted.toLocaleString("zh-CN", {
    minimumFractionDigits: minD,
    maximumFractionDigits: maxD,
  })}`;
}

export function formatMoneyExact(
  usdAmount: number | string | null | undefined,
  prefs?: UsagePreferences,
): string {
  return formatMoney(usdAmount, prefs, { minDecimals: 4, maxDecimals: 6 });
}

export function formatInt(value: number | null | undefined): string {
  const num = Math.round(value ?? 0);
  return num.toLocaleString("zh-CN");
}

export function formatTokensCompact(value: number | null | undefined): string {
  const n = Math.max(0, value ?? 0);
  if (n >= 1_000_000_000) {
    return `${(n / 1_000_000_000).toFixed(2).replace(/\.?0+$/, "")}B`;
  }
  if (n >= 1_000_000) {
    return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
  }
  if (n >= 10_000) {
    return `${(n / 1_000).toFixed(1).replace(/\.0$/, "")}K`;
  }
  return formatInt(n);
}

export function formatAxisTokensZh(value: number): string {
  if (value <= 0) return "0";
  if (value >= 100_000_000) {
    return `${(value / 100_000_000).toFixed(1).replace(/\.0$/, "")}亿`;
  }
  if (value >= 10_000) {
    return `${(value / 10_000).toFixed(1).replace(/\.0$/, "")}万`;
  }
  return formatInt(value);
}

export function formatHitRatePercent(
  cacheReadTokens: number,
  cacheableInputTokens: number,
): string {
  if (cacheableInputTokens <= 0) return "—";
  const pct = Math.max(
    0,
    Math.min(100, (cacheReadTokens / cacheableInputTokens) * 100),
  );
  return `${pct.toFixed(1)}%`;
}

export function formatLatencyMs(ms: number | null | undefined): string {
  if (ms == null || ms <= 0 || !Number.isFinite(ms)) return "—";
  if (ms >= 1000) return `${(ms / 1000).toFixed(1)}s`;
  return `${Math.round(ms)}ms`;
}

export const SPEED_MIN_OUTPUT_TOKENS = 100;
export const SPEED_ESTIMATE_MIN_OUTPUT_TOKENS = 200;

export function formatSpeedTps(
  outputTokens: number | undefined,
  durationMs: number | undefined,
  approx = false,
): string {
  if (!outputTokens || !durationMs || durationMs <= 0) return "—";
  const tps = (outputTokens * 1000) / durationMs;
  if (!Number.isFinite(tps) || tps <= 0 || tps > 5000) return "—";
  return `${approx ? "≈" : ""}${Math.round(tps)} tok/s`;
}

export function formatLogSpeed(log: {
  outputTokens: number;
  latencyMs: number;
  firstTokenMs?: number;
  dataSource?: string;
}): string {
  const isSession = log.dataSource && log.dataSource !== "proxy";
  if (!isSession && log.firstTokenMs != null && log.latencyMs > log.firstTokenMs) {
    if (log.outputTokens < SPEED_MIN_OUTPUT_TOKENS) return "—";
    return formatSpeedTps(log.outputTokens, log.latencyMs - log.firstTokenMs, false);
  }
  if (log.outputTokens >= SPEED_ESTIMATE_MIN_OUTPUT_TOKENS && log.latencyMs > 0) {
    const decodeMs =
      log.firstTokenMs != null && log.latencyMs > log.firstTokenMs
        ? log.latencyMs - log.firstTokenMs
        : log.latencyMs;
    return formatSpeedTps(log.outputTokens, decodeMs, true);
  }
  return "—";
}

export function formatFirstToken(log: {
  firstTokenMs?: number;
  dataSource?: string;
}): string {
  if (log.firstTokenMs == null || log.firstTokenMs <= 0) return "—";
  const prefix = log.dataSource && log.dataSource !== "proxy" ? "≈" : "";
  return `${prefix}${formatLatencyMs(log.firstTokenMs)}`;
}

export function formatRelativeSyncTime(tsMs: number | null): string {
  if (!tsMs) return "未同步";
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (diffSec < 60) return "刚刚同步";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin} 分钟前同步`;
  const diffHour = Math.floor(diffMin / 60);
  if (diffHour < 24) return `${diffHour} 小时前同步`;
  return new Date(tsMs).toLocaleString("zh-CN");
}
