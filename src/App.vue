<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Bug,
  FileUp,
  FolderOpen,
  Monitor,
  Moon,
  Package,
  Palette,
  PanelLeftClose,
  PanelLeftOpen,
  RefreshCw,
  Smartphone,
  Sun,
  Terminal as TerminalIcon,
  Wifi,
} from "lucide-vue-next";
import { adbApi, reApi } from "@/api";
import ThemeDialog from "@/components/ThemeDialog.vue";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import Select from "@/components/ui/Select.vue";
import Toaster from "@/components/ui/Toaster.vue";
import { formatDeviceLabel } from "@/composables/useDevicePrefs";
import { toast } from "@/composables/useToast";
import {
  type ThemeStyleVariant,
  applyShadcnTheme,
  loadSavedThemeSettings,
  saveThemeSettings,
} from "@/theme/dynamicColor";
import type { ActiveTab, Device, MdnsService } from "@/types";
import AppsView from "@/views/AppsView.vue";
import DebugView from "@/views/DebugView.vue";
import DevicesView from "@/views/DevicesView.vue";
import FilesView from "@/views/FilesView.vue";
import MirrorView from "@/views/MirrorView.vue";
import TerminalView from "@/views/TerminalView.vue";

const savedTheme = loadSavedThemeSettings();
const seedHex = ref(savedTheme.seedHex);
const styleVariant = ref<ThemeStyleVariant>(savedTheme.style);
const darkMode = ref(savedTheme.isDark);
const themeDialogOpen = ref(false);

const activeTab = ref<ActiveTab>("devices");
const collapsed = ref(false);

const devices = ref<Device[]>([]);
const mdnsServices = ref<MdnsService[]>([]);
const selectedSerial = ref<string | null>(null);
const refreshing = ref(false);
const lastError = ref<string | null>(null);
const filesRefreshToken = ref(0);

// 拖拽安装/上传状态
const dragHovering = ref(false);
const dragHint = ref("松开即可处理文件");
const droppedApkPaths = ref<string[]>([]);
const apkDropToken = ref(0);
const droppedFilePaths = ref<string[]>([]);
const fileDropToken = ref(0);

// 跳转 Logcat PID
const jumpLogcatPid = ref<number | null>(null);
const jumpLogcatToken = ref(0);

let unlistenDragDrop: UnlistenFn | null = null;

const onlineDevices = computed(() => devices.value.filter((d) => d.is_online));

const deviceOptions = computed(() =>
  onlineDevices.value.map((d) => ({
    value: d.serial,
    label: formatDeviceLabel(d),
  })),
);

const tabTitle = computed(() => {
  switch (activeTab.value) {
    case "devices":
      return "设备管理";
    case "mirror":
      return "屏幕投屏";
    case "apps":
      return "应用管理";
    case "debug":
      return "逆向调试";
    case "terminal":
      return "指令终端";
    case "files":
      return "文件传输";
  }
});

watch(
  [seedHex, styleVariant, darkMode],
  ([seed, style, isDark]) => {
    applyShadcnTheme(seed, style, isDark);
    saveThemeSettings(seed, style, isDark);
  },
  { immediate: true },
);

function handleThemeUpdate(payload: {
  seedHex: string;
  styleVariant: ThemeStyleVariant;
  isDark: boolean;
}) {
  seedHex.value = payload.seedHex;
  styleVariant.value = payload.styleVariant;
  darkMode.value = payload.isDark;
}

function syncSelectedSerial() {
  const online = onlineDevices.value;
  if (
    selectedSerial.value &&
    online.some((d) => d.serial === selectedSerial.value)
  ) {
    return;
  }
  selectedSerial.value = online.length > 0 ? online[0].serial : null;
}

async function refreshAll(silent = false) {
  if (refreshing.value) return;
  refreshing.value = true;
  try {
    const [devs, mdns] = await Promise.all([
      adbApi.listDevices(),
      adbApi.listMdns().catch(() => [] as MdnsService[]),
    ]);
    devices.value = devs;
    mdnsServices.value = mdns;
    lastError.value = null;
    syncSelectedSerial();
  } catch (err) {
    const msg = String(err);
    lastError.value = msg;
    if (!silent) {
      toast.error(`刷新设备失败: ${msg}`);
    }
  } finally {
    refreshing.value = false;
  }
}

let pollTimer: number | null = null;
let pollingBrief = false;

async function pollChanges() {
  if (refreshing.value || pollingBrief) return;
  pollingBrief = true;
  try {
    const [brief, mdns] = await Promise.all([
      adbApi.listDevicesBrief(),
      adbApi.listMdns().catch(() => mdnsServices.value),
    ]);

    const curBrief = devices.value.map((d) => ({
      serial: d.serial,
      status: d.status,
    }));
    const devsChanged =
      JSON.stringify(curBrief) !== JSON.stringify(brief) ||
      lastError.value !== null;
    const mdnsChanged =
      JSON.stringify(mdnsServices.value) !== JSON.stringify(mdns);

    if (mdnsChanged) {
      mdnsServices.value = mdns;
    }

    if (devsChanged) {
      const fullDevs = await adbApi.listDevices();
      devices.value = fullDevs;
      lastError.value = null;
      syncSelectedSerial();
      if (activeTab.value === "files" && selectedSerial.value) {
        filesRefreshToken.value += 1;
      }
    }
  } catch (err) {
    lastError.value = String(err);
  } finally {
    pollingBrief = false;
  }
}

function isInstallablePackagePath(path: string): boolean {
  const lower = path.toLowerCase();
  return (
    lower.endsWith(".apk") ||
    lower.endsWith(".apks") ||
    lower.endsWith(".xapk")
  );
}

function handleDroppedPaths(paths: string[]) {
  if (paths.length === 0) return;
  if (!selectedSerial.value) {
    toast.warning("请先连接并选择一台在线手机");
    return;
  }

  const allApk = paths.every(isInstallablePackagePath);

  if (activeTab.value === "files") {
    droppedFilePaths.value = paths;
    fileDropToken.value += 1;
    return;
  }

  if (activeTab.value === "apps" || allApk) {
    const installTargets =
      activeTab.value === "apps"
        ? paths
        : paths.filter(isInstallablePackagePath);
    if (installTargets.length === 0) {
      toast.warning("请拖入 .apk / .apks / .xapk 或 Split APK 目录");
      return;
    }
    if (activeTab.value === "apps") {
      droppedApkPaths.value = installTargets;
      apkDropToken.value += 1;
    } else {
      toast.info(`正在安装 ${installTargets.length} 个安装包...`);
      void reApi
        .installApkPaths(selectedSerial.value, installTargets, true, false, true, false)
        .then((msg) => toast.success(msg))
        .catch((err) => toast.error(`安装失败: ${err}`));
    }
    return;
  }

  toast.info("提示：切到「文件传输」页可拖放任意文件/文件夹上传；拖入 .apk / .apks / .xapk 可直接安装");
}

onMounted(async () => {
  void refreshAll(true);
  pollTimer = window.setInterval(() => {
    void pollChanges();
  }, 2500);

  unlistenDragDrop = await getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "enter") {
      dragHovering.value = true;
      const paths = event.payload.paths;
      const allApk = paths.length > 0 && paths.every(isInstallablePackagePath);
      if (activeTab.value === "files") {
        dragHint.value = `松开即可推送 ${paths.length} 个文件/文件夹到手机当前目录`;
      } else if (activeTab.value === "apps" || allApk) {
        dragHint.value = "松开即可安装 APK / Split APK / .apks / .xapk 到手机";
      } else {
        dragHint.value = "松开安装 .apk/.apks/.xapk，或切到「文件传输」上传文件";
      }
    } else if (event.payload.type === "leave") {
      dragHovering.value = false;
    } else if (event.payload.type === "drop") {
      dragHovering.value = false;
      handleDroppedPaths(event.payload.paths);
    }
  });
});

onUnmounted(() => {
  if (pollTimer !== null) {
    window.clearInterval(pollTimer);
  }
  unlistenDragDrop?.();
});

function selectDevice(serial: string) {
  selectedSerial.value = serial;
}

function goMirrorWithDevice(serial: string) {
  selectedSerial.value = serial;
  activeTab.value = "mirror";
}

function goTerminalWithDevice(serial: string) {
  selectedSerial.value = serial;
  activeTab.value = "terminal";
}

function goFilesWithDevice(serial: string) {
  selectedSerial.value = serial;
  activeTab.value = "files";
}

function handleFilterLogcatPid(pid: number) {
  jumpLogcatPid.value = pid;
  jumpLogcatToken.value += 1;
  activeTab.value = "debug";
}

const navItems = [
  { key: "devices" as const, label: "设备管理", icon: Smartphone },
  { key: "mirror" as const, label: "屏幕投屏", icon: Monitor },
  { key: "apps" as const, label: "应用管理", icon: Package },
  { key: "debug" as const, label: "逆向调试", icon: Bug },
  { key: "terminal" as const, label: "指令终端", icon: TerminalIcon },
  { key: "files" as const, label: "文件传输", icon: FolderOpen },
];
</script>

<template>
  <div class="relative flex h-screen w-screen overflow-hidden bg-background text-foreground transition-colors duration-200">
    <!-- 左侧导航栏 -->
    <aside
      :class="[
        'flex shrink-0 flex-col border-r border-border bg-card transition-all duration-200',
        collapsed ? 'w-14' : 'w-52',
      ]"
    >
      <div
        class="flex h-13 items-center justify-between border-b border-border px-3"
      >
        <div v-if="!collapsed" class="flex items-center gap-2 font-semibold text-sm">
          <div
            class="flex size-7 items-center justify-center rounded-md bg-primary text-primary-foreground transition-colors duration-200"
          >
            <Wifi class="size-3.5" />
          </div>
          <span>AirADB</span>
        </div>
        <Button
          variant="ghost"
          size="icon"
          :class="collapsed ? 'mx-auto' : ''"
          :title="collapsed ? '展开侧边栏' : '收起侧边栏'"
          @click="collapsed = !collapsed"
        >
          <PanelLeftOpen v-if="collapsed" class="size-4" />
          <PanelLeftClose v-else class="size-4" />
        </Button>
      </div>

      <nav class="flex flex-1 flex-col gap-1 p-2">
        <div
          v-if="!collapsed"
          class="px-2 py-1 text-[11px] font-medium text-muted-foreground"
        >
          功能导航
        </div>
        <button
          v-for="item in navItems"
          :key="item.key"
          type="button"
          :class="[
            'flex items-center gap-2.5 rounded-md px-2.5 py-2 text-xs font-medium transition-all duration-150 cursor-pointer active:scale-[0.98]',
            activeTab === item.key
              ? 'bg-accent text-accent-foreground shadow-2xs'
              : 'text-muted-foreground hover:bg-accent/50 hover:text-foreground',
            collapsed ? 'justify-center px-0' : '',
          ]"
          :title="collapsed ? item.label : undefined"
          @click="activeTab = item.key"
        >
          <component :is="item.icon" class="size-4 shrink-0" />
          <span v-if="!collapsed" class="flex-1 text-left">{{ item.label }}</span>
          <Badge
            v-if="!collapsed && item.key === 'devices'"
            :variant="onlineDevices.length > 0 ? 'success' : 'secondary'"
            class="px-1.5 py-0 text-[10px]"
          >
            {{ onlineDevices.length }}
          </Badge>
        </button>
      </nav>

      <div class="flex flex-col gap-1 border-t border-border p-2">
        <Button
          variant="ghost"
          size="sm"
          :class="collapsed ? 'px-0 justify-center' : 'justify-between'"
          :title="collapsed ? '主题取色' : undefined"
          @click="themeDialogOpen = true"
        >
          <span class="inline-flex items-center gap-2">
            <Palette class="size-3.5" />
            <span v-if="!collapsed">主题取色</span>
          </span>
          <span
            v-if="!collapsed"
            class="size-2.5 rounded-full border border-black/20 dark:border-white/25"
            :style="{
              backgroundColor: seedHex === 'default' ? '#18181b' : seedHex,
            }"
          />
        </Button>

        <Button
          variant="ghost"
          size="sm"
          :class="collapsed ? 'px-0 justify-center' : 'justify-start'"
          :title="darkMode ? '切换浅色模式' : '切换暗色模式'"
          @click="darkMode = !darkMode"
        >
          <Sun v-if="darkMode" class="size-3.5" />
          <Moon v-else class="size-3.5" />
          <span v-if="!collapsed">{{ darkMode ? "浅色主题" : "暗色主题" }}</span>
        </Button>
      </div>
    </aside>

    <!-- 右侧主内容区 -->
    <div class="flex min-w-0 flex-1 flex-col">
      <header
        class="flex h-13 shrink-0 items-center justify-between border-b border-border bg-card px-5 transition-colors duration-200"
      >
        <div class="flex items-center gap-2.5">
          <h1 class="text-sm font-semibold">{{ tabTitle }}</h1>
          <Badge :variant="onlineDevices.length > 0 ? 'success' : 'secondary'">
            在线 {{ onlineDevices.length }} / 共 {{ devices.length }}
          </Badge>
        </div>

        <div class="flex items-center gap-2">
          <Select
            v-if="onlineDevices.length > 0"
            :model-value="selectedSerial"
            :options="deviceOptions"
            placeholder="选择目标设备"
            @update:model-value="selectDevice"
          />
          <Badge v-else variant="warning">暂无在线设备</Badge>

          <Button size="sm" :disabled="refreshing" @click="refreshAll(false)">
            <RefreshCw :class="['size-3.5', refreshing ? 'animate-spin' : '']" />
            立即刷新
          </Button>
        </div>
      </header>

      <main class="flex min-h-0 flex-1 flex-col overflow-y-auto p-4">
        <DevicesView
          v-if="activeTab === 'devices'"
          :devices="devices"
          :mdns-services="mdnsServices"
          :selected-serial="selectedSerial"
          :last-error="lastError"
          @refresh="refreshAll(true)"
          @select-device="selectDevice"
          @open-mirror="goMirrorWithDevice"
          @open-terminal="goTerminalWithDevice"
          @open-files="goFilesWithDevice"
        />

        <div v-show="activeTab === 'mirror'" class="min-h-full">
          <MirrorView
            :selected-serial="selectedSerial"
            :online-devices="onlineDevices"
            @select-device="selectDevice"
          />
        </div>

        <div v-show="activeTab === 'apps'" class="h-full min-h-0">
          <AppsView
            :selected-serial="selectedSerial"
            :dropped-apk-paths="droppedApkPaths"
            :drop-token="apkDropToken"
            @filter-logcat-pid="handleFilterLogcatPid"
          />
        </div>

        <div v-show="activeTab === 'debug'" class="h-full min-h-0">
          <DebugView
            :selected-serial="selectedSerial"
            :jump-logcat-pid="jumpLogcatPid"
            :jump-token="jumpLogcatToken"
          />
        </div>

        <div v-show="activeTab === 'terminal'" class="h-full min-h-0">
          <TerminalView
            :active="activeTab === 'terminal'"
            :selected-serial="selectedSerial"
            :online-devices="onlineDevices"
            @select-device="selectDevice"
          />
        </div>

        <div v-if="activeTab === 'files'" class="h-full min-h-0">
          <FilesView
            :selected-serial="selectedSerial"
            :online-devices="onlineDevices"
            :refresh-token="filesRefreshToken"
            :dropped-file-paths="droppedFilePaths"
            :drop-token="fileDropToken"
            @select-device="selectDevice"
          />
        </div>
      </main>
    </div>

    <!-- 拖拽文件/APK 浮层提示 -->
    <div
      v-if="dragHovering"
      class="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/35 backdrop-blur-[2px]"
    >
      <div
        class="flex flex-col items-center gap-2 rounded-xl border-2 border-dashed border-primary bg-card/95 px-8 py-6 text-center shadow-2xl"
      >
        <FileUp class="size-8 text-primary" />
        <div class="text-sm font-semibold">{{ dragHint }}</div>
      </div>
    </div>

    <ThemeDialog
      v-model="themeDialogOpen"
      :seed-hex="seedHex"
      :style-variant="styleVariant"
      :is-dark="darkMode"
      :selected-serial="selectedSerial"
      @update:theme="handleThemeUpdate"
    />

    <Toaster />
  </div>
</template>
