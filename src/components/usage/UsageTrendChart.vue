<script setup lang="ts">
import * as echarts from "echarts";
import { BarChart3Icon, TrendingUpIcon } from "@lucide/vue";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  formatAxisTokensZh,
  formatInt,
  formatMoney,
  formatTokensCompact,
  resolveCurrencyRate,
} from "@/lib/usageFormat";
import type {
  DailyStats,
  UsagePreferences,
  UsageRangePreset,
} from "@/types/usage";

const props = defineProps<{
  trends: DailyStats[];
  metric: "cost" | "requests" | "tokens";
  preset: UsageRangePreset;
  prefs: UsagePreferences;
  loading?: boolean;
}>();

interface ChartBucket {
  label: string;
  fullLabel: string;
  value: number;
  requestCount: number;
  totalCost: string;
  freshInput: number;
  output: number;
  cacheCreate: number;
  cacheRead: number;
  totalTokens: number;
}

const chartEl = ref<HTMLDivElement | null>(null);
const chartType = ref<"bar" | "line">("bar");
let chartInstance: echarts.ECharts | null = null;
let resizeObserver: ResizeObserver | null = null;

const isHourly = computed(
  () =>
    props.preset === "today" ||
    props.preset === "1d" ||
    props.trends.some((d) => d.date.includes("T")),
);

const chartTitle = computed(() => {
  const unit =
    props.metric === "cost"
      ? "费用"
      : props.metric === "requests"
        ? "请求数"
        : "Tokens";
  return `${unit} · ${isHourly.value ? "按小时" : "按天"}`;
});

function metricValue(item: DailyStats, rate: number): number {
  const tokens =
    item.totalInputTokens +
    item.totalOutputTokens +
    item.totalCacheCreationTokens +
    item.totalCacheReadTokens;
  const raw =
    props.metric === "cost"
      ? Number.parseFloat(item.totalCost) * rate
      : props.metric === "requests"
        ? item.requestCount
        : tokens || item.totalTokens;
  return Number.isFinite(raw) ? Math.max(0, raw) : 0;
}

const buckets = computed<ChartBucket[]>(() => {
  const rate = resolveCurrencyRate(props.prefs).rate;

  if (props.preset === "today") {
    const byHour = new Map<number, DailyStats>();
    for (const item of props.trends) {
      if (item.date.includes("T")) {
        const dt = new Date(item.date);
        if (!Number.isNaN(dt.getTime())) {
          byHour.set(dt.getHours(), item);
        }
      }
    }
    const list: ChartBucket[] = [];
    for (let h = 0; h < 24; h++) {
      const hh = `${String(h).padStart(2, "0")}:00`;
      const hit = byHour.get(h);
      if (hit) {
        const totalTokens =
          hit.totalInputTokens +
          hit.totalOutputTokens +
          hit.totalCacheCreationTokens +
          hit.totalCacheReadTokens;
        list.push({
          label: hh,
          fullLabel: `今日 ${hh}`,
          value: metricValue(hit, rate),
          requestCount: hit.requestCount,
          totalCost: hit.totalCost,
          freshInput: hit.totalInputTokens,
          output: hit.totalOutputTokens,
          cacheCreate: hit.totalCacheCreationTokens,
          cacheRead: hit.totalCacheReadTokens,
          totalTokens: totalTokens || hit.totalTokens,
        });
      } else {
        list.push({
          label: hh,
          fullLabel: `今日 ${hh}`,
          value: 0,
          requestCount: 0,
          totalCost: "0",
          freshInput: 0,
          output: 0,
          cacheCreate: 0,
          cacheRead: 0,
          totalTokens: 0,
        });
      }
    }
    return list;
  }

  return props.trends.map((item) => {
    const totalTokens =
      item.totalInputTokens +
      item.totalOutputTokens +
      item.totalCacheCreationTokens +
      item.totalCacheReadTokens;
    let label = item.date;
    let fullLabel = item.date;
    if (item.date.includes("T")) {
      const dt = new Date(item.date);
      if (!Number.isNaN(dt.getTime())) {
        const pad = (n: number) => String(n).padStart(2, "0");
        label = `${pad(dt.getHours())}:00`;
        fullLabel = `${pad(dt.getMonth() + 1)}-${pad(dt.getDate())} ${label}`;
      }
    } else if (/^\d{4}-\d{2}-\d{2}$/.test(item.date)) {
      label = item.date.slice(5);
    }
    return {
      label,
      fullLabel,
      value: metricValue(item, rate),
      requestCount: item.requestCount,
      totalCost: item.totalCost,
      freshInput: item.totalInputTokens,
      output: item.totalOutputTokens,
      cacheCreate: item.totalCacheCreationTokens,
      cacheRead: item.totalCacheReadTokens,
      totalTokens: totalTokens || item.totalTokens,
    };
  });
});

function cssVar(name: string, fallback: string): string {
  if (typeof window === "undefined") return fallback;
  const val = getComputedStyle(document.documentElement)
    .getPropertyValue(name)
    .trim();
  return val || fallback;
}

function renderChart() {
  if (!chartEl.value) return;
  if (!chartInstance) {
    chartInstance = echarts.init(chartEl.value);
  }

  const data = buckets.value;
  const sym = resolveCurrencyRate(props.prefs).symbol;
  const mutedFg = cssVar("--muted-foreground", "#71717a");
  const borderClr = cssVar("--border", "#e4e4e7");
  const popoverBg = cssVar("--popover", "#ffffff");
  const popoverFg = cssVar("--popover-foreground", "#09090b");
  const accentColor = "#0284c7";

  const isLine = chartType.value === "line";

  const option: echarts.EChartsOption = {
    animationDuration: 280,
    grid: {
      top: 12,
      right: 12,
      bottom: 24,
      left: 52,
    },
    tooltip: {
      trigger: "axis",
      axisPointer: {
        type: isLine ? "line" : "shadow",
        shadowStyle: {
          color: "rgba(2, 132, 199, 0.08)",
        },
      },
      backgroundColor: popoverBg,
      borderColor: borderClr,
      borderWidth: 1,
      padding: [10, 12],
      textStyle: {
        color: popoverFg,
        fontSize: 12,
      },
      formatter: (params: unknown) => {
        const arr = Array.isArray(params) ? params : [params];
        const first = arr[0] as { dataIndex?: number } | undefined;
        const idx = first?.dataIndex ?? -1;
        const b = data[idx];
        if (!b) return "";
        return [
          `<div style="font-weight:600;margin-bottom:6px">${b.fullLabel}</div>`,
          `<div style="display:flex;justify-content:space-between;gap:16px"><span style="opacity:.7">费用</span><span style="font-family:monospace;font-weight:600">${formatMoney(b.totalCost, props.prefs)}</span></div>`,
          `<div style="display:flex;justify-content:space-between;gap:16px"><span style="opacity:.7">请求数</span><span style="font-family:monospace">${formatInt(b.requestCount)}</span></div>`,
          `<div style="display:flex;justify-content:space-between;gap:16px"><span style="opacity:.7">总 Tokens</span><span style="font-family:monospace">${formatTokensCompact(b.totalTokens)}</span></div>`,
          `<div style="display:flex;justify-content:space-between;gap:16px"><span style="opacity:.7">新增输入 / 输出</span><span style="font-family:monospace">${formatTokensCompact(b.freshInput)} / ${formatTokensCompact(b.output)}</span></div>`,
          `<div style="display:flex;justify-content:space-between;gap:16px"><span style="opacity:.7">缓存命中</span><span style="font-family:monospace">${formatTokensCompact(b.cacheRead)}</span></div>`,
        ].join("");
      },
    },
    xAxis: {
      type: "category",
      data: data.map((d) => d.label),
      boundaryGap: !isLine,
      axisLine: { lineStyle: { color: borderClr } },
      axisTick: { show: false },
      axisLabel: {
        color: mutedFg,
        fontSize: 11,
        interval: data.length > 16 ? 1 : "auto",
      },
    },
    yAxis: {
      type: "value",
      splitNumber: 3,
      axisLine: { show: false },
      axisTick: { show: false },
      splitLine: {
        lineStyle: {
          color: borderClr,
          type: "dashed",
          opacity: 0.65,
        },
      },
      axisLabel: {
        color: mutedFg,
        fontSize: 11,
        formatter: (value: number) => {
          if (value <= 0) return "0";
          if (props.metric === "cost") {
            return `${sym}${value >= 10 ? value.toFixed(0) : value.toFixed(2)}`;
          }
          return formatAxisTokensZh(value);
        },
      },
    },
    series: [
      isLine
        ? {
            type: "line",
            smooth: 0.3,
            symbol: "circle",
            symbolSize: 5,
            showSymbol: false,
            data: data.map((d) => d.value),
            lineStyle: {
              width: 2.2,
              color: accentColor,
            },
            itemStyle: {
              color: accentColor,
            },
            areaStyle: {
              color: new echarts.graphic.LinearGradient(0, 0, 0, 1, [
                { offset: 0, color: "rgba(2, 132, 199, 0.28)" },
                { offset: 1, color: "rgba(2, 132, 199, 0.02)" },
              ]),
            },
          }
        : {
            type: "bar",
            data: data.map((d) => d.value),
            barMaxWidth: 26,
            itemStyle: {
              color: new echarts.graphic.LinearGradient(0, 0, 0, 1, [
                { offset: 0, color: "#0ea5e9" },
                { offset: 1, color: "#0284c7" },
              ]),
              borderRadius: [4, 4, 0, 0],
            },
            emphasis: {
              itemStyle: {
                color: "#0369a1",
              },
            },
          },
    ],
  };

  chartInstance.setOption(option, true);
}

watch(
  [buckets, chartType, () => props.metric, () => props.prefs],
  () => {
    renderChart();
  },
  { deep: true },
);

onMounted(() => {
  renderChart();
  if (chartEl.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => {
      chartInstance?.resize();
    });
    resizeObserver.observe(chartEl.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  chartInstance?.dispose();
  chartInstance = null;
});
</script>

<template>
  <Card class="gap-0 px-5 py-4">
    <div class="mb-2 flex items-center justify-between gap-4">
      <span class="text-xs font-medium text-foreground">{{ chartTitle }}</span>
      <div class="flex items-center gap-0.5 rounded-md border bg-muted/50 p-0.5">
        <Button
          type="button"
          size="icon"
          variant="ghost"
          class="size-6 rounded-sm"
          :class="chartType === 'bar' ? 'bg-background shadow-2xs text-foreground' : 'text-muted-foreground'"
          aria-label="柱状图"
          @click="chartType = 'bar'"
        >
          <BarChart3Icon class="size-3.5" />
        </Button>
        <Button
          type="button"
          size="icon"
          variant="ghost"
          class="size-6 rounded-sm"
          :class="chartType === 'line' ? 'bg-background shadow-2xs text-foreground' : 'text-muted-foreground'"
          aria-label="面积折线图"
          @click="chartType = 'line'"
        >
          <TrendingUpIcon class="size-3.5" />
        </Button>
      </div>
    </div>

    <div
      v-if="!trends.length && loading"
      class="flex h-44 items-center justify-center text-xs text-muted-foreground"
    >
      正在加载趋势...
    </div>
    <div ref="chartEl" class="h-44 w-full" :class="{ hidden: !trends.length && loading }" />
  </Card>
</template>
