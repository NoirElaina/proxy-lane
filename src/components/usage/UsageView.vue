<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import {
  CalendarIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  FilterXIcon,
  RefreshCwIcon,
  Settings2Icon,
} from "@lucide/vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import AppBrandIcon from "@/components/usage/AppBrandIcon.vue";
import RequestDetailDialog from "@/components/usage/RequestDetailDialog.vue";
import UsageHero from "@/components/usage/UsageHero.vue";
import UsageSettingsDialog from "@/components/usage/UsageSettingsDialog.vue";
import UsageTrendChart from "@/components/usage/UsageTrendChart.vue";
import { useUsageDashboard } from "@/composables/useUsage";
import { getAppDisplayMeta, getUsageProviderLabel } from "@/lib/appDisplay";
import {
  formatFirstToken,
  formatHitRatePercent,
  formatInt,
  formatLatencyMs,
  formatLogSpeed,
  formatMoney,
  formatSpeedTps,
  formatTokensCompact,
} from "@/lib/usageFormat";
import { getUsageRangePresetLabel } from "@/lib/usageRange";
import {
  KNOWN_APP_TYPES,
  isUnpricedUsage,
  type ModelStats,
  type ProviderStats,
  type UsageRangePreset,
} from "@/types/usage";

const {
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
  providerStats,
  modelStats,
  paginatedLogs,
  init,
  refreshAll,
  savePrefs,
  syncNow,
  rebuildCodex,
} = useUsageDashboard();

const heroMetric = ref<"cost" | "requests" | "tokens">("tokens");
const activeTab = ref<"logs" | "providers" | "models">("logs");
const selectedRequestId = ref<string | null>(null);
const showSettings = ref(false);
const customStartInput = ref("");
const customEndInput = ref("");

const PRESET_OPTIONS: UsageRangePreset[] = [
  "today",
  "1d",
  "7d",
  "14d",
  "30d",
  "all",
  "custom",
];

const appUsageMap = computed(() => {
  const map = new Map<string, number>();
  for (const row of summaryByApp.value) {
    map.set(row.appType, row.summary.totalRequests);
  }
  return map;
});

const hasScopedFilter = computed(
  () =>
    appFilter.value !== "all" ||
    providerFilter.value != null ||
    modelFilter.value != null,
);

const totalPages = computed(() =>
  Math.max(1, Math.ceil((paginatedLogs.value.total || 0) / pageSize.value)),
);

function onPresetChange(val: unknown) {
  const next = String(val) as UsageRangePreset;
  rangeSelection.preset = next;
  if (next === "custom") {
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    const todayStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
    if (!customStartInput.value) customStartInput.value = todayStr;
    if (!customEndInput.value) customEndInput.value = todayStr;
    applyCustomDates();
  } else {
    page.value = 0;
    void refreshAll();
  }
}

function applyCustomDates() {
  if (customStartInput.value) {
    const [y, m, d] = customStartInput.value.split("-").map(Number);
    rangeSelection.customStartDate = Math.floor(
      new Date(y, (m || 1) - 1, d || 1, 0, 0, 0).getTime() / 1000,
    );
  }
  if (customEndInput.value) {
    const [y, m, d] = customEndInput.value.split("-").map(Number);
    rangeSelection.customEndDate = Math.floor(
      new Date(y, (m || 1) - 1, d || 1, 23, 59, 59).getTime() / 1000,
    );
  }
  page.value = 0;
  void refreshAll();
}

function selectApp(app: "all" | (typeof KNOWN_APP_TYPES)[number]) {
  appFilter.value = app;
  page.value = 0;
  void refreshAll();
}

function selectModel(model: string) {
  modelFilter.value = modelFilter.value === model ? undefined : model;
  page.value = 0;
  void refreshAll();
}

function selectProviderRow(row: ProviderStats) {
  const isSame =
    appFilter.value === row.appType && providerFilter.value === row.providerName;
  if (isSame) {
    providerFilter.value = undefined;
  } else {
    if ((KNOWN_APP_TYPES as readonly string[]).includes(row.appType)) {
      appFilter.value = row.appType as (typeof KNOWN_APP_TYPES)[number];
    }
    providerFilter.value = row.providerName;
  }
  page.value = 0;
  void refreshAll();
}

function clearAllScopeFilters() {
  appFilter.value = "all";
  providerFilter.value = undefined;
  modelFilter.value = undefined;
  page.value = 0;
  void refreshAll();
}

function formatLogTime(unixSec: number): string {
  const d = new Date(unixSec * 1000);
  if (rangeSelection.preset === "today" || rangeSelection.preset === "1d") {
    return d.toLocaleTimeString("zh-CN", {
      hour12: false,
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  }
  return d.toLocaleString("zh-CN", {
    hour12: false,
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function formatAggSpeed(row: ProviderStats | ModelStats): string {
  if (
    row.speedOutputTokens &&
    row.speedGenerationMs &&
    row.speedGenerationMs > 0
  ) {
    return formatSpeedTps(row.speedOutputTokens, row.speedGenerationMs, false);
  }
  if (
    row.estSpeedOutputTokens &&
    row.estSpeedDurationMs &&
    row.estSpeedDurationMs > 0
  ) {
    return formatSpeedTps(row.estSpeedOutputTokens, row.estSpeedDurationMs, true);
  }
  return "—";
}

function formatAggFirstToken(row: ProviderStats | ModelStats): string {
  if (row.firstTokenMedianMs != null && row.firstTokenMedianMs > 0) {
    return formatLatencyMs(row.firstTokenMedianMs);
  }
  if (row.estFirstTokenMedianMs != null && row.estFirstTokenMedianMs > 0) {
    return `≈${formatLatencyMs(row.estFirstTokenMedianMs)}`;
  }
  return "—";
}

watch(statusFilter, () => {
  page.value = 0;
  void refreshAll();
});

watch(pageSize, () => {
  page.value = 0;
  void refreshAll();
});

onMounted(() => {
  void init();
});
</script>

<template>
  <div class="flex h-full flex-col overflow-hidden">
    <header class="flex h-16 shrink-0 items-center justify-between border-b bg-card/85 px-6 backdrop-blur-sm">
      <div class="flex items-center gap-3">
        <h1 class="text-base font-semibold tracking-tight">用量统计</h1>
        <Badge
          v-if="syncBanner"
          :variant="syncBanner.tone === 'err' ? 'destructive' : 'secondary'"
          class="text-[11px] font-normal"
        >
          {{ syncBanner.text }}
        </Badge>
      </div>

      <div class="flex items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          class="h-8 gap-1.5 px-3 text-xs"
          :disabled="syncing"
          @click="syncNow(false)"
        >
          <RefreshCwIcon class="size-3.5" :class="{ 'animate-spin': syncing }" />
          <span>{{ syncing ? "同步中..." : syncedLabel }}</span>
        </Button>

        <Button
          variant="outline"
          size="icon"
          class="size-8"
          aria-label="用量设置"
          @click="showSettings = true"
        >
          <Settings2Icon class="size-3.5" />
        </Button>
      </div>
    </header>

    <div class="flex-1 overflow-y-auto p-6 space-y-4">
      <div class="flex flex-wrap items-center gap-2">
        <Select :model-value="rangeSelection.preset" @update:model-value="onPresetChange">
          <SelectTrigger class="h-8 w-28 text-xs">
            <CalendarIcon class="mr-1.5 size-3.5 text-muted-foreground" />
            <SelectValue />
          </SelectTrigger>
          <SelectContent position="popper">
            <SelectItem
              v-for="preset in PRESET_OPTIONS"
              :key="preset"
              :value="preset"
            >
              {{ getUsageRangePresetLabel(preset) }}
            </SelectItem>
          </SelectContent>
        </Select>

        <div
          v-if="rangeSelection.preset === 'custom'"
          class="flex items-center gap-1.5"
        >
          <Input
            v-model="customStartInput"
            type="date"
            class="h-8 w-36 text-xs"
            @change="applyCustomDates"
          />
          <span class="text-xs text-muted-foreground">-</span>
          <Input
            v-model="customEndInput"
            type="date"
            class="h-8 w-36 text-xs"
            @change="applyCustomDates"
          />
        </div>

        <div class="flex flex-wrap items-center gap-0.5 rounded-lg border bg-card p-1">
          <Button
            type="button"
            size="sm"
            :variant="appFilter === 'all' ? 'secondary' : 'ghost'"
            class="h-6 px-2.5 text-xs"
            @click="selectApp('all')"
          >
            全部
          </Button>

          <Tooltip v-for="app in KNOWN_APP_TYPES" :key="app">
            <TooltipTrigger as-child>
              <Button
                type="button"
                size="sm"
                :variant="appFilter === app ? 'secondary' : 'ghost'"
                class="h-6 gap-1.5 px-2 text-xs"
                :class="(appUsageMap.get(app) ?? 0) > 0 || appFilter === app ? 'opacity-100' : 'opacity-45 hover:opacity-90'"
                @click="selectApp(app)"
              >
                <AppBrandIcon :app="app" :size="14" />
                <span v-if="appFilter === app" class="hidden sm:inline">
                  {{ getAppDisplayMeta(app).shortLabel }}
                </span>
              </Button>
            </TooltipTrigger>
            <TooltipContent>
              {{ getAppDisplayMeta(app).label }}
              <template v-if="appUsageMap.get(app)">
                · {{ formatInt(appUsageMap.get(app)) }} 次
              </template>
            </TooltipContent>
          </Tooltip>
        </div>

        <Select
          :model-value="modelFilter ?? '__all__'"
          @update:model-value="(val) => { modelFilter = val === '__all__' ? undefined : String(val); page = 0; void refreshAll(); }"
        >
          <SelectTrigger class="h-8 min-w-[148px] max-w-[240px] text-xs">
            <SelectValue placeholder="所有模型" />
          </SelectTrigger>
          <SelectContent position="popper">
            <SelectItem value="__all__">所有模型</SelectItem>
            <SelectItem
              v-for="m in modelStats"
              :key="m.model"
              :value="m.model"
            >
              {{ m.model }} ({{ formatInt(m.requestCount) }})
            </SelectItem>
          </SelectContent>
        </Select>

        <Button
          v-if="hasScopedFilter"
          variant="ghost"
          size="sm"
          class="h-8 gap-1 px-2 text-xs text-muted-foreground hover:text-foreground"
          @click="clearAllScopeFilters"
        >
          <FilterXIcon class="size-3.5" />
          清除筛选
        </Button>
      </div>

      <UsageHero
        :summary="summary"
        :prefs="prefs"
        :active-metric="heroMetric"
        @update:active-metric="(m) => { heroMetric = m }"
      />

      <UsageTrendChart
        :trends="trends"
        :metric="heroMetric"
        :preset="rangeSelection.preset"
        :prefs="prefs"
        :loading="loading"
      />

      <Card class="gap-0 py-0 overflow-hidden">
        <Tabs v-model="activeTab" class="gap-0">
          <div class="flex flex-wrap items-center justify-between gap-2 border-b px-4 py-1.5">
            <TabsList variant="line" class="h-9">
              <TabsTrigger value="logs" class="text-xs px-3">
                请求日志
                <Badge variant="secondary" class="ml-1.5 px-1.5 py-0 text-[10px] font-normal tabular-nums">
                  {{ formatInt(paginatedLogs.total) }}
                </Badge>
              </TabsTrigger>
              <TabsTrigger value="providers" class="text-xs px-3">
                来源
                <Badge variant="secondary" class="ml-1.5 px-1.5 py-0 text-[10px] font-normal tabular-nums">
                  {{ providerStats.length }}
                </Badge>
              </TabsTrigger>
              <TabsTrigger value="models" class="text-xs px-3">
                模型
                <Badge variant="secondary" class="ml-1.5 px-1.5 py-0 text-[10px] font-normal tabular-nums">
                  {{ modelStats.length }}
                </Badge>
              </TabsTrigger>
            </TabsList>

            <div v-if="activeTab === 'logs'" class="flex items-center gap-2">
              <Select v-model="statusFilter">
                <SelectTrigger class="h-7 w-24 text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent position="popper">
                  <SelectItem value="all">全部状态</SelectItem>
                  <SelectItem value="2xx">成功</SelectItem>
                  <SelectItem value="err">异常</SelectItem>
                </SelectContent>
              </Select>
            </div>
          </div>

          <TabsContent value="logs" class="m-0">
            <Table class="text-xs">
              <TableHeader class="bg-muted/30">
                <TableRow>
                  <TableHead class="px-4 h-9">时间</TableHead>
                  <TableHead class="h-9">应用</TableHead>
                  <TableHead class="h-9">来源</TableHead>
                  <TableHead class="h-9">模型</TableHead>
                  <TableHead class="text-right h-9">成本</TableHead>
                  <TableHead class="text-right h-9">新增输入</TableHead>
                  <TableHead class="text-right h-9">输出</TableHead>
                  <TableHead class="text-right h-9">缓存命中</TableHead>
                  <TableHead class="text-right h-9">速度</TableHead>
                  <TableHead class="px-4 text-right h-9">首字</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                <TableRow v-if="!paginatedLogs.data.length">
                  <TableCell colspan="10" class="py-12 text-center text-muted-foreground">
                    {{ loading ? "正在加载日志..." : "暂无请求记录" }}
                  </TableCell>
                </TableRow>
                <TableRow
                  v-for="row in paginatedLogs.data"
                  :key="row.requestId"
                  class="cursor-pointer"
                  @click="selectedRequestId = row.requestId"
                >
                  <TableCell class="px-4 font-mono text-muted-foreground tabular-nums">
                    {{ formatLogTime(row.createdAt) }}
                  </TableCell>
                  <TableCell>
                    <span class="inline-flex items-center gap-2 font-medium">
                      <AppBrandIcon :app="row.appType" :size="15" />
                      {{ getAppDisplayMeta(row.appType).label }}
                    </span>
                  </TableCell>
                  <TableCell class="text-muted-foreground">
                    {{ getUsageProviderLabel(row.providerName, row.providerId) }}
                  </TableCell>
                  <TableCell class="max-w-[240px] truncate font-mono">
                    {{ row.model }}
                  </TableCell>
                  <TableCell
                    class="text-right font-mono font-medium tabular-nums"
                    :class="isUnpricedUsage(row) ? 'text-amber-600 dark:text-amber-400' : ''"
                  >
                    {{ formatMoney(row.totalCostUsd, prefs, { minDecimals: 4, maxDecimals: 4 }) }}
                  </TableCell>
                  <TableCell class="text-right font-mono tabular-nums">
                    {{ formatTokensCompact(row.freshInputTokens) }}
                  </TableCell>
                  <TableCell class="text-right font-mono tabular-nums">
                    {{ formatTokensCompact(row.outputTokens) }}
                  </TableCell>
                  <TableCell class="text-right font-mono text-muted-foreground tabular-nums">
                    {{ row.cacheReadTokens > 0 ? formatTokensCompact(row.cacheReadTokens) : "—" }}
                  </TableCell>
                  <TableCell class="text-right font-mono text-muted-foreground tabular-nums">
                    {{ formatLogSpeed(row) }}
                  </TableCell>
                  <TableCell class="px-4 text-right font-mono text-muted-foreground tabular-nums">
                    {{ formatFirstToken(row) }}
                  </TableCell>
                </TableRow>
              </TableBody>
            </Table>

            <div
              v-if="paginatedLogs.total > 0"
              class="flex items-center justify-between border-t px-4 py-2.5 text-xs text-muted-foreground"
            >
              <div class="flex items-center gap-2">
                <span class="tabular-nums">共 {{ formatInt(paginatedLogs.total) }} 条</span>
                <Select
                  :model-value="String(pageSize)"
                  @update:model-value="(val) => { pageSize = Number(val) }"
                >
                  <SelectTrigger class="h-7 w-20 text-xs">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent position="popper">
                    <SelectItem value="20">20 / 页</SelectItem>
                    <SelectItem value="50">50 / 页</SelectItem>
                    <SelectItem value="100">100 / 页</SelectItem>
                  </SelectContent>
                </Select>
              </div>

              <div class="flex items-center gap-1.5">
                <Button
                  variant="outline"
                  size="icon"
                  class="size-7"
                  :disabled="page <= 0"
                  @click="page = Math.max(0, page - 1); void refreshAll()"
                >
                  <ChevronLeftIcon class="size-3.5" />
                </Button>
                <span class="px-2 font-mono tabular-nums">{{ page + 1 }} / {{ totalPages }}</span>
                <Button
                  variant="outline"
                  size="icon"
                  class="size-7"
                  :disabled="page + 1 >= totalPages"
                  @click="page = Math.min(totalPages - 1, page + 1); void refreshAll()"
                >
                  <ChevronRightIcon class="size-3.5" />
                </Button>
              </div>
            </div>
          </TabsContent>

          <TabsContent value="providers" class="m-0">
            <Table class="text-xs">
              <TableHeader class="bg-muted/30">
                <TableRow>
                  <TableHead class="px-4 h-9">应用</TableHead>
                  <TableHead class="h-9">来源</TableHead>
                  <TableHead class="text-right h-9">请求数</TableHead>
                  <TableHead class="text-right h-9">真实 Tokens</TableHead>
                  <TableHead class="text-right h-9">总成本</TableHead>
                  <TableHead class="text-right h-9">缓存命中率</TableHead>
                  <TableHead class="text-right h-9">速度</TableHead>
                  <TableHead class="px-4 text-right h-9">首字中位</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                <TableRow v-if="!providerStats.length">
                  <TableCell colspan="8" class="py-12 text-center text-muted-foreground">
                    暂无统计数据
                  </TableCell>
                </TableRow>
                <TableRow
                  v-for="row in providerStats"
                  :key="`${row.appType}:${row.providerId}:${row.providerName}`"
                  class="cursor-pointer"
                  @click="selectProviderRow(row)"
                >
                  <TableCell class="px-4">
                    <span class="inline-flex items-center gap-2 font-medium">
                      <AppBrandIcon :app="row.appType" :size="15" />
                      {{ getAppDisplayMeta(row.appType).label }}
                    </span>
                  </TableCell>
                  <TableCell class="text-muted-foreground">
                    {{ getUsageProviderLabel(row.providerName, row.providerId) }}
                  </TableCell>
                  <TableCell class="text-right font-mono tabular-nums">{{ formatInt(row.requestCount) }}</TableCell>
                  <TableCell class="text-right font-mono tabular-nums">{{ formatTokensCompact(row.totalTokens) }}</TableCell>
                  <TableCell class="text-right font-mono font-medium tabular-nums">{{ formatMoney(row.totalCost, prefs) }}</TableCell>
                  <TableCell class="text-right font-mono tabular-nums">{{ formatHitRatePercent(row.cacheReadTokens, row.cacheableInputTokens) }}</TableCell>
                  <TableCell class="text-right font-mono text-muted-foreground tabular-nums">{{ formatAggSpeed(row) }}</TableCell>
                  <TableCell class="px-4 text-right font-mono text-muted-foreground tabular-nums">{{ formatAggFirstToken(row) }}</TableCell>
                </TableRow>
              </TableBody>
            </Table>
          </TabsContent>

          <TabsContent value="models" class="m-0">
            <Table class="text-xs">
              <TableHeader class="bg-muted/30">
                <TableRow>
                  <TableHead class="px-4 h-9">模型</TableHead>
                  <TableHead class="text-right h-9">请求数</TableHead>
                  <TableHead class="text-right h-9">均次成本</TableHead>
                  <TableHead class="text-right h-9">真实 Tokens</TableHead>
                  <TableHead class="text-right h-9">总成本</TableHead>
                  <TableHead class="text-right h-9">缓存命中率</TableHead>
                  <TableHead class="text-right h-9">速度</TableHead>
                  <TableHead class="px-4 text-right h-9">首字中位</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                <TableRow v-if="!modelStats.length">
                  <TableCell colspan="8" class="py-12 text-center text-muted-foreground">
                    暂无模型统计
                  </TableCell>
                </TableRow>
                <TableRow
                  v-for="row in modelStats"
                  :key="row.model"
                  class="cursor-pointer"
                  @click="selectModel(row.model)"
                >
                  <TableCell class="px-4 font-mono font-medium">{{ row.model }}</TableCell>
                  <TableCell class="text-right font-mono tabular-nums">{{ formatInt(row.requestCount) }}</TableCell>
                  <TableCell class="text-right font-mono text-muted-foreground tabular-nums">{{ formatMoney(row.avgCostPerRequest, prefs, { minDecimals: 4, maxDecimals: 4 }) }}</TableCell>
                  <TableCell class="text-right font-mono tabular-nums">{{ formatTokensCompact(row.totalTokens) }}</TableCell>
                  <TableCell class="text-right font-mono font-medium tabular-nums">{{ formatMoney(row.totalCost, prefs) }}</TableCell>
                  <TableCell class="text-right font-mono tabular-nums">{{ formatHitRatePercent(row.cacheReadTokens, row.cacheableInputTokens) }}</TableCell>
                  <TableCell class="text-right font-mono text-muted-foreground tabular-nums">{{ formatAggSpeed(row) }}</TableCell>
                  <TableCell class="px-4 text-right font-mono text-muted-foreground tabular-nums">{{ formatAggFirstToken(row) }}</TableCell>
                </TableRow>
              </TableBody>
            </Table>
          </TabsContent>
        </Tabs>
      </Card>
    </div>

    <RequestDetailDialog
      :request-id="selectedRequestId"
      :prefs="prefs"
      @close="selectedRequestId = null"
    />

    <UsageSettingsDialog
      v-model:open="showSettings"
      :prefs="prefs"
      :syncing="syncing"
      :rebuilding-codex="rebuildingCodex"
      :synced-label="syncedLabel"
      @save-prefs="savePrefs"
      @sync-now="syncNow(false)"
      @rebuild-codex="rebuildCodex()"
      @pricing-updated="refreshAll()"
    />
  </div>
</template>
