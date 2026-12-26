<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import QRCode from "qrcode";
import {
  DialogContent,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from "reka-ui";
import {
  AlertCircle,
  CheckCircle2,
  Loader2,
  QrCode,
  RefreshCw,
  Smartphone,
  Wifi,
  X,
} from "lucide-vue-next";
import { adbApi } from "@/api";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import { toast } from "@/composables/useToast";
import type { DeviceBrief } from "@/types";

type PairState =
  | "waiting"
  | "pairing"
  | "connecting"
  | "connected"
  | "paired_only"
  | "error";

const props = defineProps<{
  modelValue: boolean;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: boolean];
  connected: [address: string];
}>();

const ALPHABET =
  "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";

const state = ref<PairState>("waiting");
const serviceName = ref("");
const password = ref("");
const qrDataUrl = ref("");
const statusMessage = ref("等待手机扫描二维码...");
const errorMessage = ref<string | null>(null);
const mdnsWarning = ref<string | null>(null);

let sessionToken = 0;
let pollTimer: number | null = null;
let pollingInFlight = false;

function randomToken(length: number): string {
  const bytes = new Uint8Array(length);
  crypto.getRandomValues(bytes);
  let out = "";
  for (let i = 0; i < length; i++) {
    out += ALPHABET[bytes[i] % ALPHABET.length];
  }
  return out;
}

function extractHost(address: string): string {
  const trimmed = address.trim();
  if (trimmed.startsWith("[")) {
    const endBracket = trimmed.indexOf("]");
    return endBracket >= 0 ? trimmed.slice(0, endBracket + 1) : trimmed;
  }
  const idx = trimmed.lastIndexOf(":");
  return idx > 0 ? trimmed.slice(0, idx) : trimmed;
}

function stopPolling() {
  if (pollTimer !== null) {
    window.clearInterval(pollTimer);
    pollTimer = null;
  }
  pollingInFlight = false;
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

async function waitAndAutoConnect(
  mySession: number,
  pairedHost: string,
  existingOnlineSerials: Set<string>,
) {
  let mdnsConnectSeenPolls = 0;

  for (let attempt = 0; attempt < 14; attempt++) {
    if (!props.modelValue || mySession !== sessionToken) return;
    const [services, devs] = await Promise.all([
      adbApi.listMdns().catch(() => []),
      adbApi.listDevicesBrief().catch(() => [] as DeviceBrief[]),
    ]);
    if (!props.modelValue || mySession !== sessionToken) return;

    const connectSvc = services.find(
      (svc) => !svc.is_pairing && extractHost(svc.address) === pairedHost,
    );

    // 若 ADB 已通过 mDNS 自动上线（如 adb-xxx._adb-tls-connect._tcp）或同 IP 已在线，
    // 直接完成即可，避免再 `adb connect ip:port` 产生一条重复连接记录。
    const autoConnected = devs.find((d) => {
      if (d.status !== "device") return false;
      if (connectSvc && d.serial.startsWith(connectSvc.instance_name)) return true;
      if (extractHost(d.serial) === pairedHost) return true;
      return (
        d.serial.includes("_adb-tls-connect._tcp") &&
        !existingOnlineSerials.has(d.serial)
      );
    });

    if (autoConnected) {
      state.value = "connected";
      statusMessage.value = `已成功配对并自动连接 (${autoConnected.serial})`;
      toast.success(`无线调试已连接: ${autoConnected.serial}`);
      emit("connected", autoConnected.serial);
      return;
    }

    if (connectSvc) {
      mdnsConnectSeenPolls += 1;
      // 给 ADB 自带的 mDNS 自动连接留短暂窗口（约 1.8 秒），未自动连上再手动 connect
      if (mdnsConnectSeenPolls >= 3) {
        await adbApi.connect(connectSvc.address);
        if (!props.modelValue || mySession !== sessionToken) return;
        state.value = "connected";
        statusMessage.value = `已成功配对并连接到 ${connectSvc.address}`;
        toast.success(`无线调试已连接: ${connectSvc.address}`);
        emit("connected", connectSvc.address);
        return;
      }
    }

    await sleep(600);
  }

  if (!props.modelValue || mySession !== sessionToken) return;
  state.value = "paired_only";
  statusMessage.value =
    "配对已完成！请确认手机「无线调试」开关保持开启，或在 mDNS 列表点击「立即连接」。";
  toast.success("无线配对成功");
  emit("connected", pairedHost);
}

async function pollForPairing(mySession: number) {
  if (
    !props.modelValue ||
    mySession !== sessionToken ||
    state.value !== "waiting" ||
    pollingInFlight
  ) {
    return;
  }

  pollingInFlight = true;
  try {
    const services = await adbApi.listMdns().catch(() => []);
    if (
      !props.modelValue ||
      mySession !== sessionToken ||
      state.value !== "waiting"
    ) {
      return;
    }

    const match = services.find(
      (svc) =>
        svc.is_pairing &&
        (svc.instance_name === serviceName.value ||
          svc.instance_name.startsWith(serviceName.value)),
    );
    if (!match) return;

    stopPolling();
    state.value = "pairing";
    statusMessage.value = `已发现手机配对服务 (${match.address})，正在配对...`;

    const existingOnlineSerials = new Set(
      (await adbApi.listDevicesBrief().catch(() => [] as DeviceBrief[]))
        .filter((d) => d.status === "device")
        .map((d) => d.serial),
    );

    await adbApi.pair(match.address, password.value);
    if (!props.modelValue || mySession !== sessionToken) return;

    state.value = "connecting";
    statusMessage.value = "配对成功，正在确认设备无线连接状态...";
    await waitAndAutoConnect(
      mySession,
      extractHost(match.address),
      existingOnlineSerials,
    );
  } catch (err) {
    if (!props.modelValue || mySession !== sessionToken) return;
    state.value = "error";
    errorMessage.value = String(err);
    statusMessage.value = "扫码配对未完成";
  } finally {
    pollingInFlight = false;
  }
}

async function startNewSession() {
  stopPolling();
  sessionToken += 1;
  const mySession = sessionToken;

  state.value = "waiting";
  errorMessage.value = null;
  mdnsWarning.value = null;
  statusMessage.value = "等待手机扫描二维码...";

  serviceName.value = `studio-${randomToken(10)}`;
  password.value = randomToken(12);
  const payload = `WIFI:T:ADB;S:${serviceName.value};P:${password.value};;`;

  try {
    qrDataUrl.value = await QRCode.toDataURL(payload, {
      width: 220,
      margin: 2,
      errorCorrectionLevel: "M",
      color: {
        dark: "#000000",
        light: "#ffffff",
      },
    });
  } catch (err) {
    state.value = "error";
    errorMessage.value = `生成二维码失败: ${String(err)}`;
    return;
  }

  void adbApi.checkMdns().catch((err) => {
    if (mySession === sessionToken && props.modelValue) {
      mdnsWarning.value = `ADB mDNS 状态异常：${String(err)}（可能影响自动发现）`;
    }
  });

  if (!props.modelValue || mySession !== sessionToken) return;
  pollTimer = window.setInterval(() => {
    void pollForPairing(mySession);
  }, 850);
  void pollForPairing(mySession);
}

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      void startNewSession();
    } else {
      sessionToken += 1;
      stopPolling();
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  sessionToken += 1;
  stopPolling();
});
</script>

<template>
  <DialogRoot
    :open="modelValue"
    @update:open="emit('update:modelValue', $event)"
  >
    <DialogPortal>
      <DialogOverlay
        class="animate-overlay fixed inset-0 z-50 bg-black/45 backdrop-blur-[2px]"
      />
      <DialogContent
        class="animate-dialog fixed left-1/2 top-1/2 z-50 w-[420px] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-card p-5 text-card-foreground shadow-2xl focus:outline-none"
      >
        <div class="mb-3 flex items-center justify-between">
          <DialogTitle class="flex items-center gap-2 text-sm font-semibold">
            <QrCode class="size-4 text-primary" />
            <span>扫码无线配对 (Android 11+)</span>
          </DialogTitle>
          <Button
            variant="ghost"
            size="icon"
            @click="emit('update:modelValue', false)"
          >
            <X class="size-4" />
          </Button>
        </div>

        <div class="flex flex-col items-center gap-3.5">
          <!-- 二维码主体 -->
          <div
            v-if="state === 'waiting' || state === 'pairing' || state === 'connecting'"
            class="relative flex items-center justify-center rounded-xl border border-border bg-white p-3 shadow-xs"
          >
            <img
              v-if="qrDataUrl"
              :src="qrDataUrl"
              alt="ADB 无线配对二维码"
              class="size-[220px] select-none"
            />
            <div
              v-if="state === 'pairing' || state === 'connecting'"
              class="absolute inset-0 flex flex-col items-center justify-center gap-2 rounded-xl bg-background/88 backdrop-blur-[2px]"
            >
              <Loader2 class="size-7 animate-spin text-primary" />
              <span class="px-4 text-center text-xs font-medium text-foreground">
                {{ statusMessage }}
              </span>
            </div>
          </div>

          <!-- 成功态 -->
          <div
            v-else-if="state === 'connected' || state === 'paired_only'"
            class="flex w-full flex-col items-center gap-2 rounded-xl border border-emerald-500/35 bg-emerald-500/10 px-4 py-7 text-center"
          >
            <CheckCircle2 class="size-10 text-emerald-500" />
            <div class="text-sm font-semibold text-foreground">
              {{ state === "connected" ? "无线调试已连接" : "无线配对成功" }}
            </div>
            <p class="text-xs leading-relaxed text-muted-foreground">
              {{ statusMessage }}
            </p>
          </div>

          <!-- 错误态 -->
          <div
            v-else
            class="flex w-full flex-col items-center gap-2 rounded-xl border border-destructive/40 bg-destructive/10 px-4 py-6 text-center"
          >
            <AlertCircle class="size-9 text-destructive" />
            <div class="text-sm font-semibold text-destructive">配对失败</div>
            <p class="max-h-24 overflow-y-auto break-all text-xs text-muted-foreground select-text">
              {{ errorMessage }}
            </p>
          </div>

          <!-- 状态与步骤说明 -->
          <div class="w-full rounded-lg border border-border bg-muted/35 p-3 text-xs">
            <div class="mb-2 flex items-center justify-between gap-2">
              <div class="flex items-center gap-1.5 font-medium text-foreground">
                <Wifi class="size-3.5 text-primary" />
                <span>操作步骤</span>
              </div>
              <Badge v-if="state === 'waiting'" variant="info">
                正在监听 mDNS
              </Badge>
              <Badge
                v-else-if="state === 'pairing' || state === 'connecting'"
                variant="warning"
              >
                配对连接中
              </Badge>
              <Badge v-else-if="state === 'connected'" variant="success">
                已上线
              </Badge>
            </div>
            <ol class="flex flex-col gap-1 text-[11px] leading-relaxed text-muted-foreground">
              <li class="flex items-start gap-1.5">
                <Smartphone class="mt-0.5 size-3 shrink-0" />
                <span>确保手机与电脑处于<strong class="text-foreground">同一局域网 Wi-Fi</strong>。</span>
              </li>
              <li>1. 手机打开「设置 → 开发者选项 → 无线调试」并开启。</li>
              <li>2. 点击「使用二维码配对设备」，扫描上方二维码即可自动完成配对并连接。</li>
            </ol>
            <div
              v-if="mdnsWarning"
              class="mt-2 rounded border border-amber-500/40 bg-amber-500/10 px-2 py-1 text-[11px] text-amber-600 dark:text-amber-400"
            >
              {{ mdnsWarning }}
            </div>
          </div>

          <!-- 底部操作栏 -->
          <div class="flex w-full items-center justify-between gap-2">
            <span class="font-mono text-[10px] text-muted-foreground select-all">
              {{ serviceName }}
            </span>
            <div class="flex items-center gap-1.5">
              <Button variant="outline" size="sm" @click="startNewSession">
                <RefreshCw class="size-3.5" />
                {{ state === "waiting" ? "刷新二维码" : "重新扫码" }}
              </Button>
              <Button
                v-if="state === 'connected' || state === 'paired_only'"
                size="sm"
                @click="emit('update:modelValue', false)"
              >
                完成
              </Button>
            </div>
          </div>
        </div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
