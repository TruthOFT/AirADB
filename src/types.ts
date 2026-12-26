export type DeviceStatus =
  | "device"
  | "unauthorized"
  | "offline"
  | "authorizing"
  | { unknown: string };

export interface Device {
  serial: string;
  status: DeviceStatus;
  status_label: string;
  is_online: boolean;
  model: string | null;
  ip: string | null;
  mac: string | null;
  is_wireless: boolean;
}

export interface DeviceBrief {
  serial: string;
  status: DeviceStatus;
}

export interface MdnsService {
  instance_name: string;
  service_type: string;
  address: string;
  is_pairing: boolean;
}

export interface DeviceHardwareInfo {
  brand: string;
  model: string;
  android_version: string;
  sdk_int: string;
  security_patch: string;
  abi: string;
  cpu_cores: string;
  memory_total: string;
  memory_avail: string;
  storage_summary: string;
  screen_size: string;
  screen_density: string;
  battery_level: string;
  battery_temp: string;
  battery_status: string;
  selinux: string;
}

export interface RemoteEntry {
  name: string;
  is_dir: boolean;
  is_symlink: boolean;
  size: string;
  permissions: string;
}

export interface LocalEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  size_label: string;
}

export interface LocalRoot {
  label: string;
  path: string;
}

export interface LocalDirResponse {
  current_path: string;
  parent_path: string | null;
  entries: LocalEntry[];
  roots: LocalRoot[];
}

export interface PtyOutputPayload {
  session_id: number;
  data: number[];
}

export interface PtyExitPayload {
  session_id: number;
}

export interface ScrcpyDetectResult {
  found: boolean;
  path: string | null;
  version: string | null;
  major_version: number;
}

export interface ScrcpyStartOptions {
  serial: string;
  video_bit_rate_mbps: number;
  max_fps: number;
  max_size: number;
  orientation: string;
  always_on_top: boolean;
  stay_awake: boolean;
  turn_screen_off: boolean;
  fullscreen: boolean;
  sync_clipboard: boolean;
  no_audio: boolean;
  record_video: boolean;
  window_title: string | null;
}

export interface ScrcpyStartResult {
  session_id: number;
  record_path: string | null;
}

export interface ScrcpyLogPayload {
  session_id: number;
  stream: string;
  line: string;
}

export interface ScrcpyExitPayload {
  session_id: number;
  code: number | null;
}

export interface ForegroundInfo {
  package_name: string;
  activity: string;
  pid: number | null;
  raw_line: string;
}

export interface PackageListEntry {
  package_name: string;
  apk_path: string | null;
}

export interface AppPackageInfo {
  package_name: string;
  apk_path: string | null;
  version_name: string | null;
  version_code: string | null;
  uid: string | null;
  target_sdk: string | null;
}

export interface PortRule {
  direction: "forward" | "reverse" | string;
  serial: string;
  local: string;
  remote: string;
}

export interface ProcessItem {
  user: string;
  pid: number;
  ppid: number | null;
  name: string;
}

export interface FridaStatus {
  binaries: string[];
  running_pids: number[];
  port_forwarded: boolean;
}

export interface DebugEnvInfo {
  selinux: string;
  root_status: string;
  debuggable: string;
  http_proxy: string;
  local_pc_ip: string | null;
}

export interface LogcatBatchPayload {
  session_id: number;
  lines: string[];
}

export type ActiveTab =
  | "devices"
  | "mirror"
  | "apps"
  | "debug"
  | "terminal"
  | "files";
