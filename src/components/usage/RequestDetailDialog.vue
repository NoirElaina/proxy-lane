<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { CheckIcon, CopyIcon } from "@lucide/vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { getAppDisplayMeta, getUsageProviderLabel } from "@/lib/appDisplay";
import { usageApi } from "@/lib/usageApi";
import {
  formatFirstToken,
  formatInt,
  formatLatencyMs,
  formatLogSpeed,
  formatMoneyExact,
} from "@/lib/usageFormat";
import { isUnpricedUsage, type RequestLog, type UsagePreferences } from "@/types/usage";

const props = defineProps<{
  requestId: string | null;
  prefs: UsagePreferences;
}>();

const emit = defineEmits<{
  close: [];
}>();

const detail = ref<RequestLog | null>(null);
const loading = ref(false);
const copiedKey = ref<string | null>(null);

watch(
  () => props.requestId,
  async (id) => {
    detail.value = null;
    if (!id) return;
    loading.value = true;
    try {
      detail.value = await usageApi.getRequestDetail(id);
    } finally {
      loading.value = false;
    }
  },
  { immediate: true },
);

const appMeta = computed(() =>
  detail.value ? getAppDisplayMeta(detail.value.appType) : null,
);

const unpriced = computed(() =>
  detail.value ? isUnpricedUsage(detail.value) : false,
);

async function copyField(key: string, value: string) {
  try {
    await navigator.clipboard.writeText(value);
    copiedKey.value = key;
    window.setTimeout(() => {
      if (copiedKey.value === key) copiedKey.value = null;
    }, 1500);
  } catch {
    // ignore clipboard error
  }
}

function formatTime(unixSec: number): string {
  return new Date(unixSec * 1000).toLocaleString("zh-CN", {
    hour12: false,
  });
}
</script>

<template>
  <Dialog :open="Boolean(requestId)" @update:open="(open) => !open && emit('close')">
    <DialogContent class="flex max-h-[85vh] flex-col gap-0 overflow-hidden p-0 sm:max-w-xl">
      <DialogHeader class="border-b px-6 py-4">
        <DialogTitle class="flex items-center gap-2 text-base">
          <span>请求详情</span>
          <Badge v-if="appMeta" variant="secondary" class="text-[11px] font-medium">
            {{ appMeta.label }}
          </Badge>
          <Badge
            v-if="detail && (detail.statusCode < 200 || detail.statusCode >= 300)"
            variant="destructive"
            class="font-mono text-[11px]"
          >
            {{ detail.statusCode }}
          </Badge>
        </DialogTitle>
      </DialogHeader>

      <ScrollArea class="min-h-0 flex-1">
        <div v-if="loading" class="flex h-48 items-center justify-center text-xs text-muted-foreground">
          加载中...
        </div>
        <div v-else-if="!detail" class="flex h-48 items-center justify-center text-xs text-muted-foreground">
          未找到该请求记录
        </div>
        <div v-else class="space-y-4 p-6 text-xs">
          <div
            v-if="detail.errorMessage"
            class="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-destructive break-words"
          >
            {{ detail.errorMessage }}
          </div>

          <div
            v-else-if="unpriced"
            class="rounded-md border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-amber-700 dark:text-amber-300"
          >
            该模型暂无匹配单价，费用按 $0 计。可在「模型定价」中补充或从 models.dev 同步。
          </div>

          <section class="rounded-lg border divide-y">
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">模型</span>
              <span class="font-mono font-medium">{{ detail.model }}</span>
            </div>
            <div
              v-if="detail.requestModel && detail.requestModel !== detail.model"
              class="flex items-center justify-between gap-4 px-3.5 py-2.5"
            >
              <span class="text-muted-foreground">请求模型</span>
              <span class="font-mono">{{ detail.requestModel }}</span>
            </div>
            <div
              v-if="detail.pricingModel && detail.pricingModel !== detail.model"
              class="flex items-center justify-between gap-4 px-3.5 py-2.5"
            >
              <span class="text-muted-foreground">计价模型</span>
              <span class="font-mono">{{ detail.pricingModel }}</span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">来源 / 供应商</span>
              <span>{{ getUsageProviderLabel(detail.providerName, detail.providerId) }}</span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">时间</span>
              <span class="tabular-nums">{{ formatTime(detail.createdAt) }}</span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">请求 ID</span>
              <div class="flex min-w-0 items-center gap-1.5">
                <span class="truncate font-mono text-[11px] max-w-[260px]" :title="detail.requestId">
                  {{ detail.requestId }}
                </span>
                <Button
                  variant="ghost"
                  size="icon"
                  class="size-6 shrink-0"
                  @click="copyField('id', detail.requestId)"
                >
                  <CheckIcon v-if="copiedKey === 'id'" class="size-3 text-emerald-500" />
                  <CopyIcon v-else class="size-3" />
                </Button>
              </div>
            </div>
          </section>

          <section class="rounded-lg border divide-y">
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">新增输入</span>
              <span class="font-mono tabular-nums">
                {{ formatInt(detail.freshInputTokens) }}
                <span class="ml-2 text-muted-foreground">{{ formatMoneyExact(detail.inputCostUsd, prefs) }}</span>
              </span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">输出</span>
              <span class="font-mono tabular-nums">
                {{ formatInt(detail.outputTokens) }}
                <span class="ml-2 text-muted-foreground">{{ formatMoneyExact(detail.outputCostUsd, prefs) }}</span>
              </span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">缓存写入</span>
              <span class="font-mono tabular-nums">
                {{ formatInt(detail.cacheCreationTokens) }}
                <span class="ml-2 text-muted-foreground">{{ formatMoneyExact(detail.cacheCreationCostUsd, prefs) }}</span>
              </span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">缓存命中</span>
              <span class="font-mono tabular-nums">
                {{ formatInt(detail.cacheReadTokens) }}
                <span class="ml-2 text-muted-foreground">{{ formatMoneyExact(detail.cacheReadCostUsd, prefs) }}</span>
              </span>
            </div>
            <div class="flex items-center justify-between gap-4 bg-muted/20 px-3.5 py-2.5 font-semibold">
              <span>合计费用</span>
              <span class="font-mono tabular-nums">{{ formatMoneyExact(detail.totalCostUsd, prefs) }}</span>
            </div>
          </section>

          <section class="rounded-lg border divide-y">
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">生成速度</span>
              <span class="font-mono tabular-nums">{{ formatLogSpeed(detail) }}</span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">首字延迟</span>
              <span class="font-mono tabular-nums">{{ formatFirstToken(detail) }}</span>
            </div>
            <div class="flex items-center justify-between gap-4 px-3.5 py-2.5">
              <span class="text-muted-foreground">总耗时</span>
              <span class="font-mono tabular-nums">{{ formatLatencyMs(detail.latencyMs) }}</span>
            </div>
          </section>
        </div>
      </ScrollArea>

      <DialogFooter class="border-t bg-muted/30 px-6 py-3">
        <DialogClose as-child>
          <Button variant="outline" size="sm" class="h-8 text-xs">关闭</Button>
        </DialogClose>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
