<script setup lang="ts">
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
  watch,
} from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  AlertCircle,
  Copy,
  Eraser,
  ExternalLink,
  RefreshCw,
  SquareTerminal,
  XOctagon,
} from "lucide-vue-next";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { adbApi, ptyApi } from "@/api";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import Card from "@/components/ui/Card.vue";
import Select from "@/components/ui/Select.vue";
import { formatDeviceLabel } from "@/composables/useDevicePrefs";
import { toast } from "@/composables/useToast";
import type { Device, PtyExitPayload, PtyOutputPayload } from "@/types";

const props = defineProps<{
  active: boolean;
  selectedSerial: string | null;
  onlineDevices: Device[];
}>();

const emit = defineEmits<{
  selectDevice: [serial: string];
}>();

const terminalHostRef = ref<HTMLElement | null>(null);
const sessionId = ref<number | null>(null);
const connectedSerial = ref<string | null>(null);
const connecting = ref(false);
const exited = ref(false);
const termError = ref<string | null>(null);

const encoder = new TextEncoder();
let term: Terminal | null = null;
let fitAddon: FitAddon | null = null;
let resizeObserver: ResizeObserver | null = null;
let unlistenOut: UnlistenFn | null = null;
let unlistenExit: UnlistenFn | null = null;

const isConnected = computed(
  () => sessionId.value !== null && !exited.value && !connecting.value,
);

const deviceOptions = computed(() =>
  props.onlineDevices.map((d) => ({
    value: d.serial,
    label: formatDeviceLabel(d),
  })),
);

function sendTextToPty(text: string) {
  if (sessionId.value === null || exited.value) {
    toast.warning("当前未连接手机终端");
    return;
  }
  const bytes = Array.from(encoder.encode(text));
  void ptyApi.write(sessionId.value, bytes).catch((err) => {
    toast.error(String(err));
  });
}

function sendBytesToPty(bytes: number[]) {
  if (sessionId.value === null || exited.value) {
    toast.warning("当前未连接手机终端");
    return;
  }
  void ptyApi.write(sessionId.value, bytes).catch((err) => {
    toast.error(String(err));
  });
}

function syncTerminalSize() {
  if (!props.active || !term || !fitAddon || !terminalHostRef.value) return;
  const rect = terminalHostRef.value.getBoundingClientRect();
  if (rect.width < 40 || rect.height < 40) return;

  fitAddon.fit();
  if (sessionId.value !== null && !exited.value) {
    void ptyApi.resize(sessionId.value, term.rows, term.cols);
  }
}

async function connectPty(serial: string, force = false) {
  if (!force && connectedSerial.value === serial && isConnected.value) {
    return;
  }
  connecting.value = true;
  termError.value = null;
  exited.value = false;

  try {
    if (sessionId.value !== null) {
      await ptyApi.close(sessionId.value);
      sessionId.value = null;
    }

    await nextTick();
    if (fitAddon && props.active) {
      fitAddon.fit();
    }

    const rows = term?.rows ?? 24;
    const cols = term?.cols ?? 96;
    term?.clear();
    const newId = await ptyApi.spawn(serial, rows, cols);
    sessionId.value = newId;
    connectedSerial.value = serial;
    term?.focus();
    window.setTimeout(() => syncTerminalSize(), 60);
  } catch (err) {
    termError.value = String(err);
    connectedSerial.value = null;
    sessionId.value = null;
  } finally {
    connecting.value = false;
  }
}

async function disconnectPty() {
  if (sessionId.value !== null) {
    await ptyApi.close(sessionId.value);
    sessionId.value = null;
  }
  connectedSerial.value = null;
  exited.value = false;
}

function clearTerminal() {
  term?.clear();
  term?.focus();
}

async function copyScreenText() {
  if (!term) return;
  const buf = term.buffer.active;
  const lines: string[] = [];
  for (let i = 0; i < buf.length; i++) {
    const line = buf.getLine(i);
    if (line) {
      lines.push(line.translateToString(true));
    }
  }
  const content = lines.join("\n").trimEnd();
  try {
    await navigator.clipboard.writeText(content);
    toast.success("已复制终端屏幕内容");
  } catch (err) {
    toast.error(`复制失败: ${err}`);
  }
}

async function openExternalCmd() {
  if (!props.selectedSerial) return;
  try {
    await adbApi.openExternalShell(props.selectedSerial);
  } catch (err) {
    toast.error(String(err));
  }
}

onMounted(async () => {
  term = new Terminal({
    cursorBlink: true,
    fontFamily: 'Consolas, "Cascadia Mono", "Courier New", monospace',
    fontSize: 13.5,
    lineHeight: 1.35,
    scrollback: 5000,
    theme: {
      background: "#090d16",
      foreground: "#e2e8f0",
      cursor: "#4ade80",
      selectionBackground: "rgba(56, 189, 248, 0.35)",
    },
  });

  fitAddon = new FitAddon();
  term.loadAddon(fitAddon);

  if (terminalHostRef.value) {
    term.open(terminalHostRef.value);
    resizeObserver = new ResizeObserver(() => {
      syncTerminalSize();
    });
    resizeObserver.observe(terminalHostRef.value);
  }

  term.attachCustomKeyEventHandler((ev) => {
    if (ev.type !== "keydown") return true;
    if (ev.ctrlKey && !ev.altKey && ev.key.toLowerCase() === "v") {
      void navigator.clipboard.readText().then((clip) => {
        if (clip) {
          sendTextToPty(clip.replace(/\r?\n/g, "\r"));
        }
      });
      return false;
    }
    if (ev.ctrlKey && !ev.altKey && ev.key.toLowerCase() === "c") {
      if (term?.hasSelection()) {
        void navigator.clipboard.writeText(term.getSelection());
        term.clearSelection();
        return false;
      }
    }
    return true;
  });

  term.onData((data) => {
    sendTextToPty(data);
  });

  unlistenOut = await listen<PtyOutputPayload>("pty-output", (event) => {
    if (event.payload.session_id !== sessionId.value) return;
    term?.write(new Uint8Array(event.payload.data));
  });

  unlistenExit = await listen<PtyExitPayload>("pty-exit", (event) => {
    if (event.payload.session_id !== sessionId.value) return;
    exited.value = true;
    term?.writeln("\r\n\x1b[33m[adb shell 会话已结束，点击上方「重连」可重新进入]\x1b[0m");
  });

  if (props.active && props.selectedSerial) {
    void connectPty(props.selectedSerial);
  }
});

onUnmounted(() => {
  unlistenOut?.();
  unlistenExit?.();
  resizeObserver?.disconnect();
  term?.dispose();
  if (sessionId.value !== null) {
    void ptyApi.close(sessionId.value);
  }
});

watch(
  () => [props.active, props.selectedSerial] as const,
  async ([isActive, serial]) => {
    if (!serial) {
      await disconnectPty();
      return;
    }
    if (!isActive) return;

    await nextTick();
    syncTerminalSize();
    if (connectedSerial.value !== serial || exited.value || sessionId.value === null) {
      await connectPty(serial);
    } else {
      term?.focus();
    }
  },
);
</script>

<template>
  <div class="flex h-full min-h-0 flex-col gap-3">
    <Card class="p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <SquareTerminal class="size-4 text-muted-foreground" />
          <span class="text-xs font-semibold">目标设备:</span>
          <Select
            v-if="onlineDevices.length > 0"
            :model-value="selectedSerial"
            :options="deviceOptions"
            @update:model-value="(v) => emit('selectDevice', v)"
          />
          <Badge v-else variant="warning">暂无在线设备</Badge>

          <Badge v-if="connecting" variant="info">正在连接 ConPTY...</Badge>
          <Badge v-else-if="isConnected" variant="success">
            已连接 ConPTY: {{ connectedSerial }}
          </Badge>
          <Badge v-else-if="exited" variant="warning">Shell 已退出</Badge>
          <Badge v-else variant="secondary">未连接终端</Badge>
        </div>

        <div class="flex flex-wrap items-center gap-1.5">
          <Button
            variant="destructive"
            size="sm"
            :disabled="!isConnected"
            @click="sendBytesToPty([0x03])"
          >
            <XOctagon class="size-3.5" />
            Ctrl+C
          </Button>
          <Button
            variant="outline"
            size="sm"
            :disabled="!isConnected"
            @click="clearTerminal"
          >
            <Eraser class="size-3.5" />
            清屏
          </Button>
          <Button variant="outline" size="sm" @click="copyScreenText">
            <Copy class="size-3.5" />
            复制屏幕
          </Button>
          <Button
            variant="secondary"
            size="sm"
            :disabled="!selectedSerial || connecting"
            @click="selectedSerial && connectPty(selectedSerial, true)"
          >
            <RefreshCw :class="['size-3.5', connecting ? 'animate-spin' : '']" />
            重连
          </Button>
          <Button
            variant="outline"
            size="sm"
            :disabled="!selectedSerial"
            @click="openExternalCmd"
          >
            <ExternalLink class="size-3.5" />
            外部 CMD
          </Button>
        </div>
      </div>
    </Card>

    <div
      v-if="termError"
      class="flex items-center gap-2 rounded-lg border border-destructive/40 bg-destructive/10 px-3.5 py-2 text-xs text-destructive"
    >
      <AlertCircle class="size-4 shrink-0" />
      <span class="select-text">{{ termError }}</span>
    </div>

    <div
      class="relative flex-1 min-h-0 overflow-hidden rounded-lg border border-border bg-[#090d16] p-2.5 shadow-sm"
    >
      <div ref="terminalHostRef" class="h-full w-full" />
    </div>
  </div>
</template>
