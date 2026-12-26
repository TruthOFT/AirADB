<script setup lang="ts">
import { ref, watch } from "vue";
import {
  AlertCircle,
  BatteryCharging,
  Check,
  Cpu,
  FolderOpen,
  HardDrive,
  History,
  Link,
  Monitor,
  Pencil,
  QrCode,
  RefreshCw,
  Smartphone,
  Terminal,
  Unplug,
  Usb,
  Wifi,
  X,
} from "lucide-vue-next";
import { adbApi } from "@/api";
import QrPairDialog from "@/components/QrPairDialog.vue";
import Badge from "@/components/ui/Badge.vue";
import Button from "@/components/ui/Button.vue";
import Card from "@/components/ui/Card.vue";
import Input from "@/components/ui/Input.vue";
import { useDevicePrefs } from "@/composables/useDevicePrefs";
import { toast } from "@/composables/useToast";
import type { Device, DeviceHardwareInfo, MdnsService } from "@/types";

const props = defineProps<{
  devices: Device[];
  mdnsServices: MdnsService[];
  selectedSerial: string | null;
  lastError: string | null;
}>();

const emit = defineEmits<{
  refresh: [];
  selectDevice: [serial: string];
  openMirror: [serial: string];
  openTerminal: [serial: string];
  openFiles: [serial: string];
}>();

const connectAddr = ref("");
const pairAddr = ref("");
const pairCode = ref("");
const qrDialogOpen = ref(false);
const busyKey = ref<string | null>(null);
const hwInfo = ref<DeviceHardwareInfo | null>(null);
const loadingHw = ref(false);

const {
  wirelessHistory,
  getDeviceAlias,
  setDeviceAlias,
  recordWirelessAddress,
  removeWirelessAddress,
} = useDevicePrefs();

const editingAliasSerial = ref<string | null>(null);
const aliasDraft = ref("");

function startEditAlias(dev: Device) {
  editingAliasSerial.value = dev.serial;
  aliasDraft.value = getDeviceAlias(dev);
}

function saveEditAlias(dev: Device) {
  setDeviceAlias(dev, aliasDraft.value);
  toast.success(aliasDraft.value.trim() ? "已保存设备备注" : "已清除设备备注");
  editingAliasSerial.value = null;
}

function cancelEditAlias() {
  editingAliasSerial.value = null;
}

async function loadHardwareInfo() {
  if (!props.selectedSerial) {
    hwInfo.value = null;
    return;
  }
  loadingHw.value = true;
  try {
    hwInfo.value = await adbApi.getHardwareInfo(props.selectedSerial);
  } catch (err) {
    toast.error(String(err));
  } finally {
    loadingHw.value = false;
  }
}

watch(
  () => props.selectedSerial,
  () => {
    void loadHardwareInfo();
  },
  { immediate: true },
);

async function handleEnableWifi(serial: string) {
  busyKey.value = `wifi:${serial}`;
  try {
    const target = await adbApi.enableWifiDebug(serial);
    const dev = props.devices.find((d) => d.serial === serial);
    const note = dev ? getDeviceAlias(dev) || dev.model || undefined : undefined;
    recordWirelessAddress(target, note);
    toast.success(`已开启无线调试并连接 ${target}`);
    emit("refresh");
  } catch (err) {
    toast.error(String(err));
  } finally {
    busyKey.value = null;
  }
}

async function handleDisconnect(serial: string) {
  busyKey.value = `disc:${serial}`;
  try {
    const msg = await adbApi.disconnect(serial);
    toast.success(msg || `已断开 ${serial}`);
    emit("refresh");
  } catch (err) {
    toast.error(String(err));
  } finally {
    busyKey.value = null;
  }
}

async function handleConnect(addr?: string) {
  const target = (addr ?? connectAddr.value).trim();
  if (!target) {
    toast.warning("请输入 IP:端口，例如 192.168.1.100:5555");
    return;
  }
  busyKey.value = `conn:${target}`;
  try {
    const msg = await adbApi.connect(target);
    recordWirelessAddress(target);
    toast.success(msg || `已连接 ${target}`);
    if (!addr) connectAddr.value = "";
    emit("refresh");
  } catch (err) {
    toast.error(String(err));
  } finally {
    busyKey.value = null;
  }
}

async function handlePair() {
  const addr = pairAddr.value.trim();
  const code = pairCode.value.trim();
  if (!addr || !code) {
    toast.warning("请同时填写配对 IP:端口 与 6 位配对码");
    return;
  }
  busyKey.value = "pair";
  try {
    const msg = await adbApi.pair(addr, code);
    toast.success(msg || `配对成功: ${addr}`);
    pairCode.value = "";
    emit("refresh");
  } catch (err) {
    toast.error(String(err));
  } finally {
    busyKey.value = null;
  }
}

function fillPairAddress(address: string) {
  pairAddr.value = address;
  toast.info("已填入配对地址，请输入手机上的 6 位配对码后点击配对");
}

function isMdnsServiceConnected(svc: MdnsService): boolean {
  if (svc.is_pairing) return false;
  return props.devices.some(
    (d) =>
      d.is_online &&
      (d.serial.startsWith(svc.instance_name) || d.serial === svc.address),
  );
}

function statusVariant(dev: Device) {
  if (dev.status === "device") return "success" as const;
  if (dev.status === "unauthorized") return "warning" as const;
  if (dev.status === "offline") return "destructive" as const;
  return "secondary" as const;
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <div
      v-if="lastError"
      class="flex items-center gap-2 rounded-lg border border-destructive/40 bg-destructive/10 px-3.5 py-2.5 text-xs text-destructive"
    >
      <AlertCircle class="size-4 shrink-0" />
      <span class="select-text">{{ lastError }}</span>
    </div>

    <Card class="p-4">
      <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div class="text-sm font-semibold">已识别设备</div>
        <div class="flex items-center gap-2.5">
          <span class="text-[11px] text-muted-foreground">
            插入 USB 数据线或无线连接后会自动刷新
          </span>
          <Button variant="outline" size="sm" @click="qrDialogOpen = true">
            <QrCode class="size-3.5" />
            扫码无线配对
          </Button>
        </div>
      </div>

      <div
        v-if="devices.length === 0"
        class="flex flex-col items-center justify-center rounded-md border border-dashed border-border py-10 text-center text-xs text-muted-foreground"
      >
        <Smartphone class="mb-2 size-7 opacity-40" />
        暂未检测到任何 ADB 设备，可先用 USB 连接或在下方输入无线地址
      </div>

      <div v-else class="flex flex-col gap-2.5">
        <div
          v-for="dev in devices"
          :key="dev.serial"
          :class="[
            'flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3 transition-colors duration-150',
            dev.serial === props.selectedSerial
              ? 'border-primary/60 bg-accent/45'
              : 'border-border bg-background/60',
          ]"
        >
          <div class="flex flex-col gap-1.5">
            <div class="flex flex-wrap items-center gap-2">
              <Wifi
                v-if="dev.is_wireless"
                class="size-4 text-sky-500"
              />
              <Usb v-else class="size-4 text-emerald-500" />
              <span class="text-sm font-semibold">
                {{ dev.model || "Android 设备" }}
              </span>
              <Badge v-if="getDeviceAlias(dev)" variant="info">
                {{ getDeviceAlias(dev) }}
              </Badge>
              <Badge :variant="statusVariant(dev)">{{ dev.status_label }}</Badge>
              <Badge :variant="dev.is_wireless ? 'info' : 'secondary'">
                {{ dev.is_wireless ? "无线" : "USB" }}
              </Badge>
              <Badge
                v-if="dev.serial === props.selectedSerial"
                variant="default"
              >
                当前目标
              </Badge>
              <button
                v-if="editingAliasSerial !== dev.serial"
                type="button"
                class="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
                title="设置设备备注别名"
                @click="startEditAlias(dev)"
              >
                <Pencil class="size-3" />
                <span>{{ getDeviceAlias(dev) ? "改备注" : "加备注" }}</span>
              </button>
            </div>

            <div
              v-if="editingAliasSerial === dev.serial"
              class="flex flex-wrap items-center gap-1.5 pt-0.5"
            >
              <Input
                v-model="aliasDraft"
                placeholder="输入设备备注，如 测试机-Root（留空保存即清除）"
                class="h-7 w-64 text-xs"
                @enter="saveEditAlias(dev)"
              />
              <Button size="xs" @click="saveEditAlias(dev)">保存</Button>
              <Button variant="ghost" size="xs" @click="cancelEditAlias">取消</Button>
            </div>

            <div class="flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground select-text">
              <span>序列号: {{ dev.serial }}</span>
              <span v-if="dev.ip">· Wi-Fi IP: {{ dev.ip }}</span>
              <span v-if="dev.mac">· MAC: {{ dev.mac }}</span>
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-1.5">
            <Button
              v-if="dev.is_online && dev.serial !== props.selectedSerial"
              variant="outline"
              size="sm"
              @click="emit('selectDevice', dev.serial)"
            >
              <Check class="size-3.5" />
              设为目标
            </Button>
            <Button
              v-if="dev.is_online"
              variant="secondary"
              size="sm"
              @click="emit('openMirror', dev.serial)"
            >
              <Monitor class="size-3.5" />
              投屏
            </Button>
            <Button
              v-if="dev.is_online"
              variant="outline"
              size="sm"
              @click="emit('openTerminal', dev.serial)"
            >
              <Terminal class="size-3.5" />
              终端
            </Button>
            <Button
              v-if="dev.is_online"
              variant="outline"
              size="sm"
              @click="emit('openFiles', dev.serial)"
            >
              <FolderOpen class="size-3.5" />
              传文件
            </Button>
            <Button
              v-if="dev.is_online && !dev.is_wireless"
              size="sm"
              :disabled="busyKey === `wifi:${dev.serial}`"
              @click="handleEnableWifi(dev.serial)"
            >
              <Wifi class="size-3.5" />
              {{
                busyKey === `wifi:${dev.serial}`
                  ? "开启中..."
                  : "开启无线调试 (5555)"
              }}
            </Button>
            <Button
              v-if="dev.is_wireless"
              variant="destructive"
              size="sm"
              :disabled="busyKey === `disc:${dev.serial}`"
              @click="handleDisconnect(dev.serial)"
            >
              <Unplug class="size-3.5" />
              断开
            </Button>
          </div>
        </div>
      </div>
    </Card>

    <Card v-if="selectedSerial" class="p-4">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div class="flex items-center gap-2 text-sm font-semibold">
          <Cpu class="size-4 text-primary" />
          <span>设备硬件看板</span>
          <Badge variant="secondary">{{ selectedSerial }}</Badge>
        </div>
        <Button
          variant="outline"
          size="xs"
          :disabled="loadingHw"
          @click="loadHardwareInfo"
        >
          <RefreshCw :class="['size-3', loadingHw ? 'animate-spin' : '']" />
          刷新状态
        </Button>
      </div>

      <div
        v-if="loadingHw && !hwInfo"
        class="py-4 text-center text-xs text-muted-foreground"
      >
        正在读取设备硬件与电池信息...
      </div>

      <div
        v-else-if="hwInfo"
        class="grid grid-cols-2 gap-2.5 text-xs sm:grid-cols-3 lg:grid-cols-6"
      >
        <div class="rounded-md border border-border bg-muted/35 p-2.5">
          <div class="text-[11px] text-muted-foreground">系统版本</div>
          <div class="mt-0.5 font-semibold">
            Android {{ hwInfo.android_version || "-" }}
          </div>
          <div class="text-[10px] text-muted-foreground">
            SDK {{ hwInfo.sdk_int || "-" }} · {{ hwInfo.selinux }}
          </div>
        </div>

        <div class="rounded-md border border-border bg-muted/35 p-2.5">
          <div class="flex items-center gap-1 text-[11px] text-muted-foreground">
            <BatteryCharging class="size-3" />
            <span>电池状态</span>
          </div>
          <div class="mt-0.5 font-semibold">
            {{ hwInfo.battery_level }} · {{ hwInfo.battery_temp }}
          </div>
          <div class="text-[10px] text-muted-foreground">
            {{ hwInfo.battery_status }}
          </div>
        </div>

        <div class="rounded-md border border-border bg-muted/35 p-2.5">
          <div class="text-[11px] text-muted-foreground">处理器架构</div>
          <div class="mt-0.5 truncate font-semibold" :title="hwInfo.abi">
            {{ hwInfo.abi || "-" }}
          </div>
          <div class="text-[10px] text-muted-foreground">
            {{ hwInfo.cpu_cores }}
          </div>
        </div>

        <div class="rounded-md border border-border bg-muted/35 p-2.5">
          <div class="text-[11px] text-muted-foreground">运行内存</div>
          <div class="mt-0.5 font-semibold">共 {{ hwInfo.memory_total }}</div>
          <div class="text-[10px] text-muted-foreground">
            可用 {{ hwInfo.memory_avail }}
          </div>
        </div>

        <div class="rounded-md border border-border bg-muted/35 p-2.5">
          <div class="flex items-center gap-1 text-[11px] text-muted-foreground">
            <HardDrive class="size-3" />
            <span>/data 存储</span>
          </div>
          <div class="mt-0.5 text-[11px] font-semibold leading-snug">
            {{ hwInfo.storage_summary }}
          </div>
        </div>

        <div class="rounded-md border border-border bg-muted/35 p-2.5">
          <div class="text-[11px] text-muted-foreground">屏幕与安全补丁</div>
          <div class="mt-0.5 font-semibold">
            {{ hwInfo.screen_size }} · {{ hwInfo.screen_density }}
          </div>
          <div class="text-[10px] text-muted-foreground">
            补丁 {{ hwInfo.security_patch || "-" }}
          </div>
        </div>
      </div>
    </Card>

    <div class="grid grid-cols-1 gap-4 md:grid-cols-2">
      <Card class="p-4">
        <div class="mb-2.5 text-sm font-semibold">手动无线连接</div>
        <div class="flex gap-2">
          <Input
            v-model="connectAddr"
            placeholder="输入 IP:端口（如 192.168.1.100:5555）"
            @enter="handleConnect()"
          />
          <Button
            :disabled="busyKey?.startsWith('conn:')"
            @click="handleConnect()"
          >
            <Link class="size-3.5" />
            连接
          </Button>
        </div>

        <div v-if="wirelessHistory.length > 0" class="mt-3 flex flex-col gap-1.5">
          <div class="flex items-center gap-1 text-[11px] text-muted-foreground">
            <History class="size-3" />
            <span>历史无线地址（点击一键重连）</span>
          </div>
          <div class="flex flex-wrap gap-1.5">
            <div
              v-for="item in wirelessHistory"
              :key="item.address"
              class="inline-flex items-center rounded-md border border-border bg-muted/40 text-[11px]"
            >
              <button
                type="button"
                class="inline-flex items-center gap-1.5 px-2 py-1 font-mono transition-colors hover:bg-accent cursor-pointer"
                :disabled="busyKey === `conn:${item.address}`"
                @click="handleConnect(item.address)"
              >
                <span>{{ item.address }}</span>
                <span v-if="item.note" class="font-sans text-[10px] text-muted-foreground">
                  ({{ item.note }})
                </span>
              </button>
              <button
                type="button"
                class="border-l border-border px-1.5 py-1 text-muted-foreground transition-colors hover:text-destructive cursor-pointer"
                title="移除历史地址"
                @click="removeWirelessAddress(item.address)"
              >
                <X class="size-3" />
              </button>
            </div>
          </div>
        </div>
      </Card>

      <Card class="p-4">
        <div class="mb-2.5 flex items-center justify-between gap-2">
          <span class="text-sm font-semibold">Android 11+ 无线配对</span>
          <Button variant="secondary" size="xs" @click="qrDialogOpen = true">
            <QrCode class="size-3" />
            二维码配对
          </Button>
        </div>
        <div class="flex gap-2">
          <Input
            v-model="pairAddr"
            placeholder="配对 IP:端口"
            class="flex-1"
          />
          <Input
            v-model="pairCode"
            placeholder="6 位配对码"
            class="w-32"
            @enter="handlePair"
          />
          <Button :disabled="busyKey === 'pair'" @click="handlePair">
            配对
          </Button>
        </div>
      </Card>
    </div>

    <Card class="p-4">
      <div class="mb-3 text-sm font-semibold">
        局域网 mDNS 无线调试发现 (Android 11+)
      </div>

      <div
        v-if="mdnsServices.length === 0"
        class="rounded-md border border-dashed border-border py-8 text-center text-xs text-muted-foreground"
      >
        暂未发现 mDNS 无线调试服务（请确保手机和电脑在同一 Wi-Fi 并开启「无线调试」）
      </div>

      <div v-else class="flex flex-col gap-2">
        <div
          v-for="svc in mdnsServices"
          :key="`${svc.instance_name}:${svc.address}`"
          class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border px-3 py-2"
        >
          <div class="flex flex-wrap items-center gap-2 text-xs">
            <Badge :variant="svc.is_pairing ? 'warning' : 'info'">
              {{ svc.is_pairing ? "配对服务" : "连接服务" }}
            </Badge>
            <span class="font-medium select-text">{{ svc.address }}</span>
            <span class="text-[11px] text-muted-foreground">
              {{ svc.instance_name }} ({{ svc.service_type }})
            </span>
          </div>

          <Button
            v-if="svc.is_pairing"
            variant="outline"
            size="sm"
            @click="fillPairAddress(svc.address)"
          >
            填入配对框
          </Button>
          <Button
            v-else-if="isMdnsServiceConnected(svc)"
            variant="secondary"
            size="sm"
            disabled
          >
            已连接
          </Button>
          <Button
            v-else
            size="sm"
            :disabled="busyKey === `conn:${svc.address}`"
            @click="handleConnect(svc.address)"
          >
            立即连接
          </Button>
        </div>
      </div>
    </Card>

    <QrPairDialog v-model="qrDialogOpen" @connected="emit('refresh')" />
  </div>
</template>
