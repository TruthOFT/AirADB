<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  Activity,
  Copy,
  Crosshair,
  Download,
  FileCode2,
  Globe,
  Layers,
  Pause,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Shield,
  Skull,
  Terminal,
  Trash2,
  Upload,
} from "lucide-vue-next";
import { reApi } from "@/api";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import Card from "@/components/ui/Card.vue";
import Input from "@/components/ui/Input.vue";
import {
  resolveSnippetCommand,
  useCommandSnippets,
  type CommandSnippet,
} from "@/composables/useCommandSnippets";
import { toast } from "@/composables/useToast";
import type {
  DebugEnvInfo,
  FridaStatus,
  LogcatBatchPayload,
  PortRule,
  ProcessItem,
} from "@/types";

const props = defineProps<{
  selectedSerial: string | null;
  jumpLogcatPid: number | null;
  jumpToken: number;
}>();

type SubTab = "logcat" | "ports_frida" | "snippets" | "env_proxy";
const subTab = ref<SubTab>("logcat");

// === 1. Logcat ===
const logSessionId = ref<number | null>(null);
const logPaused = ref(false);
const logLines = ref<string[]>([]);
const minLevel = ref<"V" | "D" | "I" | "W" | "E">("V");
const pidFilter = ref("");
const textFilter = ref("");
const logBoxRef = ref<HTMLElement | null>(null);
let unlistenLogcat: UnlistenFn | null = null;

const LEVEL_RANK: Record<string, number> = {
  V: 0,
  D: 1,
  I: 2,
  W: 3,
  E: 4,
  F: 5,
};

function lineLevel(line: string): string {
  // 匹配 logcat -v time 格式: `MM-DD HH:MM:SS.mmm V/Tag( 1234): ...`
  const m = line.match(/\s([VDIWEF])\//);
  return m ? m[1] : "I";
}

function linePid(line: string): string | null {
  const m = line.match(/\(\s*(\d+)\):/);
  return m ? m[1] : null;
}

const filteredLogs = computed(() => {
  const minRank = LEVEL_RANK[minLevel.value] ?? 0;
  const pidQ = pidFilter.value.trim();
  const txtQ = textFilter.value.trim().toLowerCase();

  return logLines.value.filter((line) => {
    const lvl = lineLevel(line);
    if ((LEVEL_RANK[lvl] ?? 0) < minRank) return false;
    if (pidQ) {
      const pid = linePid(line);
      if (pid !== pidQ && !line.includes(`(${pidQ})`)) return false;
    }
    if (txtQ && !line.toLowerCase().includes(txtQ)) return false;
    return true;
  });
});

function lineClass(line: string): string {
  const lvl = lineLevel(line);
  if (lvl === "E" || lvl === "F") return "text-red-400";
  if (lvl === "W") return "text-amber-400";
  if (lvl === "I") return "text-emerald-400";
  if (lvl === "D") return "text-sky-400";
  return "text-slate-300";
}

async function startLogcat() {
  if (!props.selectedSerial) {
    toast.warning("请先选择一台在线设备");
    return;
  }
  try {
    logPaused.value = false;
    logSessionId.value = await reApi.logcatStart(props.selectedSerial);
  } catch (err) {
    toast.error(String(err));
  }
}

async function stopLogcat() {
  try {
    await reApi.logcatStop();
    logSessionId.value = null;
  } catch (err) {
    toast.error(String(err));
  }
}

async function exportLogcat() {
  if (filteredLogs.value.length === 0) {
    toast.warning("当前没有可导出的日志");
    return;
  }
  try {
    const saved = await reApi.logcatExport(filteredLogs.value);
    toast.success(`已导出日志到: ${saved}`);
  } catch (err) {
    toast.error(String(err));
  }
}

// === 2. 端口转发 / Frida / 进程 SO ===
const portRules = ref<PortRule[]>([]);
const newDirection = ref<"forward" | "reverse">("forward");
const newLocalPort = ref("tcp:27042");
const newRemotePort = ref("tcp:27042");

const fridaStatus = ref<FridaStatus | null>(null);
const fridaBinInput = ref("/data/local/tmp/frida-server");

const ceStatus = ref<FridaStatus | null>(null);
const ceBinInput = ref("/data/local/tmp/ceserver");
const cePortInput = ref("52736");

const processes = ref<ProcessItem[]>([]);
const procFilter = ref("");
const selectedProc = ref<ProcessItem | null>(null);
const soFilter = ref("");
const soList = ref<string[]>([]);
const soError = ref<string | null>(null);
const loadingProcs = ref(false);
const loadingSo = ref(false);

const filteredProcesses = computed(() => {
  const q = procFilter.value.trim().toLowerCase();
  if (!q) return processes.value.slice(0, 180);
  return processes.value
    .filter((p) => p.name.toLowerCase().includes(q) || String(p.pid).includes(q))
    .slice(0, 180);
});

function parsedCePort(): number {
  const n = Number.parseInt(cePortInput.value.trim(), 10);
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? n : 52736;
}

async function refreshPortsAndFrida() {
  if (!props.selectedSerial) return;
  try {
    const [rules, frida, ce] = await Promise.all([
      reApi.listPorts(props.selectedSerial),
      reApi.fridaStatus(props.selectedSerial),
      reApi.ceStatus(props.selectedSerial, parsedCePort()),
    ]);
    portRules.value = rules;
    fridaStatus.value = frida;
    if (frida.binaries.length > 0 && fridaBinInput.value === "/data/local/tmp/frida-server") {
      fridaBinInput.value = frida.binaries[0];
    }
    ceStatus.value = ce;
    if (ce.binaries.length > 0 && ceBinInput.value === "/data/local/tmp/ceserver") {
      ceBinInput.value = ce.binaries[0];
    }
  } catch (err) {
    toast.error(String(err));
  }
}

async function addPort(dir = newDirection.value, loc = newLocalPort.value, rem = newRemotePort.value) {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.addPort(props.selectedSerial, dir, loc, rem);
    toast.success(msg);
    await refreshPortsAndFrida();
  } catch (err) {
    toast.error(String(err));
  }
}

async function removePort(rule: PortRule) {
  if (!props.selectedSerial) return;
  try {
    const target = rule.direction === "forward" ? rule.local : rule.remote;
    const msg = await reApi.removePort(props.selectedSerial, rule.direction, target);
    toast.success(msg);
    await refreshPortsAndFrida();
  } catch (err) {
    toast.error(String(err));
  }
}

async function clearAllPorts() {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.clearPorts(props.selectedSerial);
    toast.success(msg);
    await refreshPortsAndFrida();
  } catch (err) {
    toast.error(String(err));
  }
}

async function loadProcesses() {
  if (!props.selectedSerial) return;
  loadingProcs.value = true;
  try {
    processes.value = await reApi.listProcesses(props.selectedSerial);
  } catch (err) {
    toast.error(String(err));
  } finally {
    loadingProcs.value = false;
  }
}

async function inspectSo(proc: ProcessItem) {
  selectedProc.value = proc;
  soError.value = null;
  soList.value = [];
  if (!props.selectedSerial) return;
  loadingSo.value = true;
  try {
    soList.value = await reApi.listProcessSo(
      props.selectedSerial,
      proc.pid,
      soFilter.value,
    );
  } catch (err) {
    soError.value = String(err);
  } finally {
    loadingSo.value = false;
  }
}

async function killProc(pid: number) {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.killProcess(props.selectedSerial, pid);
    toast.success(msg);
    await loadProcesses();
  } catch (err) {
    toast.error(String(err));
  }
}

async function pushFrida() {
  if (!props.selectedSerial) return;
  try {
    const dest = await reApi.fridaPush(props.selectedSerial);
    if (dest) {
      fridaBinInput.value = dest;
      toast.success(`已推送并赋予执行权限: ${dest}`);
      await refreshPortsAndFrida();
    }
  } catch (err) {
    toast.error(String(err));
  }
}

async function startFrida() {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.fridaStart(props.selectedSerial, fridaBinInput.value);
    toast.success(msg);
    window.setTimeout(() => void refreshPortsAndFrida(), 500);
  } catch (err) {
    toast.error(String(err));
  }
}

async function stopFrida() {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.fridaStop(props.selectedSerial);
    toast.success(msg);
    await refreshPortsAndFrida();
  } catch (err) {
    toast.error(String(err));
  }
}

async function pushCe() {
  if (!props.selectedSerial) return;
  try {
    const dest = await reApi.cePush(props.selectedSerial);
    if (dest) {
      ceBinInput.value = dest;
      toast.success(`已推送并赋予执行权限: ${dest}`);
      await refreshPortsAndFrida();
    }
  } catch (err) {
    toast.error(String(err));
  }
}

async function startCe() {
  if (!props.selectedSerial) return;
  const port = Number.parseInt(cePortInput.value.trim(), 10);
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    toast.error("CE 端口无效（需为 1-65535）");
    return;
  }
  try {
    const msg = await reApi.ceStart(props.selectedSerial, ceBinInput.value, port);
    toast.success(msg);
    window.setTimeout(() => void refreshPortsAndFrida(), 500);
  } catch (err) {
    toast.error(String(err));
  }
}

async function stopCe() {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.ceStop(props.selectedSerial);
    toast.success(msg);
    await refreshPortsAndFrida();
  } catch (err) {
    toast.error(String(err));
  }
}

// === 3. 环境摘要 / 抓包代理 / 调试开关 ===
const envInfo = ref<DebugEnvInfo | null>(null);
const proxyInput = ref("");

async function refreshEnv() {
  if (!props.selectedSerial) return;
  try {
    const info = await reApi.getDebugEnv(props.selectedSerial);
    envInfo.value = info;
    if (!proxyInput.value && info.local_pc_ip) {
      proxyInput.value = `${info.local_pc_ip}:8888`;
    }
  } catch (err) {
    toast.error(String(err));
  }
}

async function applyProxy(addr: string) {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.setProxy(props.selectedSerial, addr);
    toast.success(msg);
    await refreshEnv();
  } catch (err) {
    toast.error(String(err));
  }
}

async function toggleFlag(kind: "layout" | "touches", enable: boolean) {
  if (!props.selectedSerial) return;
  try {
    const msg = await reApi.toggleDevFlag(props.selectedSerial, kind, enable);
    toast.success(msg);
  } catch (err) {
    toast.error(String(err));
  }
}

// === 4. 常用指令快捷卡片 ===
const { snippets, addSnippet, removeSnippet, resetDefaults } =
  useCommandSnippets();
const snippetPkg = ref("");
const snippetFilter = ref("");
const fetchingPkg = ref(false);
const runningSnippetId = ref<string | null>(null);
const snippetOutput = ref("");
const lastSnippetCmd = ref("");
const showNewSnippet = ref(false);
const newSnippetTitle = ref("");
const newSnippetCategory = ref("自定义");
const newSnippetCmd = ref("shell ");
const newSnippetDesc = ref("");

const filteredSnippets = computed(() => {
  const q = snippetFilter.value.trim().toLowerCase();
  if (!q) return snippets.value;
  return snippets.value.filter(
    (s) =>
      s.title.toLowerCase().includes(q) ||
      s.category.toLowerCase().includes(q) ||
      s.command.toLowerCase().includes(q) ||
      (s.description ?? "").toLowerCase().includes(q),
  );
});

async function fillForegroundPkg() {
  if (!props.selectedSerial) {
    toast.warning("请先连接设备");
    return;
  }
  fetchingPkg.value = true;
  try {
    const fg = await reApi.getForeground(props.selectedSerial);
    snippetPkg.value = fg.package_name;
    toast.success(`已填入前台包名: ${fg.package_name}`);
  } catch (err) {
    toast.error(String(err));
  } finally {
    fetchingPkg.value = false;
  }
}

function previewSnippetCmd(item: CommandSnippet): string {
  return resolveSnippetCommand(
    item.command,
    snippetPkg.value || "{pkg}",
    props.selectedSerial,
  );
}

async function executeSnippet(item: CommandSnippet) {
  if (!props.selectedSerial) {
    toast.warning("请先选择在线设备");
    return;
  }
  if (item.command.includes("{pkg}") && !snippetPkg.value.trim()) {
    toast.warning("该指令需要 {pkg} 包名，请先输入或点击「抓取前台包名」");
    return;
  }
  const resolved = resolveSnippetCommand(
    item.command,
    snippetPkg.value,
    props.selectedSerial,
  );
  runningSnippetId.value = item.id;
  lastSnippetCmd.value = `adb -s ${props.selectedSerial} ${resolved}`;
  try {
    snippetOutput.value = await reApi.runSnippet(props.selectedSerial, resolved);
  } catch (err) {
    snippetOutput.value = `[Error] ${String(err)}`;
    toast.error(String(err));
  } finally {
    runningSnippetId.value = null;
  }
}

async function copySnippetCmd(item: CommandSnippet) {
  const resolved = resolveSnippetCommand(
    item.command,
    snippetPkg.value || "{pkg}",
    props.selectedSerial || "{serial}",
  );
  const full = `adb -s ${props.selectedSerial ?? "<serial>"} ${resolved}`;
  try {
    await navigator.clipboard.writeText(full);
    toast.success("已复制完整 ADB 命令");
  } catch {
    toast.error("复制失败");
  }
}

async function copySnippetOutput() {
  if (!snippetOutput.value) return;
  try {
    await navigator.clipboard.writeText(snippetOutput.value);
    toast.success("已复制输出结果");
  } catch {
    toast.error("复制失败");
  }
}

function createCustomSnippet() {
  if (!newSnippetTitle.value.trim() || !newSnippetCmd.value.trim()) {
    toast.warning("请填写卡片标题和指令内容");
    return;
  }
  addSnippet({
    title: newSnippetTitle.value,
    category: newSnippetCategory.value,
    command: newSnippetCmd.value,
    description: newSnippetDesc.value,
  });
  newSnippetTitle.value = "";
  newSnippetCmd.value = "shell ";
  newSnippetDesc.value = "";
  showNewSnippet.value = false;
  toast.success("已添加快捷指令卡片");
}

watch(
  () => props.jumpToken,
  () => {
    if (props.jumpLogcatPid !== null) {
      pidFilter.value = String(props.jumpLogcatPid);
      subTab.value = "logcat";
      if (logSessionId.value === null && props.selectedSerial) {
        void startLogcat();
      }
    }
  },
);

watch(
  () => props.selectedSerial,
  () => {
    if (logSessionId.value !== null) {
      void stopLogcat();
    }
    if (props.selectedSerial) {
      void refreshPortsAndFrida();
      void refreshEnv();
    }
  },
);

onMounted(async () => {
  unlistenLogcat = await listen<LogcatBatchPayload>("logcat-batch", (ev) => {
    if (ev.payload.session_id !== logSessionId.value || logPaused.value) return;
    logLines.value.push(...ev.payload.lines);
    if (logLines.value.length > 2000) {
      logLines.value = logLines.value.slice(-2000);
    }
    void nextTick(() => {
      if (logBoxRef.value) {
        logBoxRef.value.scrollTop = logBoxRef.value.scrollHeight;
      }
    });
  });

  if (props.selectedSerial) {
    await Promise.all([refreshPortsAndFrida(), refreshEnv()]);
  }
});

onUnmounted(() => {
  unlistenLogcat?.();
  void stopLogcat();
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-3">
    <!-- 顶部子标签页切换 -->
    <Card class="flex flex-wrap items-center justify-between gap-2 p-2.5">
      <div class="inline-flex rounded-lg border border-border bg-muted/50 p-0.5">
        <button
          type="button"
          :class="[
            'inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-all cursor-pointer',
            subTab === 'logcat'
              ? 'bg-background text-foreground shadow-xs'
              : 'text-muted-foreground hover:text-foreground',
          ]"
          @click="subTab = 'logcat'"
        >
          <Activity class="size-3.5" />
          Logcat 实时日志
        </button>
        <button
          type="button"
          :class="[
            'inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-all cursor-pointer',
            subTab === 'ports_frida'
              ? 'bg-background text-foreground shadow-xs'
              : 'text-muted-foreground hover:text-foreground',
          ]"
          @click="subTab = 'ports_frida'"
        >
          <FileCode2 class="size-3.5" />
          端口转发 & Frida / CE / 进程
        </button>
        <button
          type="button"
          :class="[
            'inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-all cursor-pointer',
            subTab === 'snippets'
              ? 'bg-background text-foreground shadow-xs'
              : 'text-muted-foreground hover:text-foreground',
          ]"
          @click="subTab = 'snippets'"
        >
          <Terminal class="size-3.5" />
          常用指令卡片
        </button>
        <button
          type="button"
          :class="[
            'inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-all cursor-pointer',
            subTab === 'env_proxy'
              ? 'bg-background text-foreground shadow-xs'
              : 'text-muted-foreground hover:text-foreground',
          ]"
          @click="subTab = 'env_proxy'"
        >
          <Globe class="size-3.5" />
          抓包代理 & 环境开关
        </button>
      </div>

      <div class="flex items-center gap-2 text-xs">
        <Badge v-if="!selectedSerial" variant="warning">请先连接设备</Badge>
        <Badge v-else variant="info">当前设备: {{ selectedSerial }}</Badge>
      </div>
    </Card>

    <!-- 子标签 1: Logcat -->
    <Card
      v-if="subTab === 'logcat'"
      class="flex min-h-0 flex-1 flex-col gap-2.5 p-3"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-1.5">
          <Button
            v-if="logSessionId === null"
            size="sm"
            :disabled="!selectedSerial"
            @click="startLogcat"
          >
            <Play class="size-3.5" />
            开始监听
          </Button>
          <Button
            v-else
            variant="destructive"
            size="sm"
            @click="stopLogcat"
          >
            停止
          </Button>

          <Button
            variant="outline"
            size="sm"
            :disabled="logSessionId === null"
            @click="logPaused = !logPaused"
          >
            <Pause class="size-3.5" />
            {{ logPaused ? "恢复滚动" : "暂停" }}
          </Button>
          <Button variant="outline" size="sm" @click="logLines = []">
            <Trash2 class="size-3.5" />
            清空
          </Button>
          <Button variant="secondary" size="sm" @click="exportLogcat">
            <Download class="size-3.5" />
            导出 .log
          </Button>
        </div>

        <div class="inline-flex rounded-md border border-border bg-muted/40 p-0.5">
          <button
            v-for="lvl in (['V', 'D', 'I', 'W', 'E'] as const)"
            :key="lvl"
            type="button"
            :class="[
              'rounded px-2 py-0.5 text-[11px] font-semibold transition-colors cursor-pointer',
              minLevel === lvl
                ? 'bg-primary text-primary-foreground'
                : 'text-muted-foreground hover:text-foreground',
            ]"
            @click="minLevel = lvl"
          >
            {{ lvl }}
          </button>
        </div>
      </div>

      <div class="flex flex-wrap gap-2">
        <Input
          v-model="pidFilter"
          placeholder="按 PID 过滤（如 12345）"
          class="w-40 font-mono"
        />
        <div class="relative flex-1 min-w-[200px]">
          <Search class="pointer-events-none absolute left-2.5 top-2 size-3.5 text-muted-foreground" />
          <Input
            v-model="textFilter"
            placeholder="按 Tag 或关键字实时过滤..."
            class="pl-8"
          />
        </div>
      </div>

      <div
        ref="logBoxRef"
        class="min-h-0 flex-1 overflow-y-auto rounded-md border border-border bg-[#0b101b] p-2.5 font-mono text-[11.5px] leading-relaxed select-text"
      >
        <div v-if="filteredLogs.length === 0" class="text-slate-400">
          {{
            logSessionId === null
              ? "点击「开始监听」实时接收手机 Logcat 日志（支持级别、PID 与关键字过滤）"
              : "暂无匹配当前过滤条件的日志..."
          }}
        </div>
        <div
          v-for="(line, i) in filteredLogs"
          :key="i"
          :class="['break-all', lineClass(line)]"
        >
          {{ line }}
        </div>
      </div>
    </Card>

    <!-- 子标签 2: 端口转发 + Frida + 进程 SO -->
    <div
      v-else-if="subTab === 'ports_frida'"
      class="grid min-h-0 flex-1 grid-cols-1 gap-3 lg:grid-cols-12"
    >
      <div class="flex min-h-0 flex-col gap-3 overflow-y-auto pr-0.5 lg:col-span-5">
        <Card class="p-3.5">
          <div class="mb-2.5 flex items-center justify-between">
            <span class="text-xs font-semibold">端口转发 (forward / reverse)</span>
            <div class="flex gap-1">
              <Button
                variant="secondary"
                size="xs"
                :disabled="!selectedSerial"
                @click="addPort('forward', 'tcp:27042', 'tcp:27042')"
              >
                + Frida 27042
              </Button>
              <Button
                variant="secondary"
                size="xs"
                :disabled="!selectedSerial"
                @click="addPort('forward', `tcp:${parsedCePort()}`, `tcp:${parsedCePort()}`)"
              >
                + CE {{ parsedCePort() }}
              </Button>
              <Button
                variant="ghost"
                size="xs"
                :disabled="!selectedSerial || portRules.length === 0"
                @click="clearAllPorts"
              >
                清空
              </Button>
            </div>
          </div>

          <div class="mb-2.5 flex flex-wrap gap-1.5">
            <Button
              :variant="newDirection === 'forward' ? 'default' : 'outline'"
              size="xs"
              @click="newDirection = 'forward'"
            >
              forward (电脑→手机)
            </Button>
            <Button
              :variant="newDirection === 'reverse' ? 'default' : 'outline'"
              size="xs"
              @click="newDirection = 'reverse'"
            >
              reverse (手机→电脑)
            </Button>
          </div>

          <div class="mb-2.5 flex gap-1.5">
            <Input v-model="newLocalPort" placeholder="本地如 tcp:27042" class="font-mono" />
            <Input v-model="newRemotePort" placeholder="手机如 tcp:27042" class="font-mono" />
            <Button size="sm" :disabled="!selectedSerial" @click="addPort()">
              <Plus class="size-3.5" />
              添加
            </Button>
          </div>

          <div class="max-h-36 overflow-y-auto rounded border border-border">
            <div
              v-if="portRules.length === 0"
              class="py-4 text-center text-[11px] text-muted-foreground"
            >
              暂无端口转发规则
            </div>
            <div
              v-for="(rule, i) in portRules"
              :key="i"
              class="flex items-center justify-between border-b border-border/50 px-2.5 py-1.5 text-[11px] last:border-b-0"
            >
              <div class="flex items-center gap-1.5 font-mono">
                <Badge :variant="rule.direction === 'forward' ? 'info' : 'warning'">
                  {{ rule.direction }}
                </Badge>
                <span>{{ rule.local }} → {{ rule.remote }}</span>
              </div>
              <Button variant="ghost" size="icon" class="h-6 w-6 text-destructive" @click="removePort(rule)">
                <Trash2 class="size-3" />
              </Button>
            </div>
          </div>
        </Card>

        <Card class="flex flex-col gap-2.5 p-3.5">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold">Frida Server 快捷管理</span>
            <Badge
              v-if="fridaStatus"
              :variant="fridaStatus.running_pids.length > 0 ? 'success' : 'secondary'"
            >
              {{
                fridaStatus.running_pids.length > 0
                  ? `运行中 (PID: ${fridaStatus.running_pids.join(',')})`
                  : "未运行"
              }}
            </Badge>
          </div>

          <Input
            v-model="fridaBinInput"
            placeholder="/data/local/tmp/frida-server"
            class="font-mono"
          />

          <div v-if="fridaStatus?.binaries.length" class="flex flex-wrap gap-1">
            <Button
              v-for="bin in fridaStatus.binaries"
              :key="bin"
              variant="secondary"
              size="xs"
              @click="fridaBinInput = bin"
            >
              {{ bin }}
            </Button>
          </div>

          <div class="flex flex-wrap gap-1.5">
            <Button size="sm" :disabled="!selectedSerial" @click="startFrida">
              <Play class="size-3.5" />
              启动 + 转发
            </Button>
            <Button variant="destructive" size="sm" :disabled="!selectedSerial" @click="stopFrida">
              停止
            </Button>
            <Button variant="outline" size="sm" :disabled="!selectedSerial" @click="pushFrida">
              <Upload class="size-3.5" />
              推送二进制
            </Button>
          </div>
        </Card>

        <Card class="flex flex-col gap-2.5 p-3.5">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold">CE Server (ceserver) 快捷管理</span>
            <Badge
              v-if="ceStatus"
              :variant="ceStatus.running_pids.length > 0 ? 'success' : 'secondary'"
            >
              {{
                ceStatus.running_pids.length > 0
                  ? `运行中 (PID: ${ceStatus.running_pids.join(',')})`
                  : "未运行"
              }}
            </Badge>
          </div>

          <div class="flex gap-1.5">
            <Input
              v-model="ceBinInput"
              placeholder="/data/local/tmp/ceserver"
              class="flex-1 font-mono"
            />
            <Input
              v-model="cePortInput"
              placeholder="52736"
              class="w-24 font-mono"
            />
          </div>

          <div v-if="ceStatus?.binaries.length" class="flex flex-wrap gap-1">
            <Button
              v-for="bin in ceStatus.binaries"
              :key="bin"
              variant="secondary"
              size="xs"
              @click="ceBinInput = bin"
            >
              {{ bin }}
            </Button>
          </div>

          <div class="flex flex-wrap gap-1.5">
            <Button size="sm" :disabled="!selectedSerial" @click="startCe">
              <Play class="size-3.5" />
              启动 + 转发
            </Button>
            <Button variant="destructive" size="sm" :disabled="!selectedSerial" @click="stopCe">
              停止
            </Button>
            <Button variant="outline" size="sm" :disabled="!selectedSerial" @click="pushCe">
              <Upload class="size-3.5" />
              推送二进制
            </Button>
          </div>

          <p class="text-[11px] text-muted-foreground">
            Windows CE 选择网络进程连接 <code class="font-mono text-foreground">127.0.0.1:{{ parsedCePort() }}</code>
          </p>
        </Card>
      </div>

      <!-- 右侧：进程与 .so 加载列表 -->
      <Card class="flex min-h-0 flex-col gap-2.5 p-3.5 lg:col-span-7">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-xs font-semibold">运行中进程 & `.so` 模块映射</span>
          <Button
            variant="outline"
            size="sm"
            :disabled="!selectedSerial || loadingProcs"
            @click="loadProcesses"
          >
            <RefreshCw :class="['size-3.5', loadingProcs ? 'animate-spin' : '']" />
            刷新进程
          </Button>
        </div>

        <div class="flex gap-2">
          <Input
            v-model="procFilter"
            placeholder="过滤进程名或 PID..."
            class="flex-1"
          />
          <Input
            v-model="soFilter"
            placeholder=".so 过滤关键字（如 il2cpp、ssl）"
            class="w-56"
          />
        </div>

        <div class="grid min-h-0 flex-1 grid-cols-1 gap-2.5 md:grid-cols-2">
          <div class="min-h-0 overflow-y-auto rounded-md border border-border">
            <div
              v-if="processes.length === 0"
              class="py-10 text-center text-xs text-muted-foreground"
            >
              点击右上角「刷新进程」加载手机进程
            </div>
            <div
              v-for="proc in filteredProcesses"
              :key="proc.pid"
              :class="[
                'flex items-center justify-between border-b border-border/50 px-2.5 py-1.5 text-[11px] transition-colors last:border-b-0',
                selectedProc?.pid === proc.pid ? 'bg-accent' : 'hover:bg-accent/40',
              ]"
            >
              <button
                type="button"
                class="min-w-0 flex-1 truncate text-left font-mono cursor-pointer"
                @click="inspectSo(proc)"
              >
                <span class="font-semibold text-primary">{{ proc.pid }}</span>
                <span class="ml-1.5">{{ proc.name }}</span>
              </button>
              <Button
                variant="ghost"
                size="icon"
                class="h-6 w-6 text-destructive"
                title="结束进程"
                @click="killProc(proc.pid)"
              >
                <Skull class="size-3" />
              </Button>
            </div>
          </div>

          <div class="flex min-h-0 flex-col rounded-md border border-border bg-muted/25 p-2.5">
            <div class="mb-2 flex items-center justify-between text-[11px] font-semibold">
              <span>
                {{
                  selectedProc
                    ? `PID ${selectedProc.pid} 加载的 .so (${soList.length})`
                    : "点击左侧进程查看加载的 .so"
                }}
              </span>
              <Button
                v-if="selectedProc"
                variant="ghost"
                size="xs"
                @click="inspectSo(selectedProc)"
              >
                重新过滤
              </Button>
            </div>
            <div v-if="loadingSo" class="text-xs text-muted-foreground">
              读取 /proc/pid/maps 中...
            </div>
            <div v-else-if="soError" class="text-xs text-destructive">
              {{ soError }}
            </div>
            <div v-else class="min-h-0 flex-1 overflow-y-auto font-mono text-[11px] select-text">
              <div
                v-for="so in soList"
                :key="so"
                class="truncate border-b border-border/40 py-1"
                :title="so"
              >
                {{ so }}
              </div>
            </div>
          </div>
        </div>
      </Card>
    </div>

    <!-- 子标签 3: 常用指令快捷卡片 -->
    <div
      v-else-if="subTab === 'snippets'"
      class="flex min-h-0 flex-1 flex-col gap-3"
    >
      <Card class="flex flex-wrap items-center gap-2 p-3">
        <div class="flex min-w-[240px] flex-1 items-center gap-2">
          <span class="shrink-0 text-xs font-semibold text-foreground">
            变量 <code class="rounded bg-muted px-1 py-0.5 font-mono text-[11px]">{pkg}</code>:
          </span>
          <Input
            v-model="snippetPkg"
            placeholder="填入目标包名，如 com.tencent.mm"
            class="flex-1 font-mono"
          />
          <Button
            variant="secondary"
            size="sm"
            :disabled="!selectedSerial || fetchingPkg"
            @click="fillForegroundPkg"
          >
            <Crosshair :class="['size-3.5', fetchingPkg ? 'animate-spin' : '']" />
            抓取前台包名
          </Button>
        </div>

        <div class="flex flex-wrap items-center gap-1.5">
          <Input
            v-model="snippetFilter"
            placeholder="搜索指令卡片..."
            class="w-44"
          />
          <Button
            variant="outline"
            size="sm"
            @click="showNewSnippet = !showNewSnippet"
          >
            <Plus class="size-3.5" />
            新增卡片
          </Button>
          <Button
            variant="ghost"
            size="sm"
            title="恢复默认快捷指令卡片"
            @click="resetDefaults"
          >
            <RotateCcw class="size-3.5" />
            重置默认
          </Button>
        </div>
      </Card>

      <Card v-if="showNewSnippet" class="flex flex-col gap-2.5 p-3.5">
        <div class="text-xs font-semibold">
          新建快捷指令卡片（支持 <code class="font-mono">{pkg}</code> 与 <code class="font-mono">{serial}</code> 变量）
        </div>
        <div class="grid grid-cols-1 gap-2 sm:grid-cols-4">
          <Input v-model="newSnippetTitle" placeholder="卡片名称，如 查看签名" />
          <Input v-model="newSnippetCategory" placeholder="分类，如 逆向 / 调试" />
          <Input
            v-model="newSnippetDesc"
            placeholder="简短说明（可选）"
            class="sm:col-span-2"
          />
        </div>
        <div class="flex gap-2">
          <Input
            v-model="newSnippetCmd"
            placeholder="ADB 子命令，例如 shell dumpsys package {pkg} | grep signatures"
            class="flex-1 font-mono"
            @enter="createCustomSnippet"
          />
          <Button size="sm" @click="createCustomSnippet">保存卡片</Button>
          <Button variant="ghost" size="sm" @click="showNewSnippet = false">取消</Button>
        </div>
      </Card>

      <div class="grid min-h-0 flex-1 grid-cols-1 gap-3 lg:grid-cols-12">
        <div class="grid min-h-0 content-start gap-2.5 overflow-y-auto pr-0.5 sm:grid-cols-2 lg:col-span-7">
          <Card
            v-for="item in filteredSnippets"
            :key="item.id"
            class="flex flex-col justify-between gap-2 p-3"
          >
            <div class="flex flex-col gap-1">
              <div class="flex items-center justify-between gap-2">
                <span class="truncate text-xs font-semibold">{{ item.title }}</span>
                <div class="flex shrink-0 items-center gap-1">
                  <Badge variant="secondary">{{ item.category }}</Badge>
                  <Button
                    variant="ghost"
                    size="icon"
                    class="h-6 w-6 text-muted-foreground hover:text-destructive"
                    title="删除卡片"
                    @click="removeSnippet(item.id)"
                  >
                    <Trash2 class="size-3" />
                  </Button>
                </div>
              </div>
              <p v-if="item.description" class="text-[11px] text-muted-foreground">
                {{ item.description }}
              </p>
              <code
                class="mt-0.5 break-all rounded bg-muted/60 px-2 py-1 font-mono text-[10.5px] text-foreground/90 select-text"
              >
                {{ previewSnippetCmd(item) }}
              </code>
            </div>

            <div class="flex items-center justify-end gap-1.5 pt-1">
              <Button variant="outline" size="xs" @click="copySnippetCmd(item)">
                <Copy class="size-3" />
                复制命令
              </Button>
              <Button
                size="xs"
                :disabled="!selectedSerial || runningSnippetId === item.id"
                @click="executeSnippet(item)"
              >
                <Play class="size-3" />
                {{ runningSnippetId === item.id ? "执行中..." : "立即执行" }}
              </Button>
            </div>
          </Card>
        </div>

        <Card class="flex min-h-0 flex-col gap-2 p-3.5 lg:col-span-5">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-semibold">执行输出</span>
            <div class="flex items-center gap-1">
              <Button
                variant="outline"
                size="xs"
                :disabled="!snippetOutput"
                @click="copySnippetOutput"
              >
                <Copy class="size-3" />
                复制结果
              </Button>
              <Button
                variant="ghost"
                size="xs"
                :disabled="!snippetOutput"
                @click="snippetOutput = ''; lastSnippetCmd = ''"
              >
                清空
              </Button>
            </div>
          </div>
          <div
            v-if="lastSnippetCmd"
            class="truncate rounded border border-border bg-muted/40 px-2.5 py-1 font-mono text-[10.5px] text-muted-foreground select-all"
            :title="lastSnippetCmd"
          >
            $ {{ lastSnippetCmd }}
          </div>
          <pre
            class="min-h-[200px] flex-1 overflow-auto whitespace-pre-wrap break-all rounded-md border border-border bg-[#0b101b] p-2.5 font-mono text-[11px] leading-relaxed text-slate-200 select-text"
          >{{ snippetOutput || "点击左侧任意快捷指令卡片的「立即执行」，结果会输出在这里。" }}</pre>
        </Card>
      </div>
    </div>

    <!-- 子标签 4: 抓包代理 & 环境开关 -->
    <div v-else class="grid grid-cols-1 gap-3 md:grid-cols-2">
      <Card class="flex flex-col gap-3 p-4">
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2 text-xs font-semibold">
            <Shield class="size-4 text-primary" />
            <span>调试与安全环境</span>
          </div>
          <Button variant="outline" size="xs" :disabled="!selectedSerial" @click="refreshEnv">
            <RefreshCw class="size-3" />
            刷新
          </Button>
        </div>

        <div v-if="envInfo" class="grid grid-cols-1 gap-2 text-xs">
          <div class="flex justify-between rounded border border-border px-3 py-2">
            <span class="text-muted-foreground">Root 状态</span>
            <span class="font-medium">{{ envInfo.root_status }}</span>
          </div>
          <div class="flex justify-between rounded border border-border px-3 py-2">
            <span class="text-muted-foreground">SELinux</span>
            <span class="font-medium">{{ envInfo.selinux }}</span>
          </div>
          <div class="flex justify-between rounded border border-border px-3 py-2">
            <span class="text-muted-foreground">ro.debuggable</span>
            <span class="font-mono">{{ envInfo.debuggable }}</span>
          </div>
          <div class="flex justify-between rounded border border-border px-3 py-2">
            <span class="text-muted-foreground">当前全局代理</span>
            <span class="font-mono">{{ envInfo.http_proxy }}</span>
          </div>
        </div>
      </Card>

      <div class="flex flex-col gap-3">
        <Card class="flex flex-col gap-3 p-4">
          <div class="flex items-center gap-2 text-xs font-semibold">
            <Globe class="size-4 text-primary" />
            <span>一键抓包代理（Charles / Fiddler / Reqable / mitmproxy）</span>
          </div>
          <div class="flex gap-2">
            <Input
              v-model="proxyInput"
              placeholder="输入电脑IP:端口（如 192.168.31.100:8888）"
              class="font-mono"
              @enter="applyProxy(proxyInput)"
            />
            <Button :disabled="!selectedSerial" @click="applyProxy(proxyInput)">
              设置代理
            </Button>
            <Button variant="outline" :disabled="!selectedSerial" @click="applyProxy('')">
              清除
            </Button>
          </div>
          <div v-if="envInfo?.local_pc_ip" class="flex flex-wrap gap-1.5 text-[11px]">
            <Button
              variant="secondary"
              size="xs"
              @click="proxyInput = `${envInfo.local_pc_ip}:8888`"
            >
              {{ envInfo.local_pc_ip }}:8888
            </Button>
            <Button
              variant="secondary"
              size="xs"
              @click="proxyInput = `${envInfo.local_pc_ip}:8080`"
            >
              {{ envInfo.local_pc_ip }}:8080
            </Button>
            <Button
              variant="secondary"
              size="xs"
              @click="proxyInput = `${envInfo.local_pc_ip}:9000`"
            >
              {{ envInfo.local_pc_ip }}:9000
            </Button>
          </div>
        </Card>

        <Card class="flex flex-col gap-2.5 p-4">
          <div class="flex items-center gap-2 text-xs font-semibold">
            <Layers class="size-4 text-primary" />
            <span>开发视觉调试开关</span>
          </div>
          <div class="flex flex-wrap gap-2">
            <Button variant="outline" size="sm" :disabled="!selectedSerial" @click="toggleFlag('layout', true)">
              开启布局边界
            </Button>
            <Button variant="ghost" size="sm" :disabled="!selectedSerial" @click="toggleFlag('layout', false)">
              关闭布局边界
            </Button>
            <Button variant="outline" size="sm" :disabled="!selectedSerial" @click="toggleFlag('touches', true)">
              开启触摸轨迹
            </Button>
            <Button variant="ghost" size="sm" :disabled="!selectedSerial" @click="toggleFlag('touches', false)">
              关闭触摸轨迹
            </Button>
          </div>
        </Card>
      </div>
    </div>
  </div>
</template>
