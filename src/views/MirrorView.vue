<script setup lang="ts">
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
} from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  Camera,
  ClipboardCopy,
  Home,
  Layers,
  Lock,
  Monitor,
  Play,
  RotateCw,
  Smartphone,
  Square,
  Sun,
  Trash2,
  Undo2,
  Volume1,
  Volume2,
  VolumeX,
} from "lucide-vue-next";
import { adbApi, scrcpyApi } from "@/api";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import Card from "@/components/ui/Card.vue";
import Input from "@/components/ui/Input.vue";
import Select from "@/components/ui/Select.vue";
import { formatDeviceLabel } from "@/composables/useDevicePrefs";
import { toast } from "@/composables/useToast";
import type {
  Device,
  ScrcpyDetectResult,
  ScrcpyExitPayload,
  ScrcpyLogPayload,
} from "@/types";

const props = defineProps<{
  selectedSerial: string | null;
  onlineDevices: Device[];
}>();

const emit = defineEmits<{
  selectDevice: [serial: string];
}>();

const detectResult = ref<ScrcpyDetectResult>({
  found: false,
  path: null,
  version: null,
  major_version: 3,
});
const starting = ref(false);
const activeSessionId = ref<number | null>(null);

// 投屏参数
const bitRateMbps = ref(8);
const maxFps = ref(60);
const maxSize = ref(0);
const orientation = ref("auto");
const alwaysOnTop = ref(false);
const stayAwake = ref(true);
const turnScreenOff = ref(false);
const fullscreen = ref(false);
const syncClipboard = ref(true);
const noAudio = ref(false);
const recordVideo = ref(false);
const lastRecordPath = ref<string | null>(null);
const customTitle = ref("");

// 日志
const logs = ref<string[]>([]);
const logContainerRef = ref<HTMLElement | null>(null);
let unlistenLog: UnlistenFn | null = null;
let unlistenExit: UnlistenFn | null = null;

const isMirroring = computed(() => activeSessionId.value !== null);

const currentDevice = computed(
  () =>
    props.onlineDevices.find((d) => d.serial === props.selectedSerial) ?? null,
);

const deviceOptions = computed(() =>
  props.onlineDevices.map((d) => ({
    value: d.serial,
    label: formatDeviceLabel(d),
  })),
);

const maxSizeOptions = [
  { label: "原画不限", value: 0 },
  { label: "1920px", value: 1920 },
  { label: "1600px", value: 1600 },
  { label: "1280px", value: 1280 },
  { label: "960px", value: 960 },
];

const orientationOptions = [
  { label: "原始角度", value: "auto" },
  { label: "90°", value: "90" },
  { label: "180°", value: "180" },
  { label: "270°", value: "270" },
];

function appendLog(line: string) {
  logs.value.push(line);
  if (logs.value.length > 300) {
    logs.value = logs.value.slice(-300);
  }
  void nextTick(() => {
    if (logContainerRef.value) {
      logContainerRef.value.scrollTop = logContainerRef.value.scrollHeight;
    }
  });
}

async function detectScrcpy() {
  try {
    detectResult.value = await scrcpyApi.detect();
  } catch (err) {
    toast.error(String(err));
  }
}

async function startMirror() {
  if (!props.selectedSerial) {
    toast.warning("请先连接并选择一台在线手机");
    return;
  }
  starting.value = true;
  try {
    const devLabel = currentDevice.value?.model
      ? `${currentDevice.value.model} (${props.selectedSerial})`
      : props.selectedSerial;
    const title = customTitle.value.trim() || `AirADB · ${devLabel}`;

    const res = await scrcpyApi.start({
      serial: props.selectedSerial,
      video_bit_rate_mbps: bitRateMbps.value,
      max_fps: maxFps.value,
      max_size: maxSize.value,
      orientation: orientation.value,
      always_on_top: alwaysOnTop.value,
      stay_awake: stayAwake.value,
      turn_screen_off: turnScreenOff.value,
      fullscreen: fullscreen.value,
      sync_clipboard: syncClipboard.value,
      no_audio: noAudio.value,
      record_video: recordVideo.value,
      window_title: title,
    });
    activeSessionId.value = res.session_id;
    lastRecordPath.value = res.record_path;
    if (res.record_path) {
      appendLog(`[AirADB] 同步录屏开启，保存至: ${res.record_path}`);
    }
  } catch (err) {
    const msg = String(err);
    appendLog(`[Error] ${msg}`);
    toast.error(msg);
  } finally {
    starting.value = false;
  }
}

async function stopMirror() {
  try {
    await scrcpyApi.stop();
    if (activeSessionId.value !== null) {
      appendLog("[AirADB] 已手动停止投屏");
    }
    activeSessionId.value = null;
  } catch (err) {
    toast.error(String(err));
  }
}

async function sendKey(keycode: number, label: string) {
  if (!props.selectedSerial) {
    toast.warning("请先选择在线设备");
    return;
  }
  try {
    await adbApi.sendKeyevent(props.selectedSerial, keycode);
    appendLog(`[ADB] 发送按键: ${label} (keyevent ${keycode})`);
  } catch (err) {
    toast.error(String(err));
  }
}

async function changeRotation(mode: "portrait" | "landscape" | "auto") {
  if (!props.selectedSerial) {
    toast.warning("请先选择在线设备");
    return;
  }
  try {
    const msg = await adbApi.setRotation(props.selectedSerial, mode);
    appendLog(`[ADB] ${msg}`);
    toast.success(msg);
  } catch (err) {
    toast.error(String(err));
  }
}

async function captureScreenshot() {
  if (!props.selectedSerial) {
    toast.warning("请先选择在线设备");
    return;
  }
  try {
    const savedPath = await adbApi.takeScreenshot(props.selectedSerial);
    appendLog(`[ADB] 截屏已保存: ${savedPath}`);
    toast.success(`截屏已保存到 ${savedPath}`);
  } catch (err) {
    toast.error(String(err));
  }
}

async function copyScreenshotToClipboard() {
  if (!props.selectedSerial) {
    toast.warning("请先选择在线设备");
    return;
  }
  try {
    const msg = await adbApi.copyScreenshot(props.selectedSerial);
    appendLog(`[ADB] ${msg}`);
    toast.success(msg);
  } catch (err) {
    toast.error(String(err));
  }
}

onMounted(async () => {
  unlistenLog = await listen<ScrcpyLogPayload>("scrcpy-log", (ev) => {
    const { line } = ev.payload;
    if (line.trim()) {
      appendLog(line);
    }
  });

  unlistenExit = await listen<ScrcpyExitPayload>("scrcpy-exit", (ev) => {
    if (ev.payload.session_id === activeSessionId.value) {
      activeSessionId.value = null;
      appendLog(`[scrcpy] 投屏窗口已关闭 (exit=${ev.payload.code ?? "null"})`);
      if (lastRecordPath.value) {
        toast.success(`录屏已保存: ${lastRecordPath.value}`);
        lastRecordPath.value = null;
      }
    }
  });

  await detectScrcpy();
});

onUnmounted(() => {
  unlistenLog?.();
  unlistenExit?.();
  void scrcpyApi.stop();
});
</script>

<template>
  <div class="flex flex-col gap-3">
    <Card class="p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <Monitor class="size-4 text-muted-foreground" />
          <span class="text-xs font-semibold">投屏设备:</span>
          <Select
            v-if="onlineDevices.length > 0"
            :model-value="selectedSerial"
            :options="deviceOptions"
            @update:model-value="(v) => emit('selectDevice', v)"
          />
          <Badge v-else variant="warning">暂无在线设备</Badge>

          <Badge v-if="isMirroring" variant="success">投屏运行中</Badge>
          <Badge v-else-if="!detectResult.found" variant="destructive">
            未找到项目内置 scrcpy
          </Badge>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <Button
            size="sm"
            :disabled="!selectedSerial || starting || !detectResult.found"
            @click="startMirror"
          >
            <Play class="size-3.5" />
            {{ isMirroring ? "重启投屏" : "开始投屏" }}
          </Button>
          <Button
            variant="destructive"
            size="sm"
            :disabled="!isMirroring"
            @click="stopMirror"
          >
            <Square class="size-3.5" />
            结束投屏
          </Button>
        </div>
      </div>
    </Card>

    <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
      <!-- 左栏：操作与参数 -->
      <div class="flex flex-col gap-3">
        <Card class="p-3.5">
          <div class="mb-2.5 text-xs font-semibold">屏幕操作</div>
          <div class="flex flex-wrap gap-2">
            <Button
              variant="outline"
              size="sm"
              :disabled="!selectedSerial"
              @click="changeRotation('portrait')"
            >
              <Smartphone class="size-3.5" />
              强制竖屏
            </Button>
            <Button
              variant="outline"
              size="sm"
              :disabled="!selectedSerial"
              @click="changeRotation('landscape')"
            >
              <Monitor class="size-3.5" />
              强制横屏
            </Button>
            <Button
              variant="outline"
              size="sm"
              :disabled="!selectedSerial"
              @click="changeRotation('auto')"
            >
              <RotateCw class="size-3.5" />
              自动旋转
            </Button>
            <Button
              variant="secondary"
              size="sm"
              :disabled="!selectedSerial"
              @click="captureScreenshot"
            >
              <Camera class="size-3.5" />
              截屏保存
            </Button>
            <Button
              variant="default"
              size="sm"
              :disabled="!selectedSerial"
              @click="copyScreenshotToClipboard"
            >
              <ClipboardCopy class="size-3.5" />
              截图到剪贴板
            </Button>
          </div>
        </Card>

        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Card class="p-3.5">
            <div class="mb-2.5 text-xs font-semibold">按键模拟</div>
            <div class="flex flex-wrap gap-1.5">
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(4, '返回')"
              >
                <Undo2 class="size-3.5" />
                返回
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(3, '主页')"
              >
                <Home class="size-3.5" />
                主页
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(187, '多任务')"
              >
                <Layers class="size-3.5" />
                多任务
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(26, '锁屏/电源')"
              >
                <Lock class="size-3.5" />
                锁屏
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(224, '唤醒屏幕')"
              >
                <Sun class="size-3.5" />
                亮屏
              </Button>
            </div>
          </Card>

          <Card class="p-3.5">
            <div class="mb-2.5 text-xs font-semibold">音量调节</div>
            <div class="flex flex-wrap gap-1.5">
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(24, '音量+')"
              >
                <Volume2 class="size-3.5" />
                音量+
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(25, '音量-')"
              >
                <Volume1 class="size-3.5" />
                音量-
              </Button>
              <Button
                variant="outline"
                size="sm"
                :disabled="!selectedSerial"
                @click="sendKey(164, '静音')"
              >
                <VolumeX class="size-3.5" />
                静音
              </Button>
            </div>
          </Card>
        </div>

        <Card class="flex flex-col gap-3 p-3.5">
          <div class="text-xs font-semibold">投屏参数调节</div>

          <div class="flex items-center gap-3 text-xs">
            <span class="w-20 shrink-0 text-muted-foreground">屏幕清晰度</span>
            <input
              v-model.number="bitRateMbps"
              type="range"
              min="2"
              max="24"
              step="1"
              class="flex-1 accent-primary cursor-pointer"
            />
            <span class="w-14 text-right font-mono">{{ bitRateMbps }} Mbps</span>
          </div>

          <div class="flex items-center gap-3 text-xs">
            <span class="w-20 shrink-0 text-muted-foreground">投屏帧率</span>
            <input
              v-model.number="maxFps"
              type="range"
              min="15"
              max="120"
              step="15"
              class="flex-1 accent-primary cursor-pointer"
            />
            <span class="w-14 text-right font-mono">{{ maxFps }} FPS</span>
          </div>

          <div class="flex flex-wrap items-center gap-1.5 text-xs">
            <span class="w-20 shrink-0 text-muted-foreground">最大分辨率</span>
            <Button
              v-for="opt in maxSizeOptions"
              :key="opt.value"
              :variant="maxSize === opt.value ? 'default' : 'outline'"
              size="xs"
              @click="maxSize = opt.value"
            >
              {{ opt.label }}
            </Button>
          </div>

          <div class="flex flex-wrap items-center gap-1.5 text-xs">
            <span class="w-20 shrink-0 text-muted-foreground">画面方向</span>
            <Button
              v-for="opt in orientationOptions"
              :key="opt.value"
              :variant="orientation === opt.value ? 'default' : 'outline'"
              size="xs"
              @click="orientation = opt.value"
            >
              {{ opt.label }}
            </Button>
          </div>
        </Card>
      </div>

      <!-- 右栏：扩展选项与日志 -->
      <div class="flex flex-col gap-3">
        <Card class="p-3.5">
          <div class="mb-2.5 text-xs font-semibold">扩展选项</div>
          <div class="grid grid-cols-2 gap-2.5 text-xs sm:grid-cols-3">
            <label class="flex items-center gap-2 cursor-pointer">
              <input v-model="syncClipboard" type="checkbox" class="accent-primary" />
              <span>同步剪切板</span>
            </label>
            <label class="flex items-center gap-2 cursor-pointer">
              <input v-model="alwaysOnTop" type="checkbox" class="accent-primary" />
              <span>窗口置顶</span>
            </label>
            <label class="flex items-center gap-2 cursor-pointer">
              <input v-model="stayAwake" type="checkbox" class="accent-primary" />
              <span>屏幕常亮</span>
            </label>
            <label class="flex items-center gap-2 cursor-pointer">
              <input v-model="turnScreenOff" type="checkbox" class="accent-primary" />
              <span>熄屏投屏</span>
            </label>
            <label class="flex items-center gap-2 cursor-pointer">
              <input v-model="fullscreen" type="checkbox" class="accent-primary" />
              <span>全屏启动</span>
            </label>
            <label class="flex items-center gap-2 cursor-pointer">
              <input v-model="noAudio" type="checkbox" class="accent-primary" />
              <span>关闭声音</span>
            </label>
            <label class="flex items-center gap-2 font-medium text-primary cursor-pointer">
              <input v-model="recordVideo" type="checkbox" class="accent-primary" />
              <span>同步录屏 (MP4)</span>
            </label>
          </div>

          <div class="mt-3 flex items-center gap-2">
            <span class="shrink-0 text-xs text-muted-foreground">窗口标题</span>
            <Input
              v-model="customTitle"
              placeholder="留空默认显示：AirADB · 设备型号 (序列号)"
              class="flex-1"
            />
          </div>
        </Card>

        <Card class="flex flex-1 flex-col p-3.5">
          <div class="mb-2 flex items-center justify-between">
            <span class="text-xs font-semibold">投屏日志</span>
            <Button variant="ghost" size="xs" @click="logs = []">
              <Trash2 class="size-3" />
              清空
            </Button>
          </div>

          <div
            ref="logContainerRef"
            class="h-56 overflow-y-auto rounded-md border border-border bg-muted/40 p-2.5 font-mono text-[11px] leading-relaxed select-text"
          >
            <div v-if="logs.length === 0" class="text-muted-foreground">
              等待启动投屏... 启动后会在这里输出 scrcpy 连接、编码与渲染日志。
            </div>
            <div
              v-for="(line, idx) in logs"
              :key="idx"
              :class="
                line.includes('ERROR') || line.includes('[Error]')
                  ? 'text-destructive'
                  : 'text-foreground/90'
              "
            >
              {{ line }}
            </div>
          </div>
        </Card>
      </div>
    </div>
  </div>
</template>
