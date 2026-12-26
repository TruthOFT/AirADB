<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import {
  Copy,
  Crosshair,
  Download,
  Eraser,
  FileUp,
  FolderDown,
  Info,
  Package,
  Play,
  RefreshCw,
  Search,
  Square,
  Trash2,
} from "lucide-vue-next";
import { reApi } from "@/api";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import Card from "@/components/ui/Card.vue";
import Input from "@/components/ui/Input.vue";
import { toast } from "@/composables/useToast";
import type {
  AppPackageInfo,
  ForegroundInfo,
  PackageListEntry,
} from "@/types";
const testName123 = ref<string>("");
console.log(testName123);
const props = defineProps<{
  selectedSerial: string | null;
  droppedApkPaths: string[];
  dropToken: number;
}>();

const emit = defineEmits<{
  filterLogcatPid: [pid: number];
}>();

// APK 安装参数
const optReplace = ref(true);
const optDowngrade = ref(false);
const optGrantAll = ref(true);
const optSplit = ref(false);
const installing = ref(false);

// 前台追踪
const fgInfo = ref<ForegroundInfo | null>(null);
const loadingFg = ref(false);

// 已安装应用列表与图标缓存
const thirdPartyOnly = ref(true);
const searchQuery = ref("");
const packages = ref<PackageListEntry[]>([]);
const loadingPkgs = ref(false);
const selectedPkg = ref<string | null>(null);
const pkgDetail = ref<AppPackageInfo | null>(null);
const loadingDetail = ref(false);
const actionBusy = ref(false);
const confirmUninstall = ref(false);

const appIcons = ref<Record<string, string | null>>({});
let iconGen = 0;

const filteredPackages = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  if (!q) return packages.value;
  return packages.value.filter((p) => p.package_name.toLowerCase().includes(q));
});

async function fetchOneIcon(
  serial: string,
  pkg: string,
  apkPath: string | null,
  gen: number,
) {
  if (pkg in appIcons.value) return;
  appIcons.value = { ...appIcons.value, [pkg]: null };
  try {
    const url = await reApi.getAppIcon(serial, pkg, apkPath);
    if (gen === iconGen && url) {
      appIcons.value = { ...appIcons.value, [pkg]: url };
    }
  } catch {
    // 忽略单个图标解析失败，保留占位图标
  }
}

async function pumpIconsForList(list: PackageListEntry[]) {
  const serial = props.selectedSerial;
  if (!serial || list.length === 0) return;
  const gen = ++iconGen;

  const queue = list.filter((item) => !(item.package_name in appIcons.value));
  let cursor = 0;
  const concurrency = 4;

  const worker = async () => {
    while (gen === iconGen) {
      const idx = cursor++;
      if (idx >= queue.length) break;
      const item = queue[idx];
      await fetchOneIcon(serial, item.package_name, item.apk_path, gen);
    }
  };

  await Promise.all(
    Array.from({ length: Math.min(concurrency, queue.length) }, () => worker()),
  );
}

async function refreshForeground() {
  if (!props.selectedSerial) {
    toast.warning("请先选择一台在线设备");
    return;
  }
  loadingFg.value = true;
  try {
    const info = await reApi.getForeground(props.selectedSerial);
    fgInfo.value = info;
    if (info.package_name) {
      const matched = packages.value.find(
        (p) => p.package_name === info.package_name,
      );
      void fetchOneIcon(
        props.selectedSerial,
        info.package_name,
        matched?.apk_path ?? null,
        iconGen,
      );
    }
  } catch (err) {
    toast.error(String(err));
  } finally {
    loadingFg.value = false;
  }
}

async function loadPackages() {
  if (!props.selectedSerial) {
    packages.value = [];
    selectedPkg.value = null;
    pkgDetail.value = null;
    return;
  }
  loadingPkgs.value = true;
  try {
    packages.value = await reApi.listPackages(
      props.selectedSerial,
      thirdPartyOnly.value,
    );
    void pumpIconsForList(filteredPackages.value);
  } catch (err) {
    toast.error(String(err));
  } finally {
    loadingPkgs.value = false;
  }
}

async function selectPackage(entry: PackageListEntry) {
  selectedPkg.value = entry.package_name;
  confirmUninstall.value = false;
  if (!props.selectedSerial) return;
  void fetchOneIcon(
    props.selectedSerial,
    entry.package_name,
    entry.apk_path,
    iconGen,
  );
  loadingDetail.value = true;
  try {
    pkgDetail.value = await reApi.inspectPackage(
      props.selectedSerial,
      entry.package_name,
    );
  } catch (err) {
    toast.error(String(err));
  } finally {
    loadingDetail.value = false;
  }
}

async function pickInstallApk() {
  if (!props.selectedSerial) {
    toast.warning("请先选择一台在线设备");
    return;
  }
  installing.value = true;
  try {
    const res = await reApi.pickAndInstallApk(
      props.selectedSerial,
      optReplace.value,
      optDowngrade.value,
      optGrantAll.value,
      optSplit.value,
    );
    if (res) {
      toast.success(res);
      await loadPackages();
    }
  } catch (err) {
    toast.error(`安装失败: ${err}`);
  } finally {
    installing.value = false;
  }
}

async function installDroppedApks(paths: string[]) {
  if (!props.selectedSerial || paths.length === 0) return;
  installing.value = true;
  try {
    const res = await reApi.installApkPaths(
      props.selectedSerial,
      paths,
      optReplace.value,
      optDowngrade.value,
      optGrantAll.value,
      optSplit.value,
    );
    toast.success(res);
    await loadPackages();
  } catch (err) {
    toast.error(`安装失败: ${err}`);
  } finally {
    installing.value = false;
  }
}

async function extractApk(pkg: string) {
  if (!props.selectedSerial) return;
  actionBusy.value = true;
  try {
    const saved = await reApi.pullPackageApk(props.selectedSerial, pkg);
    toast.success(`已提取 APK 到: ${saved}`);
  } catch (err) {
    toast.error(String(err));
  } finally {
    actionBusy.value = false;
  }
}

async function runAppAction(
  kind: "launch" | "stop" | "clear" | "uninstall",
  pkg: string,
) {
  if (!props.selectedSerial) return;
  actionBusy.value = true;
  try {
    let msg = "";
    if (kind === "launch") msg = await reApi.launchApp(props.selectedSerial, pkg);
    else if (kind === "stop")
      msg = await reApi.forceStopApp(props.selectedSerial, pkg);
    else if (kind === "clear")
      msg = await reApi.clearAppData(props.selectedSerial, pkg);
    else {
      msg = await reApi.uninstallApp(props.selectedSerial, pkg);
      confirmUninstall.value = false;
      selectedPkg.value = null;
      pkgDetail.value = null;
      await loadPackages();
    }
    toast.success(msg);
  } catch (err) {
    toast.error(String(err));
  } finally {
    actionBusy.value = false;
  }
}

async function copyText(text: string, label: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast.success(`已复制${label}`);
  } catch (err) {
    toast.error(String(err));
  }
}

watch(
  () => props.selectedSerial,
  () => {
    fgInfo.value = null;
    selectedPkg.value = null;
    pkgDetail.value = null;
    appIcons.value = {};
    iconGen += 1;
    void loadPackages();
  },
);

watch(thirdPartyOnly, () => {
  void loadPackages();
});

watch(filteredPackages, (list) => {
  if (list.length > 0) {
    void pumpIconsForList(list);
  }
});

watch(
  () => props.dropToken,
  () => {
    if (props.droppedApkPaths.length > 0) {
      void installDroppedApks(props.droppedApkPaths);
    }
  },
);

onMounted(() => {
  if (props.selectedSerial) {
    void loadPackages();
  }
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-3">
    <!-- 顶部两栏：APK 拖拽安装 + 前台窗口追踪 -->
    <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
      <Card class="flex flex-col justify-between gap-2.5 p-3.5">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-2 text-xs font-semibold">
            <FileUp class="size-4 text-primary" />
            <span>APK 安装（支持直接拖入窗口）</span>
          </div>
          <Button
            size="sm"
            :disabled="!selectedSerial || installing"
            @click="pickInstallApk"
          >
            <FolderDown class="size-3.5" />
            {{ installing ? "安装中..." : "选择 APK 安装" }}
          </Button>
        </div>

        <div class="flex flex-wrap items-center gap-3 text-xs">
          <label class="flex items-center gap-1.5 cursor-pointer">
            <input v-model="optReplace" type="checkbox" class="accent-primary" />
            <span>覆盖安装 (-r)</span>
          </label>
          <label class="flex items-center gap-1.5 cursor-pointer">
            <input v-model="optDowngrade" type="checkbox" class="accent-primary" />
            <span>允许降级 (-d)</span>
          </label>
          <label class="flex items-center gap-1.5 cursor-pointer">
            <input v-model="optGrantAll" type="checkbox" class="accent-primary" />
            <span>自动授权 (-g)</span>
          </label>
          <label
            class="flex items-center gap-1.5 cursor-pointer"
            title="将多选的 .apk 合并为同一个 Split APK 安装会话 (adb install-multiple)"
          >
            <input v-model="optSplit" type="checkbox" class="accent-primary" />
            <span>Split 合并安装</span>
          </label>
        </div>

        <div class="rounded-md border border-dashed border-border bg-muted/35 px-3 py-2 text-[11px] text-muted-foreground">
          支持拖入单个 <code class="font-mono">.apk</code>、<code class="font-mono">.apks/.xapk</code> 或多个 Split APK / 文件夹直接安装
        </div>
      </Card>

      <Card class="flex flex-col justify-between gap-2 p-3.5">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-2 text-xs font-semibold">
            <Crosshair class="size-4 text-primary" />
            <span>当前前台 Activity 追踪</span>
          </div>
          <Button
            variant="secondary"
            size="sm"
            :disabled="!selectedSerial || loadingFg"
            @click="refreshForeground"
          >
            <RefreshCw :class="['size-3.5', loadingFg ? 'animate-spin' : '']" />
            抓取当前前台
          </Button>
        </div>

        <div v-if="fgInfo" class="flex items-start gap-2.5 text-xs">
          <div
            class="mt-0.5 flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-border bg-muted/40"
          >
            <img
              v-if="appIcons[fgInfo.package_name]"
              :src="appIcons[fgInfo.package_name]!"
              class="size-9 object-contain"
              alt=""
            />
            <Package v-else class="size-4 text-muted-foreground" />
          </div>

          <div class="flex min-w-0 flex-1 flex-col gap-1.5">
            <div class="flex flex-wrap items-center gap-1.5">
              <Badge variant="info">包名</Badge>
              <span class="font-mono font-medium select-text">{{
                fgInfo.package_name
              }}</span>
              <Badge v-if="fgInfo.pid" variant="success">
                PID: {{ fgInfo.pid }}
              </Badge>
            </div>
            <div class="flex flex-wrap items-center gap-1.5">
              <Badge variant="secondary">Activity</Badge>
              <span class="truncate font-mono text-[11px] select-text">
                {{ fgInfo.activity }}
              </span>
            </div>
            <div class="flex flex-wrap gap-1.5 pt-0.5">
              <Button
                variant="outline"
                size="xs"
                @click="copyText(fgInfo.package_name, '包名')"
              >
                <Copy class="size-3" />
                复制包名
              </Button>
              <Button
                variant="outline"
                size="xs"
                @click="
                  copyText(`${fgInfo.package_name}/${fgInfo.activity}`, '组件名')
                "
              >
                <Copy class="size-3" />
                复制组件
              </Button>
              <Button
                variant="outline"
                size="xs"
                :disabled="actionBusy"
                @click="extractApk(fgInfo.package_name)"
              >
                <Download class="size-3" />
                提取 APK
              </Button>
              <Button
                v-if="fgInfo.pid"
                variant="secondary"
                size="xs"
                @click="emit('filterLogcatPid', fgInfo.pid)"
              >
                去 Logcat 过滤 PID
              </Button>
            </div>
          </div>
        </div>
        <div
          v-else
          class="rounded-md border border-dashed border-border py-3 text-center text-[11px] text-muted-foreground"
        >
          点右上角「抓取当前前台」获取手机正在运行的包名、Activity 与 PID
        </div>
      </Card>
    </div>

    <!-- 下半部分：已安装应用列表 + 应用详情与快捷操作 -->
    <div class="grid min-h-0 flex-1 grid-cols-1 gap-3 lg:grid-cols-12">
      <Card class="flex min-h-0 flex-col p-3 lg:col-span-7">
        <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <Package class="size-4 text-muted-foreground" />
            <span class="text-xs font-semibold">
              已安装应用 ({{ filteredPackages.length }})
            </span>
          </div>
          <div class="flex items-center gap-1.5">
            <Button
              :variant="thirdPartyOnly ? 'default' : 'outline'"
              size="xs"
              @click="thirdPartyOnly = true"
            >
              第三方应用
            </Button>
            <Button
              :variant="!thirdPartyOnly ? 'default' : 'outline'"
              size="xs"
              @click="thirdPartyOnly = false"
            >
              全部应用
            </Button>
            <Button
              variant="outline"
              size="icon"
              :disabled="!selectedSerial || loadingPkgs"
              @click="loadPackages"
            >
              <RefreshCw :class="['size-3.5', loadingPkgs ? 'animate-spin' : '']" />
            </Button>
          </div>
        </div>

        <div class="relative mb-2">
          <Search class="pointer-events-none absolute left-2.5 top-2 size-3.5 text-muted-foreground" />
          <Input
            v-model="searchQuery"
            placeholder="搜索包名关键字（如 haze、tencent、wechat）..."
            class="pl-8"
          />
        </div>

        <div
          v-if="!selectedSerial"
          class="flex flex-1 items-center justify-center rounded-md border border-dashed border-border text-xs text-muted-foreground"
        >
          请先连接并选择一台在线设备
        </div>

        <div
          v-else
          class="min-h-0 flex-1 overflow-y-auto rounded-md border border-border"
        >
          <div
            v-if="filteredPackages.length === 0"
            class="py-10 text-center text-xs text-muted-foreground"
          >
            {{ loadingPkgs ? "正在读取应用列表..." : "没有匹配的应用包名" }}
          </div>
          <button
            v-for="entry in filteredPackages"
            :key="entry.package_name"
            type="button"
            :class="[
              'flex w-full items-center gap-2.5 border-b border-border/50 px-3 py-1.5 text-left font-mono text-xs transition-colors cursor-pointer last:border-b-0',
              selectedPkg === entry.package_name
                ? 'bg-accent text-accent-foreground font-semibold'
                : 'hover:bg-accent/40',
            ]"
            @click="selectPackage(entry)"
          >
            <span
              class="flex size-6 shrink-0 items-center justify-center overflow-hidden rounded-md border border-border/60 bg-muted/40"
            >
              <img
                v-if="appIcons[entry.package_name]"
                :src="appIcons[entry.package_name]!"
                class="size-6 object-contain"
                alt=""
              />
              <Package v-else class="size-3.5 text-muted-foreground" />
            </span>
            <span class="truncate">{{ entry.package_name }}</span>
          </button>
        </div>
      </Card>

      <Card class="flex min-h-0 flex-col p-3.5 lg:col-span-5">
        <div class="mb-3 flex items-center gap-2 text-xs font-semibold">
          <Info class="size-4 text-primary" />
          <span>应用详情与控制</span>
        </div>

        <div
          v-if="!selectedPkg"
          class="flex flex-1 items-center justify-center rounded-md border border-dashed border-border text-xs text-muted-foreground"
        >
          在左侧点击任意应用查看版本/路径并操作
        </div>

        <div v-else class="flex flex-col gap-3 text-xs">
          <div class="rounded-md border border-border bg-muted/35 p-3">
            <div class="mb-2 flex items-center gap-2.5">
              <div
                class="flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-border bg-background"
              >
                <img
                  v-if="appIcons[selectedPkg]"
                  :src="appIcons[selectedPkg]!"
                  class="size-10 object-contain"
                  alt=""
                />
                <Package v-else class="size-5 text-muted-foreground" />
              </div>
              <div class="min-w-0 font-mono text-xs font-semibold break-all select-text">
                {{ selectedPkg }}
              </div>
            </div>
            <div v-if="loadingDetail" class="text-muted-foreground">
              读取安装包详情中...
            </div>
            <div v-else-if="pkgDetail" class="flex flex-col gap-1.5 text-[11px] text-muted-foreground">
              <div>
                版本：
                <span class="text-foreground">
                  {{ pkgDetail.version_name || "-" }}
                  (code {{ pkgDetail.version_code || "-" }})
                </span>
              </div>
              <div>
                Target SDK：<span class="text-foreground">{{ pkgDetail.target_sdk || "-" }}</span>
                · UID：<span class="text-foreground">{{ pkgDetail.uid || "-" }}</span>
              </div>
              <div class="break-all select-text">
                APK 路径：<span class="font-mono text-foreground">{{ pkgDetail.apk_path || "-" }}</span>
              </div>
            </div>
          </div>

          <div class="grid grid-cols-2 gap-2">
            <Button
              size="sm"
              :disabled="actionBusy"
              @click="runAppAction('launch', selectedPkg)"
            >
              <Play class="size-3.5" />
              启动应用
            </Button>
            <Button
              variant="outline"
              size="sm"
              :disabled="actionBusy"
              @click="runAppAction('stop', selectedPkg)"
            >
              <Square class="size-3.5" />
              强行停止
            </Button>
            <Button
              variant="secondary"
              size="sm"
              :disabled="actionBusy"
              @click="extractApk(selectedPkg)"
            >
              <Download class="size-3.5" />
              提取导出 APK
            </Button>
            <Button
              variant="outline"
              size="sm"
              :disabled="actionBusy"
              @click="runAppAction('clear', selectedPkg)"
            >
              <Eraser class="size-3.5" />
              清除数据
            </Button>
          </div>

          <div class="flex items-center gap-2 border-t border-border pt-2.5">
            <template v-if="confirmUninstall">
              <Button
                variant="destructive"
                size="sm"
                :disabled="actionBusy"
                @click="runAppAction('uninstall', selectedPkg)"
              >
                确认卸载 {{ selectedPkg }}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                @click="confirmUninstall = false"
              >
                取消
              </Button>
            </template>
            <Button
              v-else
              variant="destructive"
              size="sm"
              :disabled="actionBusy"
              @click="confirmUninstall = true"
            >
              <Trash2 class="size-3.5" />
              卸载应用
            </Button>
          </div>
        </div>
      </Card>
    </div>
  </div>
</template>
