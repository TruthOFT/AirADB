<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  DialogContent,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from "reka-ui";
import {
  Image,
  Moon,
  Palette,
  Smartphone,
  Sun,
  Wallpaper,
  X,
} from "lucide-vue-next";
import { adbApi, themeApi } from "@/api";
import Button from "@/components/ui/Button.vue";
import Input from "@/components/ui/Input.vue";
import { toast } from "@/composables/useToast";
import {
  SEED_PRESETS,
  STYLE_VARIANTS,
  type ThemeStyleVariant,
  buildShadcnMonetTokens,
  extractSeedFromBytes,
  extractSeedFromImageBlob,
  normalizeSeed,
} from "@/theme/dynamicColor";

const props = defineProps<{
  modelValue: boolean;
  seedHex: string;
  styleVariant: ThemeStyleVariant;
  isDark: boolean;
  selectedSerial: string | null;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: boolean];
  "update:theme": [
    payload: { seedHex: string; styleVariant: ThemeStyleVariant; isDark: boolean },
  ];
}>();

const hexInput = ref(props.seedHex === "default" ? "#18181B" : props.seedHex);
const extracting = ref<string | null>(null);
const fileInputRef = ref<HTMLInputElement | null>(null);

watch(
  () => props.seedHex,
  (val) => {
    hexInput.value = val === "default" ? "#18181B" : val;
  },
);

function selectSeed(hex: string) {
  const norm = normalizeSeed(hex);
  if (norm !== "default") hexInput.value = norm;
  emit("update:theme", {
    seedHex: norm,
    styleVariant: props.styleVariant,
    isDark: props.isDark,
  });
}

function selectStyle(style: ThemeStyleVariant) {
  emit("update:theme", {
    seedHex: props.seedHex,
    styleVariant: style,
    isDark: props.isDark,
  });
}

function toggleDarkMode() {
  emit("update:theme", {
    seedHex: props.seedHex,
    styleVariant: props.styleVariant,
    isDark: !props.isDark,
  });
}

async function extractFromWindowsWallpaper() {
  extracting.value = "win";
  try {
    const bytes = await themeApi.readWindowsWallpaper();
    const seed = await extractSeedFromBytes(bytes);
    selectSeed(seed);
    toast.success(`已从电脑桌面壁纸取色: ${seed}`);
  } catch (err) {
    toast.error(String(err));
  } finally {
    extracting.value = null;
  }
}

async function extractFromPhoneScreen() {
  if (!props.selectedSerial) {
    toast.warning("请先连接并选择一台在线手机");
    return;
  }
  extracting.value = "phone";
  try {
    const bytes = await adbApi.captureScreenBytes(props.selectedSerial);
    const seed = await extractSeedFromBytes(bytes);
    selectSeed(seed);
    toast.success(`已从手机当前屏幕取色: ${seed}`);
  } catch (err) {
    toast.error(String(err));
  } finally {
    extracting.value = null;
  }
}

function openFilePicker() {
  fileInputRef.value?.click();
}

async function onPickImageFile(ev: Event) {
  const input = ev.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  extracting.value = "file";
  try {
    const seed = await extractSeedFromImageBlob(file);
    selectSeed(seed);
    toast.success(`已从图片「${file.name}」提取主题色: ${seed}`);
  } catch (err) {
    toast.error(String(err));
  } finally {
    extracting.value = null;
    input.value = "";
  }
}

const previewTokens = computed(() => {
  const t = buildShadcnMonetTokens(
    props.seedHex,
    props.isDark,
    props.styleVariant,
  );
  return [
    { label: "Primary", color: t["--primary"] },
    { label: "Accent", color: t["--accent"] },
    { label: "Secondary", color: t["--secondary"] },
    { label: "Background", color: t["--background"] },
    { label: "Card", color: t["--card"] },
    { label: "Muted", color: t["--muted"] },
  ];
});
</script>

<template>
  <DialogRoot
    :open="modelValue"
    @update:open="(v) => emit('update:modelValue', v)"
  >
    <DialogPortal>
      <DialogOverlay
        class="animate-overlay fixed inset-0 z-50 bg-black/45 backdrop-blur-[2px]"
      />
      <DialogContent
        class="animate-dialog fixed left-1/2 top-1/2 z-50 w-[490px] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-card p-5 text-card-foreground shadow-2xl focus:outline-none"
      >
        <div class="mb-4 flex items-center justify-between">
          <DialogTitle class="flex items-center gap-2 text-sm font-semibold">
            <Palette class="size-4 text-primary" />
            <span>主题与动态取色 (Material You)</span>
          </DialogTitle>

          <div class="flex items-center gap-1.5">
            <Button variant="outline" size="sm" @click="toggleDarkMode">
              <Sun v-if="isDark" class="size-3.5" />
              <Moon v-else class="size-3.5" />
              {{ isDark ? "浅色模式" : "暗色模式" }}
            </Button>
            <Button
              variant="ghost"
              size="icon"
              @click="emit('update:modelValue', false)"
            >
              <X class="size-4" />
            </Button>
          </div>
        </div>

        <div class="flex flex-col gap-4">
          <!-- 预设种子色 -->
          <div>
            <div class="mb-2 text-xs font-medium text-muted-foreground">
              预设配色（支持原生黑白或莫奈取色）
            </div>
            <div class="flex flex-wrap gap-1.5">
              <button
                v-for="preset in SEED_PRESETS"
                :key="preset.hex"
                type="button"
                :class="[
                  'inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium transition-all duration-150 cursor-pointer active:scale-[0.97]',
                  seedHex === preset.hex
                    ? 'border-primary bg-primary text-primary-foreground shadow-xs'
                    : 'border-border bg-secondary/60 text-foreground hover:bg-accent',
                ]"
                @click="selectSeed(preset.hex)"
              >
                <span
                  class="size-2.5 rounded-full border border-black/15 dark:border-white/20"
                  :style="{
                    backgroundColor:
                      preset.hex === 'default' ? '#18181b' : preset.hex,
                  }"
                />
                <span>{{ preset.name }}</span>
              </button>
            </div>
          </div>

          <!-- 自由取色 -->
          <div>
            <div class="mb-2 text-xs font-medium text-muted-foreground">
              自由取色
            </div>
            <div class="flex items-center gap-2">
              <input
                type="color"
                :value="hexInput"
                class="h-8 w-10 cursor-pointer rounded-md border border-input bg-transparent p-0.5 transition-shadow hover:ring-2 hover:ring-ring/40"
                @input="
                  (ev) => selectSeed((ev.target as HTMLInputElement).value)
                "
              />
              <Input
                v-model="hexInput"
                placeholder="#6650A4"
                class="w-32 font-mono"
                @enter="selectSeed(hexInput)"
              />
              <Button variant="secondary" size="sm" @click="selectSeed(hexInput)">
                应用 Hex
              </Button>
            </div>
          </div>

          <!-- 从壁纸/手机/图片提取 -->
          <div>
            <div class="mb-2 text-xs font-medium text-muted-foreground">
              莫奈图像取色
            </div>
            <div class="flex flex-wrap gap-2">
              <Button
                variant="secondary"
                size="sm"
                :disabled="extracting === 'win'"
                @click="extractFromWindowsWallpaper"
              >
                <Wallpaper class="size-3.5" />
                {{ extracting === "win" ? "读取中..." : "从电脑壁纸取色" }}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                :disabled="!selectedSerial || extracting === 'phone'"
                @click="extractFromPhoneScreen"
              >
                <Smartphone class="size-3.5" />
                {{ extracting === "phone" ? "截屏中..." : "从手机屏幕取色" }}
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="extracting === 'file'"
                @click="openFilePicker"
              >
                <Image class="size-3.5" />
                选图片取色
              </Button>
              <input
                ref="fileInputRef"
                type="file"
                accept="image/*"
                class="hidden"
                @change="onPickImageFile"
              />
            </div>
          </div>

          <!-- 莫奈算法风格 -->
          <div v-if="seedHex !== 'default'">
            <div class="mb-2 text-xs font-medium text-muted-foreground">
              莫奈算法风格
            </div>
            <div class="inline-flex rounded-lg border border-border bg-muted/50 p-0.5">
              <button
                v-for="item in STYLE_VARIANTS"
                :key="item.value"
                type="button"
                :class="[
                  'rounded-md px-2.5 py-1 text-xs font-medium transition-all duration-150 cursor-pointer',
                  styleVariant === item.value
                    ? 'bg-background text-foreground shadow-xs'
                    : 'text-muted-foreground hover:text-foreground',
                ]"
                @click="selectStyle(item.value)"
              >
                {{ item.label }}
              </button>
            </div>
          </div>

          <!-- 实时色板预览 -->
          <div class="rounded-lg border border-border bg-muted/40 p-3">
            <div class="mb-2 text-[11px] text-muted-foreground">
              当前色板预览（种子：{{
                seedHex === "default" ? "Shadcn 默认极简" : seedHex
              }}）
            </div>
            <div class="grid grid-cols-6 gap-2">
              <div
                v-for="sw in previewTokens"
                :key="sw.label"
                class="flex flex-col items-center gap-1"
              >
                <div
                  class="h-6 w-full rounded-md border border-black/10 dark:border-white/15 transition-colors duration-200"
                  :style="{ backgroundColor: sw.color }"
                />
                <span class="text-[10px] text-muted-foreground">{{
                  sw.label
                }}</span>
              </div>
            </div>
          </div>
        </div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
