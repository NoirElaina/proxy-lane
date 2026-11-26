<script setup lang="ts">
import { computed, useId } from "vue";
import { APP_SVG_MAP } from "@/lib/appIcons";
import type { AppType } from "@/types/usage";

const props = withDefaults(
  defineProps<{
    app: string;
    size?: number;
  }>(),
  {
    size: 16,
  },
);

const uid = useId();

const svgMarkup = computed(() => {
  const key = (props.app === "claude-desktop" ? "claude" : props.app) as AppType;
  const raw =
    APP_SVG_MAP[key] ??
    '<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="12" r="8"/></svg>';
  return raw
    .replace(/\bid="([^"]+)"/g, (_, id) => `id="${uid}-${id}"`)
    .replace(/url\(#([^)]+)\)/g, (_, id) => `url(#${uid}-${id})`);
});
</script>

<template>
  <span
    aria-hidden="true"
    class="inline-flex shrink-0 items-center justify-center [&>svg]:size-full"
    :style="{ width: `${size}px`, height: `${size}px` }"
    v-html="svgMarkup"
  />
</template>
