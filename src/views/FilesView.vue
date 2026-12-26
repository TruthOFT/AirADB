<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import {
  AlertCircle,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Check,
  File,
  Folder,
  FolderPlus,
  Link2,
  Pencil,
  RefreshCw,
  Trash2,
  X,
} from "lucide-vue-next";
import { fsApi } from "@/api";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import Card from "@/components/ui/Card.vue";
import Input from "@/components/ui/Input.vue";
import Select from "@/components/ui/Select.vue";
import { formatDeviceLabel } from "@/composables/useDevicePrefs";
import { toast } from "@/composables/useToast";
import type { Device, LocalEntry, LocalRoot, RemoteEntry } from "@/types";

const props = defineProps<{
  selectedSerial: string | null;
  onlineDevices: Device[];
  refreshToken: number;
  droppedFilePaths: string[];
  dropToken: number;
}>();

const emit = defineEmits<{
  selectDevice: [serial: string];
}>();

const QUICK_REMOTE_PATHS = [
  { label: "内部存储", path: "/sdcard" },
  { label: "Download", path: "/sdcard/Download" },
  { label: "DCIM", path: "/sdcard/DCIM" },
  { label: "Pictures", path: "/sdcard/Pictures" },
  { label: "Documents", path: "/sdcard/Documents" },
  { label: "tmp", path: "/data/local/tmp" },
];

// Windows 左侧状态
const localPath = ref("");
const localInputPath = ref("");
const localParentPath = ref<string | null>(null);
const localRoots = ref<LocalRoot[]>([]);
const localEntries = ref<LocalEntry[]>([]);
const localLoading = ref(false);
const localError = ref<string | null>(null);
const selectedLocalPaths = ref<Set<string>>(new Set());
const localCreatingFolder = ref(false);
const localNewFolderName = ref("");
const localRenamingPath = ref<string | null>(null);
const localRenameValue = ref("");

// Android 右侧状态
const remotePath = ref("/sdcard");
const remoteInputPath = ref("/sdcard");
const remoteEntries = ref<RemoteEntry[]>([]);
const remoteLoading = ref(false);
const remoteError = ref<string | null>(null);
const selectedRemoteNames = ref<Set<string>>(new Set());
const confirmDeleteName = ref<string | null>(null);
const remoteCreatingFolder = ref(false);
const remoteNewFolderName = ref("");
const remoteRenamingName = ref<string | null>(null);
const remoteRenameValue = ref("");

const transferring = ref(false);

const deviceOptions = computed(() =>
  props.onlineDevices.map((d) => ({
    value: d.serial,
    label: formatDeviceLabel(d),
  })),
);

const remoteParentPath = computed(() => {
  const norm = remotePath.value.replace(/\/+$/, "") || "/";
  if (norm === "/") return "/";
  const idx = norm.lastIndexOf("/");
  return idx <= 0 ? "/" : norm.slice(0, idx);
});

const allLocalSelected = computed(
  () =>
    localEntries.value.length > 0 &&
    selectedLocalPaths.value.size === localEntries.value.length,
);

const allRemoteSelected = computed(
  () =>
    remoteEntries.value.length > 0 &&
    selectedRemoteNames.value.size === remoteEntries.value.length,
);

function joinRemote(base: string, name: string): string {
  const cleanBase = base === "/" ? "" : base.replace(/\/+$/, "");
  return `${cleanBase}/${name}`;
}

function toggleLocalAll() {
  if (allLocalSelected.value) {
    selectedLocalPaths.value = new Set();
  } else {
    selectedLocalPaths.value = new Set(localEntries.value.map((e) => e.path));
  }
}

function toggleLocalItem(path: string) {
  const next = new Set(selectedLocalPaths.value);
  if (next.has(path)) next.delete(path);
  else next.add(path);
  selectedLocalPaths.value = next;
}

function toggleRemoteAll() {
  if (allRemoteSelected.value) {
    selectedRemoteNames.value = new Set();
  } else {
    selectedRemoteNames.value = new Set(remoteEntries.value.map((e) => e.name));
  }
}

function toggleRemoteItem(name: string) {
  const next = new Set(selectedRemoteNames.value);
  if (next.has(name)) next.delete(name);
  else next.add(name);
  selectedRemoteNames.value = next;
}

async function loadLocalDir(targetPath?: string) {
  localLoading.value = true;
  localError.value = null;
  localRenamingPath.value = null;
  try {
    const res = targetPath
      ? await fsApi.listLocal(targetPath)
      : await fsApi.localInit();
    localPath.value = res.current_path;
    localInputPath.value = res.current_path;
    localParentPath.value = res.parent_path;
    localEntries.value = res.entries;
    localRoots.value = res.roots;
    selectedLocalPaths.value = new Set();
  } catch (err) {
    localError.value = String(err);
  } finally {
    localLoading.value = false;
  }
}

async function loadRemoteDir(targetDir?: string) {
  const dir = (targetDir ?? remotePath.value).trim() || "/sdcard";
  confirmDeleteName.value = null;
  remoteRenamingName.value = null;
  if (!props.selectedSerial) {
    remoteEntries.value = [];
    remoteError.value = null;
    selectedRemoteNames.value = new Set();
    return;
  }
  remoteLoading.value = true;
  remoteError.value = null;
  try {
    const entries = await fsApi.listRemote(props.selectedSerial, dir);
    remotePath.value = dir;
    remoteInputPath.value = dir;
    remoteEntries.value = entries;
    selectedRemoteNames.value = new Set();
  } catch (err) {
    remoteError.value = String(err);
  } finally {
    remoteLoading.value = false;
  }
}

async function pushToPhone(paths: string[]) {
  if (!props.selectedSerial) {
    toast.warning("请先连接并选择一台在线手机");
    return;
  }
  if (paths.length === 0) {
    toast.warning("请先选择要推送的本地文件或文件夹");
    return;
  }
  transferring.value = true;
  try {
    const log = await fsApi.pushPaths(
      props.selectedSerial,
      paths,
      remotePath.value,
    );
    toast.success(log);
    selectedLocalPaths.value = new Set();
    await loadRemoteDir(remotePath.value);
  } catch (err) {
    toast.error(`推送失败: ${err}`);
  } finally {
    transferring.value = false;
  }
}

async function pullToWindows(remotePaths: string[]) {
  if (!props.selectedSerial) {
    toast.warning("请先连接并选择一台在线手机");
    return;
  }
  if (!localPath.value) {
    toast.warning("请先打开本地保存目录");
    return;
  }
  if (remotePaths.length === 0) {
    toast.warning("请先选择要拉取的手机文件或文件夹");
    return;
  }
  transferring.value = true;
  try {
    const log = await fsApi.pullPaths(
      props.selectedSerial,
      remotePaths,
      localPath.value,
    );
    toast.success(log);
    selectedRemoteNames.value = new Set();
    await loadLocalDir(localPath.value);
  } catch (err) {
    toast.error(`拉取失败: ${err}`);
  } finally {
    transferring.value = false;
  }
}

async function createLocalFolder() {
  if (!localPath.value) return;
  try {
    const msg = await fsApi.mkdirLocal(localPath.value, localNewFolderName.value);
    toast.success(msg);
    localCreatingFolder.value = false;
    localNewFolderName.value = "";
    await loadLocalDir(localPath.value);
  } catch (err) {
    toast.error(String(err));
  }
}

async function submitLocalRename(oldPath: string) {
  try {
    const msg = await fsApi.renameLocal(oldPath, localRenameValue.value);
    toast.success(msg);
    localRenamingPath.value = null;
    await loadLocalDir(localPath.value);
  } catch (err) {
    toast.error(String(err));
  }
}

async function createRemoteFolder() {
  if (!props.selectedSerial) return;
  try {
    const msg = await fsApi.mkdirRemote(
      props.selectedSerial,
      remotePath.value,
      remoteNewFolderName.value,
    );
    toast.success(msg);
    remoteCreatingFolder.value = false;
    remoteNewFolderName.value = "";
    await loadRemoteDir(remotePath.value);
  } catch (err) {
    toast.error(String(err));
  }
}

async function submitRemoteRename(oldName: string) {
  if (!props.selectedSerial) return;
  try {
    const msg = await fsApi.renameRemote(
      props.selectedSerial,
      joinRemote(remotePath.value, oldName),
      remoteRenameValue.value,
    );
    toast.success(msg);
    remoteRenamingName.value = null;
    await loadRemoteDir(remotePath.value);
  } catch (err) {
    toast.error(String(err));
  }
}

async function deleteRemoteItem(name: string) {
  if (!props.selectedSerial) return;
  const full = joinRemote(remotePath.value, name);
  transferring.value = true;
  try {
    const log = await fsApi.removeRemote(props.selectedSerial, full);
    toast.success(log);
    confirmDeleteName.value = null;
    await loadRemoteDir(remotePath.value);
  } catch (err) {
    toast.error(`删除失败: ${err}`);
  } finally {
    transferring.value = false;
  }
}

onMounted(() => {
  void loadLocalDir();
  if (props.selectedSerial) {
    void loadRemoteDir(remotePath.value);
  }
});

watch(
  () => [props.selectedSerial, props.refreshToken] as const,
  () => {
    void loadRemoteDir(remotePath.value);
  },
);

watch(
  () => props.dropToken,
  () => {
    if (props.droppedFilePaths.length > 0) {
      void pushToPhone(props.droppedFilePaths);
    }
  },
);
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-3">
    <Card class="p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <span class="text-xs font-semibold">传输目标手机:</span>
          <Select
            v-if="onlineDevices.length > 0"
            :model-value="selectedSerial"
            :options="deviceOptions"
            @update:model-value="(v) => emit('selectDevice', v)"
          />
          <Badge v-else variant="warning">暂无在线设备</Badge>
          <Badge v-if="transferring" variant="info">正在传输中...</Badge>
        </div>

        <span class="text-[11px] text-muted-foreground">
          支持直接从 Windows 资源管理器拖入文件/文件夹上传到当前手机目录
        </span>
      </div>
    </Card>

    <div class="grid min-h-0 flex-1 grid-cols-2 gap-3">
      <!-- 左侧 Windows 本地目录 -->
      <Card class="flex min-h-0 min-w-0 flex-col p-3">
        <div class="mb-2 flex items-center justify-between gap-2">
          <span class="text-xs font-semibold">Windows 本地目录</span>
          <div class="flex items-center gap-1.5">
            <Button
              variant="outline"
              size="sm"
              @click="
                localCreatingFolder = !localCreatingFolder;
                localNewFolderName = '';
              "
            >
              <FolderPlus class="size-3.5" />
              新建文件夹
            </Button>
            <Button
              size="sm"
              :disabled="
                !selectedSerial || selectedLocalPaths.size === 0 || transferring
              "
              @click="pushToPhone(Array.from(selectedLocalPaths))"
            >
              推送所选 ({{ selectedLocalPaths.size }})
              <ArrowRight class="size-3.5" />
            </Button>
          </div>
        </div>

        <div
          v-if="localCreatingFolder"
          class="mb-2 flex items-center gap-1.5 rounded-md border border-border bg-muted/40 p-1.5"
        >
          <Input
            v-model="localNewFolderName"
            placeholder="输入新文件夹名称..."
            class="h-7 flex-1"
            @enter="createLocalFolder"
          />
          <Button size="xs" @click="createLocalFolder">创建</Button>
          <Button
            variant="ghost"
            size="xs"
            @click="localCreatingFolder = false"
          >
            取消
          </Button>
        </div>

        <div class="mb-2 flex flex-wrap gap-1">
          <Button
            v-for="root in localRoots"
            :key="root.path"
            variant="secondary"
            size="xs"
            @click="loadLocalDir(root.path)"
          >
            {{ root.label }}
          </Button>
        </div>

        <div class="mb-2 flex gap-1.5">
          <Button
            variant="outline"
            size="sm"
            :disabled="!localParentPath"
            @click="localParentPath && loadLocalDir(localParentPath)"
          >
            <ArrowUp class="size-3.5" />
            上级
          </Button>
          <Input
            v-model="localInputPath"
            placeholder="本地 Windows 路径"
            class="flex-1"
            @enter="loadLocalDir(localInputPath)"
          />
          <Button variant="outline" size="sm" @click="loadLocalDir(localInputPath)">
            前往
          </Button>
          <Button
            variant="outline"
            size="icon"
            :disabled="localLoading"
            @click="loadLocalDir(localPath)"
          >
            <RefreshCw :class="['size-3.5', localLoading ? 'animate-spin' : '']" />
          </Button>
        </div>

        <div
          v-if="localError"
          class="mb-2 flex items-center gap-1.5 rounded border border-destructive/40 bg-destructive/10 px-2.5 py-1.5 text-xs text-destructive"
        >
          <AlertCircle class="size-3.5 shrink-0" />
          <span>{{ localError }}</span>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto rounded-md border border-border">
          <table class="w-full border-collapse text-xs">
            <thead class="sticky top-0 z-10 border-b border-border bg-muted/90 backdrop-blur">
              <tr>
                <th class="w-8 px-2.5 py-2 text-left">
                  <input
                    type="checkbox"
                    :checked="allLocalSelected"
                    class="cursor-pointer accent-primary"
                    @change="toggleLocalAll"
                  />
                </th>
                <th class="px-2 py-2 text-left font-medium">名称</th>
                <th class="w-20 px-2 py-2 text-left font-medium">大小</th>
                <th class="w-28 px-2.5 py-2 text-right font-medium">操作</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-border/60">
              <tr v-if="localEntries.length === 0">
                <td colspan="4" class="py-10 text-center text-muted-foreground">
                  {{ localLoading ? "加载中..." : "当前目录为空" }}
                </td>
              </tr>
              <tr
                v-for="entry in localEntries"
                :key="entry.path"
                class="hover:bg-accent/40 transition-colors"
              >
                <td class="px-2.5 py-1.5">
                  <input
                    type="checkbox"
                    :checked="selectedLocalPaths.has(entry.path)"
                    class="cursor-pointer accent-primary"
                    @change="toggleLocalItem(entry.path)"
                  />
                </td>
                <td class="max-w-0 truncate px-2 py-1.5">
                  <div
                    v-if="localRenamingPath === entry.path"
                    class="flex items-center gap-1"
                  >
                    <Input
                      v-model="localRenameValue"
                      class="h-6 text-xs"
                      @enter="submitLocalRename(entry.path)"
                    />
                    <Button
                      variant="ghost"
                      size="icon"
                      class="h-6 w-6 text-emerald-600"
                      @click="submitLocalRename(entry.path)"
                    >
                      <Check class="size-3" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      class="h-6 w-6"
                      @click="localRenamingPath = null"
                    >
                      <X class="size-3" />
                    </Button>
                  </div>
                  <button
                    v-else-if="entry.is_dir"
                    type="button"
                    class="inline-flex max-w-full items-center gap-1.5 truncate font-medium hover:underline cursor-pointer"
                    @click="loadLocalDir(entry.path)"
                  >
                    <Folder class="size-3.5 shrink-0 fill-amber-400/80 text-amber-500" />
                    <span class="truncate">{{ entry.name }}</span>
                  </button>
                  <span v-else class="inline-flex max-w-full items-center gap-1.5 truncate">
                    <File class="size-3.5 shrink-0 text-muted-foreground" />
                    <span class="truncate">{{ entry.name }}</span>
                  </span>
                </td>
                <td class="px-2 py-1.5 text-muted-foreground">
                  {{ entry.size_label }}
                </td>
                <td class="px-2.5 py-1.5 text-right">
                  <div class="inline-flex items-center gap-0.5">
                    <Button
                      variant="ghost"
                      size="icon"
                      class="h-6 w-6"
                      title="重命名"
                      @click="
                        localRenamingPath = entry.path;
                        localRenameValue = entry.name;
                      "
                    >
                      <Pencil class="size-3" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="xs"
                      :disabled="!selectedSerial || transferring"
                      @click="pushToPhone([entry.path])"
                    >
                      推送
                      <ArrowRight class="size-3" />
                    </Button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </Card>

      <!-- 右侧 Android 手机目录 -->
      <Card class="flex min-h-0 min-w-0 flex-col p-3">
        <div class="mb-2 flex items-center justify-between gap-2">
          <span class="text-xs font-semibold">Android 手机目录</span>
          <div class="flex items-center gap-1.5">
            <Button
              variant="outline"
              size="sm"
              :disabled="!selectedSerial"
              @click="
                remoteCreatingFolder = !remoteCreatingFolder;
                remoteNewFolderName = '';
              "
            >
              <FolderPlus class="size-3.5" />
              新建文件夹
            </Button>
            <Button
              size="sm"
              :disabled="
                !selectedSerial || selectedRemoteNames.size === 0 || transferring
              "
              @click="
                pullToWindows(
                  Array.from(selectedRemoteNames).map((name) =>
                    joinRemote(remotePath, name),
                  ),
                )
              "
            >
              <ArrowLeft class="size-3.5" />
              拉取所选 ({{ selectedRemoteNames.size }})
            </Button>
          </div>
        </div>

        <div
          v-if="remoteCreatingFolder"
          class="mb-2 flex items-center gap-1.5 rounded-md border border-border bg-muted/40 p-1.5"
        >
          <Input
            v-model="remoteNewFolderName"
            placeholder="输入手机新文件夹名称..."
            class="h-7 flex-1"
            @enter="createRemoteFolder"
          />
          <Button size="xs" @click="createRemoteFolder">创建</Button>
          <Button
            variant="ghost"
            size="xs"
            @click="remoteCreatingFolder = false"
          >
            取消
          </Button>
        </div>

        <div class="mb-2 flex flex-wrap gap-1">
          <Button
            v-for="q in QUICK_REMOTE_PATHS"
            :key="q.path"
            variant="secondary"
            size="xs"
            :disabled="!selectedSerial"
            @click="loadRemoteDir(q.path)"
          >
            {{ q.label }}
          </Button>
        </div>

        <div class="mb-2 flex gap-1.5">
          <Button
            variant="outline"
            size="sm"
            :disabled="!selectedSerial || remotePath === '/'"
            @click="loadRemoteDir(remoteParentPath)"
          >
            <ArrowUp class="size-3.5" />
            上级
          </Button>
          <Input
            v-model="remoteInputPath"
            placeholder="手机目录路径，例如 /sdcard/Download"
            :disabled="!selectedSerial"
            class="flex-1"
            @enter="loadRemoteDir(remoteInputPath)"
          />
          <Button
            variant="outline"
            size="sm"
            :disabled="!selectedSerial"
            @click="loadRemoteDir(remoteInputPath)"
          >
            前往
          </Button>
          <Button
            variant="outline"
            size="icon"
            :disabled="!selectedSerial || remoteLoading"
            @click="loadRemoteDir(remotePath)"
          >
            <RefreshCw :class="['size-3.5', remoteLoading ? 'animate-spin' : '']" />
          </Button>
        </div>

        <div
          v-if="remoteError"
          class="mb-2 flex items-center gap-1.5 rounded border border-destructive/40 bg-destructive/10 px-2.5 py-1.5 text-xs text-destructive"
        >
          <AlertCircle class="size-3.5 shrink-0" />
          <span>{{ remoteError }}</span>
        </div>

        <div
          v-if="!selectedSerial"
          class="flex flex-1 items-center justify-center rounded-md border border-dashed border-border text-xs text-muted-foreground"
        >
          请先在设备管理或顶部选择一台在线手机
        </div>

        <div
          v-else
          class="min-h-0 flex-1 overflow-y-auto rounded-md border border-border"
        >
          <table class="w-full border-collapse text-xs">
            <thead class="sticky top-0 z-10 border-b border-border bg-muted/90 backdrop-blur">
              <tr>
                <th class="w-8 px-2.5 py-2 text-left">
                  <input
                    type="checkbox"
                    :checked="allRemoteSelected"
                    class="cursor-pointer accent-primary"
                    @change="toggleRemoteAll"
                  />
                </th>
                <th class="px-2 py-2 text-left font-medium">名称</th>
                <th class="w-20 px-2 py-2 text-left font-medium">大小</th>
                <th class="w-36 px-2.5 py-2 text-right font-medium">操作</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-border/60">
              <tr v-if="remoteEntries.length === 0">
                <td colspan="4" class="py-10 text-center text-muted-foreground">
                  {{ remoteLoading ? "读取中..." : "当前目录为空" }}
                </td>
              </tr>
              <tr
                v-for="entry in remoteEntries"
                :key="entry.name"
                class="hover:bg-accent/40 transition-colors"
              >
                <td class="px-2.5 py-1.5">
                  <input
                    type="checkbox"
                    :checked="selectedRemoteNames.has(entry.name)"
                    class="cursor-pointer accent-primary"
                    @change="toggleRemoteItem(entry.name)"
                  />
                </td>
                <td class="max-w-0 truncate px-2 py-1.5">
                  <div
                    v-if="remoteRenamingName === entry.name"
                    class="flex items-center gap-1"
                  >
                    <Input
                      v-model="remoteRenameValue"
                      class="h-6 text-xs"
                      @enter="submitRemoteRename(entry.name)"
                    />
                    <Button
                      variant="ghost"
                      size="icon"
                      class="h-6 w-6 text-emerald-600"
                      @click="submitRemoteRename(entry.name)"
                    >
                      <Check class="size-3" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      class="h-6 w-6"
                      @click="remoteRenamingName = null"
                    >
                      <X class="size-3" />
                    </Button>
                  </div>
                  <button
                    v-else-if="entry.is_dir || entry.is_symlink"
                    type="button"
                    class="inline-flex max-w-full items-center gap-1.5 truncate font-medium hover:underline cursor-pointer"
                    @click="loadRemoteDir(joinRemote(remotePath, entry.name))"
                  >
                    <Link2
                      v-if="entry.is_symlink"
                      class="size-3.5 shrink-0 text-cyan-500"
                    />
                    <Folder
                      v-else
                      class="size-3.5 shrink-0 fill-amber-400/80 text-amber-500"
                    />
                    <span class="truncate">{{ entry.name }}</span>
                  </button>
                  <span v-else class="inline-flex max-w-full items-center gap-1.5 truncate">
                    <File class="size-3.5 shrink-0 text-muted-foreground" />
                    <span class="truncate">{{ entry.name }}</span>
                  </span>
                </td>
                <td class="px-2 py-1.5 text-muted-foreground">
                  {{
                    entry.is_dir
                      ? "文件夹"
                      : entry.is_symlink
                        ? "链接"
                        : `${entry.size} B`
                  }}
                </td>
                <td class="px-2.5 py-1.5 text-right">
                  <div class="inline-flex items-center gap-0.5">
                    <Button
                      variant="ghost"
                      size="icon"
                      class="h-6 w-6"
                      title="重命名"
                      @click="
                        remoteRenamingName = entry.name;
                        remoteRenameValue = entry.name;
                      "
                    >
                      <Pencil class="size-3" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="xs"
                      :disabled="transferring"
                      @click="pullToWindows([joinRemote(remotePath, entry.name)])"
                    >
                      <ArrowLeft class="size-3" />
                      拉取
                    </Button>
                    <template v-if="confirmDeleteName === entry.name">
                      <Button
                        variant="destructive"
                        size="xs"
                        :disabled="transferring"
                        @click="deleteRemoteItem(entry.name)"
                      >
                        确认
                      </Button>
                      <Button
                        variant="ghost"
                        size="xs"
                        @click="confirmDeleteName = null"
                      >
                        取消
                      </Button>
                    </template>
                    <Button
                      v-else
                      variant="ghost"
                      size="icon"
                      class="h-6 w-6 text-destructive hover:text-destructive"
                      title="删除"
                      @click="confirmDeleteName = entry.name"
                    >
                      <Trash2 class="size-3" />
                    </Button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </Card>
    </div>
  </div>
</template>
