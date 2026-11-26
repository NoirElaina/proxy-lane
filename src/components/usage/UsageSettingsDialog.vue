<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import {
  GlobeIcon,
  LoaderCircleIcon,
  PencilIcon,
  PlusIcon,
  RefreshCwIcon,
  SearchIcon,
  Trash2Icon,
} from "@lucide/vue";
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { REFRESH_INTERVAL_OPTIONS } from "@/composables/useUsage";
import {
  fetchModelsDevCatalog,
  flattenModelsDevCatalog,
  formatModelsDevPrice,
  getCommonModelKeys,
  toModelPricingEntries,
  type ModelsDevEntry,
} from "@/lib/modelsDev";
import { usageApi } from "@/lib/usageApi";
import { CURRENCY_DEFAULT_RATES, CURRENCY_META } from "@/lib/usageFormat";
import type {
  ModelPricing,
  ModelsDevSyncConfig,
  UsagePreferences,
} from "@/types/usage";

const props = defineProps<{
  open: boolean;
  prefs: UsagePreferences;
  syncing: boolean;
  rebuildingCodex: boolean;
  syncedLabel: string;
}>();

const emit = defineEmits<{
  "update:open": [open: boolean];
  savePrefs: [next: UsagePreferences];
  syncNow: [];
  rebuildCodex: [];
  pricingUpdated: [];
}>();

const tab = ref<"general" | "pricing">("general");
const localPrefs = reactive<UsagePreferences>({
  sessionAutoSyncEnabled: true,
  refreshIntervalMs: 60_000,
  currency: "USD",
  rateSource: "manual",
  rateFetchedAt: null,
  exchangeRates: {},
  autoExchangeRates: {},
});

const fetchingRates = ref(false);
const rateNotice = ref<string | null>(null);
const confirmRebuild = ref(false);

const pricingList = ref<ModelPricing[]>([]);
const pricingLoading = ref(false);
const pricingSearch = ref("");
const editingPricing = ref<ModelPricing | null>(null);
const editForm = reactive<ModelPricing>({
  modelId: "",
  displayName: "",
  inputCostPerMillion: "0",
  outputCostPerMillion: "0",
  cacheReadCostPerMillion: "0",
  cacheCreationCostPerMillion: "0",
});
const showEditModal = ref(false);
const modelsDevConfig = ref<ModelsDevSyncConfig>({
  autoSyncEnabled: true,
  includeCommonModels: true,
  selectedModelKeys: [],
  excludedCommonModelKeys: [],
  lastSyncAt: null,
  lastSyncError: null,
});
const syncingModelsDev = ref(false);
const modelsDevStatus = ref<string | null>(null);
const showModelsDevPicker = ref(false);
const catalogLoading = ref(false);
const catalogEntries = ref<ModelsDevEntry[]>([]);
const catalogSearch = ref("");

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) return;
    Object.assign(localPrefs, {
      ...props.prefs,
      exchangeRates: { ...props.prefs.exchangeRates },
      autoExchangeRates: { ...props.prefs.autoExchangeRates },
    });
    rateNotice.value = null;
    modelsDevStatus.value = null;
    void loadPricingData();
  },
  { immediate: true },
);

async function loadPricingData() {
  pricingLoading.value = true;
  try {
    const [prices, cfgState] = await Promise.all([
      usageApi.getModelPricing(),
      usageApi.getModelsDevSyncConfig(),
    ]);
    pricingList.value = prices;
    modelsDevConfig.value = cfgState.config;
  } finally {
    pricingLoading.value = false;
  }
}

const filteredPricing = computed(() => {
  const needle = pricingSearch.value.trim().toLowerCase();
  if (!needle) return pricingList.value;
  return pricingList.value.filter(
    (row) =>
      row.modelId.toLowerCase().includes(needle) ||
      row.displayName.toLowerCase().includes(needle),
  );
});

const filteredCatalog = computed(() => {
  const needle = catalogSearch.value.trim().toLowerCase();
  const list = needle
    ? catalogEntries.value.filter(
        (e) =>
          e.normalizedId.toLowerCase().includes(needle) ||
          e.modelName.toLowerCase().includes(needle) ||
          e.providerName.toLowerCase().includes(needle),
      )
    : catalogEntries.value;
  return list.slice(0, 80);
});

function persistPrefs() {
  emit("savePrefs", {
    ...localPrefs,
    exchangeRates: { ...localPrefs.exchangeRates },
    autoExchangeRates: { ...localPrefs.autoExchangeRates },
  });
}

const activeCurrencyRate = computed(() => {
  const code = localPrefs.currency.toUpperCase();
  if (code === "USD") return 1;
  const map =
    localPrefs.rateSource === "auto"
      ? localPrefs.autoExchangeRates
      : localPrefs.exchangeRates;
  return map[code] ?? CURRENCY_DEFAULT_RATES[code] ?? 1;
});

function onManualRateChange(val: string | number) {
  const parsed = Number.parseFloat(String(val));
  const code = localPrefs.currency.toUpperCase();
  if (Number.isFinite(parsed) && parsed > 0 && code !== "USD") {
    localPrefs.rateSource = "manual";
    localPrefs.exchangeRates = { ...localPrefs.exchangeRates, [code]: parsed };
    persistPrefs();
  }
}

async function handleFetchRates() {
  fetchingRates.value = true;
  rateNotice.value = null;
  try {
    const res = await usageApi.fetchExchangeRates();
    localPrefs.autoExchangeRates = { ...res.rates };
    localPrefs.rateFetchedAt = res.fetchedAt;
    localPrefs.rateSource = "auto";
    persistPrefs();
    rateNotice.value = res.source;
  } catch (err) {
    rateNotice.value = err instanceof Error ? err.message : String(err);
  } finally {
    fetchingRates.value = false;
  }
}

function openCreatePricing() {
  editingPricing.value = null;
  Object.assign(editForm, {
    modelId: "",
    displayName: "",
    inputCostPerMillion: "0",
    outputCostPerMillion: "0",
    cacheReadCostPerMillion: "0",
    cacheCreationCostPerMillion: "0",
  });
  showEditModal.value = true;
}

function openEditPricing(row: ModelPricing) {
  editingPricing.value = row;
  Object.assign(editForm, row);
  showEditModal.value = true;
}

async function savePricingForm() {
  const id = editForm.modelId.trim();
  if (!id) return;
  await usageApi.updateModelPricing(
    id,
    editForm.displayName.trim() || id,
    editForm.inputCostPerMillion.trim() || "0",
    editForm.outputCostPerMillion.trim() || "0",
    editForm.cacheReadCostPerMillion.trim() || "0",
    editForm.cacheCreationCostPerMillion.trim() || "0",
  );
  showEditModal.value = false;
  await loadPricingData();
  emit("pricingUpdated");
}

async function handleDeletePricing(modelId: string) {
  await usageApi.deleteModelPricing(modelId);
  await loadPricingData();
  emit("pricingUpdated");
}

async function handleSyncCommonFromModelsDev() {
  syncingModelsDev.value = true;
  modelsDevStatus.value = null;
  try {
    const catalog = await fetchModelsDevCatalog();
    const flat = flattenModelsDevCatalog(catalog);
    const commonKeys = getCommonModelKeys(flat);
    const chosen = flat.filter((e) => commonKeys.has(e.key));
    const entries = toModelPricingEntries(chosen);
    const count = await usageApi.updateModelPricingBatch(entries);
    await usageApi.recordModelsDevSyncResult(Date.now(), null);
    await loadPricingData();
    emit("pricingUpdated");
    modelsDevStatus.value = `已同步 ${count} 个常用模型`;
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    modelsDevStatus.value = `同步失败：${msg}`;
    await usageApi.recordModelsDevSyncResult(null, msg).catch(() => {});
  } finally {
    syncingModelsDev.value = false;
  }
}

async function openCatalogPicker() {
  showModelsDevPicker.value = true;
  if (catalogEntries.value.length > 0) return;
  catalogLoading.value = true;
  try {
    const catalog = await fetchModelsDevCatalog();
    catalogEntries.value = flattenModelsDevCatalog(catalog);
  } finally {
    catalogLoading.value = false;
  }
}

async function importSingleModelsDevEntry(entry: ModelsDevEntry) {
  await usageApi.updateModelPricing(
    entry.normalizedId,
    entry.modelName,
    formatModelsDevPrice(entry.input),
    formatModelsDevPrice(entry.output),
    formatModelsDevPrice(entry.cacheRead),
    formatModelsDevPrice(entry.cacheWrite),
  );
  await loadPricingData();
  emit("pricingUpdated");
  modelsDevStatus.value = `已导入 ${entry.normalizedId}`;
}

async function toggleModelsDevAutoSync(val: boolean) {
  modelsDevConfig.value = {
    ...modelsDevConfig.value,
    autoSyncEnabled: val,
  };
  await usageApi.saveModelsDevSyncConfig(modelsDevConfig.value);
}
</script>

<template>
  <Dialog :open="open" @update:open="(val) => emit('update:open', val)">
    <DialogContent class="flex h-[82vh] flex-col gap-0 overflow-hidden p-0 sm:max-w-3xl">
      <DialogHeader class="flex flex-row items-center justify-between border-b px-6 py-4 space-y-0">
        <DialogTitle class="text-base">用量设置</DialogTitle>
        <Tabs v-model="tab" class="mr-6">
          <TabsList>
            <TabsTrigger value="general" class="text-xs px-3">常规</TabsTrigger>
            <TabsTrigger value="pricing" class="text-xs px-3">
              模型定价 ({{ pricingList.length }})
            </TabsTrigger>
          </TabsList>
        </Tabs>
      </DialogHeader>

      <ScrollArea v-if="tab === 'general'" class="min-h-0 flex-1">
        <div class="space-y-4 p-6 text-xs">
          <section class="rounded-lg border divide-y">
            <div class="flex items-center justify-between gap-4 px-4 py-3">
              <div class="flex items-center gap-3">
                <Label class="text-xs font-medium">后台自动同步会话</Label>
                <span class="text-[11px] text-muted-foreground">{{ syncedLabel }}</span>
              </div>
              <div class="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  class="h-7 gap-1.5 text-xs"
                  :disabled="syncing"
                  @click="emit('syncNow')"
                >
                  <RefreshCwIcon class="size-3" :class="{ 'animate-spin': syncing }" />
                  立即同步
                </Button>
                <Switch
                  :model-value="localPrefs.sessionAutoSyncEnabled"
                  @update:model-value="(val) => { localPrefs.sessionAutoSyncEnabled = val; persistPrefs(); }"
                />
              </div>
            </div>

            <div class="flex items-center justify-between gap-4 px-4 py-3">
              <Label class="text-xs font-medium">界面刷新间隔</Label>
              <Select
                :model-value="String(localPrefs.refreshIntervalMs)"
                @update:model-value="(val) => { localPrefs.refreshIntervalMs = Number(val); persistPrefs(); }"
              >
                <SelectTrigger class="h-8 w-28 text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent position="popper">
                  <SelectItem
                    v-for="opt in REFRESH_INTERVAL_OPTIONS"
                    :key="opt.value"
                    :value="String(opt.value)"
                  >
                    {{ opt.label }}
                  </SelectItem>
                </SelectContent>
              </Select>
            </div>
          </section>

          <section class="rounded-lg border divide-y">
            <div class="flex items-center justify-between gap-4 px-4 py-3">
              <Label class="text-xs font-medium">显示币种</Label>
              <Select
                :model-value="localPrefs.currency"
                @update:model-value="(val) => { localPrefs.currency = String(val); persistPrefs(); }"
              >
                <SelectTrigger class="h-8 w-40 text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent position="popper">
                  <SelectItem
                    v-for="(meta, code) in CURRENCY_META"
                    :key="code"
                    :value="code"
                  >
                    {{ meta.label }}
                  </SelectItem>
                </SelectContent>
              </Select>
            </div>

            <div
              v-if="localPrefs.currency !== 'USD'"
              class="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
            >
              <div class="flex items-center gap-2">
                <span class="text-muted-foreground">1 USD =</span>
                <Input
                  type="number"
                  step="0.0001"
                  min="0.0001"
                  class="h-8 w-28 font-mono text-xs"
                  :model-value="activeCurrencyRate"
                  @update:model-value="onManualRateChange"
                />
                <span class="font-mono text-muted-foreground">{{ localPrefs.currency }}</span>
              </div>
              <div class="flex items-center gap-2">
                <span v-if="rateNotice" class="text-[11px] text-muted-foreground">{{ rateNotice }}</span>
                <Button
                  variant="outline"
                  size="sm"
                  class="h-8 gap-1.5 text-xs"
                  :disabled="fetchingRates"
                  @click="handleFetchRates"
                >
                  <LoaderCircleIcon v-if="fetchingRates" class="size-3.5 animate-spin" />
                  <GlobeIcon v-else class="size-3.5" />
                  获取最新汇率
                </Button>
              </div>
            </div>
          </section>

          <section class="rounded-lg border px-4 py-3 flex items-center justify-between gap-4">
            <Label class="text-xs font-medium">重建 Codex 会话用量</Label>
            <Button
              variant="outline"
              size="sm"
              class="h-8 text-xs"
              :disabled="rebuildingCodex"
              @click="confirmRebuild = true"
            >
              <LoaderCircleIcon v-if="rebuildingCodex" class="mr-1.5 size-3.5 animate-spin" />
              全量重建
            </Button>
          </section>
        </div>
      </ScrollArea>

      <div v-else class="flex min-h-0 flex-1 flex-col">
        <div class="flex flex-wrap items-center justify-between gap-2 border-b bg-muted/20 px-6 py-3">
          <div class="relative min-w-[200px] flex-1">
            <SearchIcon class="pointer-events-none absolute left-2.5 top-2.5 size-3.5 text-muted-foreground" />
            <Input
              v-model="pricingSearch"
              class="h-8 pl-8 text-xs"
              placeholder="搜索模型 ID 或名称"
            />
          </div>
          <div class="flex items-center gap-2">
            <div class="flex items-center gap-1.5 pr-2 text-xs">
              <span class="text-muted-foreground">每日自动更新</span>
              <Switch
                :model-value="modelsDevConfig.autoSyncEnabled"
                @update:model-value="toggleModelsDevAutoSync"
              />
            </div>
            <Button
              variant="outline"
              size="sm"
              class="h-8 gap-1 text-xs"
              :disabled="syncingModelsDev"
              @click="handleSyncCommonFromModelsDev"
            >
              <LoaderCircleIcon v-if="syncingModelsDev" class="size-3.5 animate-spin" />
              <GlobeIcon v-else class="size-3.5" />
              同步常用
            </Button>
            <Button
              variant="outline"
              size="sm"
              class="h-8 text-xs"
              @click="openCatalogPicker"
            >
              从目录导入
            </Button>
            <Button size="sm" class="h-8 gap-1 text-xs" @click="openCreatePricing">
              <PlusIcon class="size-3.5" />
              新增
            </Button>
          </div>
        </div>

        <div v-if="modelsDevStatus" class="border-b bg-muted/30 px-6 py-1.5 text-[11px] text-muted-foreground">
          {{ modelsDevStatus }}
        </div>

        <ScrollArea class="min-h-0 flex-1">
          <div v-if="pricingLoading" class="flex h-40 items-center justify-center text-xs text-muted-foreground">
            加载中...
          </div>
          <Table v-else class="text-xs">
            <TableHeader class="sticky top-0 bg-muted/80 backdrop-blur-xs">
              <TableRow>
                <TableHead class="px-4 h-9">模型</TableHead>
                <TableHead class="text-right h-9">输入 ($/M)</TableHead>
                <TableHead class="text-right h-9">输出 ($/M)</TableHead>
                <TableHead class="text-right h-9">缓存读 ($/M)</TableHead>
                <TableHead class="text-right h-9">缓存写 ($/M)</TableHead>
                <TableHead class="px-4 text-right h-9">操作</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              <TableRow v-for="row in filteredPricing" :key="row.modelId">
                <TableCell class="px-4 py-2">
                  <div class="font-mono font-medium">{{ row.modelId }}</div>
                  <div class="text-[11px] text-muted-foreground">{{ row.displayName }}</div>
                </TableCell>
                <TableCell class="text-right font-mono tabular-nums">${{ row.inputCostPerMillion }}</TableCell>
                <TableCell class="text-right font-mono tabular-nums">${{ row.outputCostPerMillion }}</TableCell>
                <TableCell class="text-right font-mono tabular-nums">${{ row.cacheReadCostPerMillion }}</TableCell>
                <TableCell class="text-right font-mono tabular-nums">${{ row.cacheCreationCostPerMillion }}</TableCell>
                <TableCell class="px-4 text-right">
                  <div class="inline-flex items-center gap-1">
                    <Button variant="ghost" size="icon" class="size-7" @click="openEditPricing(row)">
                      <PencilIcon class="size-3.5" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      class="size-7 text-destructive hover:text-destructive"
                      @click="handleDeletePricing(row.modelId)"
                    >
                      <Trash2Icon class="size-3.5" />
                    </Button>
                  </div>
                </TableCell>
              </TableRow>
            </TableBody>
          </Table>
        </ScrollArea>
      </div>

      <DialogFooter class="border-t bg-muted/30 px-6 py-3">
        <DialogClose as-child>
          <Button variant="outline" size="sm" class="h-8 text-xs">完成</Button>
        </DialogClose>
      </DialogFooter>
    </DialogContent>
  </Dialog>

  <Dialog v-model:open="showEditModal">
    <DialogContent class="sm:max-w-md">
      <DialogHeader>
        <DialogTitle class="text-sm">{{ editingPricing ? "编辑模型定价" : "新增模型定价" }}</DialogTitle>
      </DialogHeader>
      <form class="space-y-3 text-xs" @submit.prevent="savePricingForm">
        <div class="space-y-1">
          <Label class="text-xs">模型 ID</Label>
          <Input v-model="editForm.modelId" :disabled="Boolean(editingPricing)" class="h-8 font-mono text-xs" />
        </div>
        <div class="space-y-1">
          <Label class="text-xs">显示名称</Label>
          <Input v-model="editForm.displayName" class="h-8 text-xs" />
        </div>
        <div class="grid grid-cols-2 gap-3">
          <div class="space-y-1">
            <Label class="text-xs">输入单价 ($/M)</Label>
            <Input v-model="editForm.inputCostPerMillion" class="h-8 font-mono text-xs" />
          </div>
          <div class="space-y-1">
            <Label class="text-xs">输出单价 ($/M)</Label>
            <Input v-model="editForm.outputCostPerMillion" class="h-8 font-mono text-xs" />
          </div>
          <div class="space-y-1">
            <Label class="text-xs">缓存命中 ($/M)</Label>
            <Input v-model="editForm.cacheReadCostPerMillion" class="h-8 font-mono text-xs" />
          </div>
          <div class="space-y-1">
            <Label class="text-xs">缓存写入 ($/M)</Label>
            <Input v-model="editForm.cacheCreationCostPerMillion" class="h-8 font-mono text-xs" />
          </div>
        </div>
        <DialogFooter class="pt-2">
          <DialogClose as-child>
            <Button type="button" variant="outline" size="sm" class="h-8 text-xs">取消</Button>
          </DialogClose>
          <Button type="submit" size="sm" class="h-8 text-xs">保存</Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>

  <Dialog v-model:open="showModelsDevPicker">
    <DialogContent class="flex h-[75vh] flex-col gap-0 overflow-hidden p-0 sm:max-w-2xl">
      <DialogHeader class="border-b px-5 py-3.5">
        <DialogTitle class="text-sm">从 models.dev 导入模型定价</DialogTitle>
      </DialogHeader>
      <div class="border-b px-5 py-2.5">
        <Input v-model="catalogSearch" class="h-8 text-xs" placeholder="搜索模型 ID、名称或厂商" />
      </div>
      <ScrollArea class="min-h-0 flex-1">
        <div v-if="catalogLoading" class="flex h-40 items-center justify-center text-xs text-muted-foreground">
          正在拉取 models.dev 目录...
        </div>
        <div v-else class="divide-y">
          <div
            v-for="entry in filteredCatalog"
            :key="entry.key"
            class="flex items-center justify-between gap-3 px-5 py-2.5 text-xs hover:bg-muted/30"
          >
            <div class="min-w-0">
              <div class="truncate font-mono font-medium">{{ entry.normalizedId }}</div>
              <div class="text-[11px] text-muted-foreground">{{ entry.providerName }} · {{ entry.modelName }}</div>
            </div>
            <div class="flex shrink-0 items-center gap-3">
              <span class="font-mono text-[11px] text-muted-foreground tabular-nums">
                ${{ formatModelsDevPrice(entry.input) }} / ${{ formatModelsDevPrice(entry.output) }}
              </span>
              <Button variant="outline" size="sm" class="h-7 text-xs" @click="importSingleModelsDevEntry(entry)">
                导入
              </Button>
            </div>
          </div>
        </div>
      </ScrollArea>
    </DialogContent>
  </Dialog>

  <AlertDialog :open="confirmRebuild" @update:open="(val) => { confirmRebuild = val }">
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>确认重建 Codex 用量</AlertDialogTitle>
        <AlertDialogDescription>
          将备份当前数据库后清除 Codex 会话明细并重新扫描 `~/.codex`。
        </AlertDialogDescription>
      </AlertDialogHeader>
      <AlertDialogFooter>
        <Button variant="outline" size="sm" class="h-8 text-xs" @click="confirmRebuild = false">取消</Button>
        <Button
          variant="destructive"
          size="sm"
          class="h-8 text-xs"
          @click="confirmRebuild = false; emit('rebuildCodex')"
        >
          确认重建
        </Button>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
