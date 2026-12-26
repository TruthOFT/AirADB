import { ref, watch } from "vue";
import type { Device } from "@/types";

export interface WirelessHistoryEntry {
  address: string;
  note?: string;
  lastConnectedAt: number;
}

const ALIAS_STORAGE_KEY = "airadb_device_aliases_v1";
const WIRELESS_STORAGE_KEY = "airadb_wireless_history_v1";

function loadAliases(): Record<string, string> {
  try {
    const raw = localStorage.getItem(ALIAS_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      return parsed as Record<string, string>;
    }
  } catch {
    // ignore storage errors
  }
  return {};
}

function loadWirelessHistory(): WirelessHistoryEntry[] {
  try {
    const raw = localStorage.getItem(WIRELESS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      return parsed.filter(
        (x): x is WirelessHistoryEntry =>
          x &&
          typeof x.address === "string" &&
          typeof x.lastConnectedAt === "number",
      );
    }
  } catch {
    // ignore storage errors
  }
  return [];
}

const deviceAliases = ref<Record<string, string>>(loadAliases());
const wirelessHistory = ref<WirelessHistoryEntry[]>(loadWirelessHistory());

watch(
  deviceAliases,
  (val) => {
    try {
      localStorage.setItem(ALIAS_STORAGE_KEY, JSON.stringify(val));
    } catch {
      // ignore storage errors
    }
  },
  { deep: true },
);

watch(
  wirelessHistory,
  (val) => {
    try {
      localStorage.setItem(WIRELESS_STORAGE_KEY, JSON.stringify(val));
    } catch {
      // ignore storage errors
    }
  },
  { deep: true },
);

/** 从 mDNS serial (`adb-<hw>-<rand>._adb-tls-connect._tcp`) 提取硬件序列号，实现 USB/无线备注互通 */
function extractHardwareId(serial: string): string | null {
  if (serial.startsWith("adb-") && serial.includes("._adb-tls-")) {
    const withoutPrefix = serial.slice(4);
    const serviceIdx = withoutPrefix.indexOf("._adb-tls-");
    if (serviceIdx > 0) {
      const base = withoutPrefix.slice(0, serviceIdx);
      const lastDash = base.lastIndexOf("-");
      if (lastDash > 0) {
        return base.slice(0, lastDash);
      }
      return base;
    }
  }
  return null;
}

export function getDeviceCanonicalKey(dev: Device): string {
  const mdnsHw = extractHardwareId(dev.serial);
  if (mdnsHw) return `hw:${mdnsHw}`;
  if (!dev.is_wireless) return `hw:${dev.serial}`;
  if (dev.mac) return `mac:${dev.mac.toUpperCase()}`;
  return `ser:${dev.serial}`;
}

export function getDeviceAlias(dev: Device): string {
  const map = deviceAliases.value;
  const primary = getDeviceCanonicalKey(dev);
  if (map[primary]) return map[primary];
  if (dev.mac && map[`mac:${dev.mac.toUpperCase()}`]) {
    return map[`mac:${dev.mac.toUpperCase()}`];
  }
  return map[`ser:${dev.serial}`] ?? "";
}

export function setDeviceAlias(dev: Device, alias: string) {
  const cleaned = alias.trim();
  const key = getDeviceCanonicalKey(dev);
  const next = { ...deviceAliases.value };
  if (!cleaned) {
    delete next[key];
    if (dev.mac) delete next[`mac:${dev.mac.toUpperCase()}`];
    delete next[`ser:${dev.serial}`];
  } else {
    next[key] = cleaned;
    if (dev.mac) {
      next[`mac:${dev.mac.toUpperCase()}`] = cleaned;
    }
  }
  deviceAliases.value = next;
}

export function formatDeviceLabel(dev: Device): string {
  const alias = getDeviceAlias(dev);
  const base = `${dev.model || "Android"} (${dev.serial})`;
  return alias ? `[${alias}] ${base}` : base;
}

export function recordWirelessAddress(address: string, note?: string) {
  const cleaned = address.trim();
  if (!cleaned || !cleaned.includes(":")) return;

  const existing = wirelessHistory.value.find(
    (item) => item.address.toLowerCase() === cleaned.toLowerCase(),
  );
  const resolvedNote = note?.trim() || existing?.note;

  const next = wirelessHistory.value.filter(
    (item) => item.address.toLowerCase() !== cleaned.toLowerCase(),
  );
  next.unshift({
    address: cleaned,
    note: resolvedNote || undefined,
    lastConnectedAt: Date.now(),
  });
  wirelessHistory.value = next.slice(0, 10);
}

export function removeWirelessAddress(address: string) {
  wirelessHistory.value = wirelessHistory.value.filter(
    (item) => item.address.toLowerCase() !== address.toLowerCase(),
  );
}

export function useDevicePrefs() {
  return {
    deviceAliases,
    wirelessHistory,
    getDeviceAlias,
    setDeviceAlias,
    formatDeviceLabel,
    recordWirelessAddress,
    removeWirelessAddress,
  };
}
