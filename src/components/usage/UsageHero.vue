<script setup lang="ts">
import { computed, ref } from "vue";
import { ChevronDownIcon } from "@lucide/vue";
import { Card } from "@/components/ui/card";
import {
  formatHitRatePercent,
  formatInt,
  formatMoney,
  formatTokensCompact,
} from "@/lib/usageFormat";
import type { UsagePreferences, UsageSummary } from "@/types/usage";

const props = defineProps<{
  summary: UsageSummary | null;
  prefs: UsagePreferences;
  activeMetric: "cost" | "requests" | "tokens";
}>();

const emit = defineEmits<{
  "update:activeMetric": [metric: "cost" | "requests" | "tokens"];
}>();

const showBreakdown = ref(false);

const costDisplay = computed(() =>
  formatMoney(props.summary?.totalCost ?? "0", props.prefs),
);
const requestCountDisplay = computed(() =>
  formatInt(props.summary?.totalRequests ?? 0),
);
const realTokensDisplay = computed(() =>
  formatTokensCompact(props.summary?.realTotalTokens ?? 0),
);
const hitRateDisplay = computed(() => {
  if (!props.summary) return "—";
  const hit = props.summary.totalCacheReadTokens;
  const denom =
    props.summary.totalInputTokens +
    props.summary.totalCacheCreationTokens +
    props.summary.totalCacheReadTokens;
  return formatHitRatePercent(hit, denom);
});

const breakdownItems = computed(() => [
  { label: "新增输入", value: formatInt(props.summary?.totalInputTokens ?? 0) },
  { label: "输出", value: formatInt(props.summary?.totalOutputTokens ?? 0) },
  {
    label: "缓存写入",
    value: formatInt(props.summary?.totalCacheCreationTokens ?? 0),
  },
  {
    label: "缓存命中",
    value: formatInt(props.summary?.totalCacheReadTokens ?? 0),
  },
]);
</script>

<template>
  <Card class="gap-0 py-0 overflow-hidden">
    <div class="grid grid-cols-2 md:grid-cols-4 divide-y md:divide-y-0 md:divide-x">
      <button
        type="button"
        class="relative flex flex-col items-start px-5 py-4 text-left transition-colors hover:bg-muted/30"
        @click="emit('update:activeMetric', 'cost')"
      >
        <span class="text-xs font-medium text-muted-foreground">总成本</span>
        <span class="mt-1.5 text-2xl font-semibold tracking-tight tabular-nums">
          {{ costDisplay }}
        </span>
        <span
          v-if="activeMetric === 'cost'"
          class="absolute inset-x-4 bottom-0 h-0.5 rounded-full bg-foreground"
        />
      </button>

      <button
        type="button"
        class="relative flex flex-col items-start px-5 py-4 text-left transition-colors hover:bg-muted/30"
        @click="emit('update:activeMetric', 'requests')"
      >
        <span class="text-xs font-medium text-muted-foreground">总请求数</span>
        <span class="mt-1.5 text-2xl font-semibold tracking-tight tabular-nums">
          {{ requestCountDisplay }}
        </span>
        <span
          v-if="activeMetric === 'requests'"
          class="absolute inset-x-4 bottom-0 h-0.5 rounded-full bg-foreground"
        />
      </button>

      <div class="relative flex flex-col items-start px-5 py-4">
        <button
          type="button"
          class="flex w-full flex-col items-start text-left"
          @click="emit('update:activeMetric', 'tokens')"
        >
          <span class="text-xs font-medium text-muted-foreground">
            真实消耗 Tokens
          </span>
          <span class="mt-1.5 text-2xl font-semibold tracking-tight tabular-nums">
            {{ realTokensDisplay }}
          </span>
        </button>

        <button
          type="button"
          class="mt-1 inline-flex items-center gap-1 rounded-full border bg-background px-2 py-0.5 text-[11px] text-muted-foreground transition-colors hover:text-foreground"
          @click.stop="showBreakdown = !showBreakdown"
        >
          <span>明细</span>
          <ChevronDownIcon
            class="size-3 transition-transform"
            :class="{ 'rotate-180': showBreakdown }"
          />
        </button>

        <span
          v-if="activeMetric === 'tokens'"
          class="absolute inset-x-4 bottom-0 h-0.5 rounded-full bg-foreground"
        />
      </div>

      <div class="flex flex-col items-start px-5 py-4">
        <span class="text-xs font-medium text-muted-foreground">缓存命中率</span>
        <span class="mt-1.5 text-2xl font-semibold tracking-tight tabular-nums">
          {{ hitRateDisplay }}
        </span>
      </div>
    </div>

    <div
      v-if="showBreakdown"
      class="grid grid-cols-2 gap-3 border-t bg-muted/20 px-5 py-3 sm:grid-cols-4"
    >
      <div
        v-for="item in breakdownItems"
        :key="item.label"
        class="flex items-center justify-between text-xs"
      >
        <span class="text-muted-foreground">{{ item.label }}</span>
        <span class="font-mono font-medium tabular-nums">{{ item.value }}</span>
      </div>
    </div>
  </Card>
</template>
