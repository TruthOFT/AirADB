import { invoke } from "@tauri-apps/api/core";
import type {
  AppPackageInfo,
  DebugEnvInfo,
  Device,
  DeviceBrief,
  DeviceHardwareInfo,
  ForegroundInfo,
  FridaStatus,
  LocalDirResponse,
  MdnsService,
  PackageListEntry,
  PortRule,
  ProcessItem,
  RemoteEntry,
  ScrcpyDetectResult,
  ScrcpyStartOptions,
  ScrcpyStartResult,
} from "./types";

export const adbApi = {
  listDevices: () => invoke<Device[]>("adb_list_devices"),
  listDevicesBrief: () => invoke<DeviceBrief[]>("adb_list_devices_brief"),
  listMdns: () => invoke<MdnsService[]>("adb_list_mdns"),
  checkMdns: () => invoke<string>("adb_check_mdns"),
  getHardwareInfo: (serial: string) =>
    invoke<DeviceHardwareInfo>("adb_get_hardware_info", { serial }),
  enableWifiDebug: (serial: string) =>
    invoke<string>("adb_enable_wifi_debug", { serial }),
  connect: (address: string) => invoke<string>("adb_connect", { address }),
  disconnect: (address: string) =>
    invoke<string>("adb_disconnect", { address }),
  pair: (address: string, code: string) =>
    invoke<string>("adb_pair", { address, code }),
  openExternalShell: (serial: string) =>
    invoke<void>("adb_open_external_shell", { serial }),
  sendKeyevent: (serial: string, keycode: number) =>
    invoke<void>("adb_send_keyevent", { serial, keycode }),
  setRotation: (serial: string, mode: "portrait" | "landscape" | "auto") =>
    invoke<string>("adb_set_rotation", { serial, mode }),
  takeScreenshot: (serial: string) =>
    invoke<string>("adb_take_screenshot", { serial }),
  copyScreenshot: (serial: string) =>
    invoke<string>("adb_copy_screenshot", { serial }),
  captureScreenBytes: (serial: string) =>
    invoke<number[]>("adb_capture_screen_bytes", { serial }),
};

export const themeApi = {
  readWindowsWallpaper: () => invoke<number[]>("theme_read_windows_wallpaper"),
};

export const fsApi = {
  localInit: () => invoke<LocalDirResponse>("fs_local_init"),
  listLocal: (path: string) => invoke<LocalDirResponse>("fs_list_local", { path }),
  mkdirLocal: (parentDir: string, name: string) =>
    invoke<string>("fs_mkdir_local", { parentDir, name }),
  renameLocal: (oldPath: string, newName: string) =>
    invoke<string>("fs_rename_local", { oldPath, newName }),
  listRemote: (serial: string, remoteDir: string) =>
    invoke<RemoteEntry[]>("fs_list_remote", { serial, remoteDir }),
  mkdirRemote: (serial: string, remoteDir: string, name: string) =>
    invoke<string>("fs_mkdir_remote", { serial, remoteDir, name }),
  renameRemote: (serial: string, remotePath: string, newName: string) =>
    invoke<string>("fs_rename_remote", { serial, remotePath, newName }),
  pushPaths: (serial: string, localPaths: string[], remoteDir: string) =>
    invoke<string>("fs_push_paths", { serial, localPaths, remoteDir }),
  pullPaths: (serial: string, remotePaths: string[], localDir: string) =>
    invoke<string>("fs_pull_paths", { serial, remotePaths, localDir }),
  removeRemote: (serial: string, remotePath: string) =>
    invoke<string>("fs_remove_remote", { serial, remotePath }),
};

export const ptyApi = {
  spawn: (serial: string, rows: number, cols: number) =>
    invoke<number>("pty_spawn", { serial, rows, cols }),
  write: (sessionId: number, data: number[]) =>
    invoke<void>("pty_write", { sessionId, data }),
  resize: (sessionId: number, rows: number, cols: number) =>
    invoke<void>("pty_resize", { sessionId, rows, cols }),
  close: (sessionId?: number) =>
    invoke<void>("pty_close", { sessionId: sessionId ?? null }),
};

export const scrcpyApi = {
  detect: () => invoke<ScrcpyDetectResult>("scrcpy_detect"),
  start: (opts: ScrcpyStartOptions) =>
    invoke<ScrcpyStartResult>("scrcpy_start", { opts }),
  stop: () => invoke<void>("scrcpy_stop"),
};

export const reApi = {
  getForeground: (serial: string) =>
    invoke<ForegroundInfo>("re_get_foreground", { serial }),
  listPackages: (serial: string, thirdPartyOnly: boolean) =>
    invoke<PackageListEntry[]>("re_list_packages", { serial, thirdPartyOnly }),
  getAppIcon: (serial: string, packageName: string, apkPath?: string | null) =>
    invoke<string | null>("re_get_app_icon", {
      serial,
      packageName,
      apkPath: apkPath ?? null,
    }),
  inspectPackage: (serial: string, packageName: string) =>
    invoke<AppPackageInfo>("re_inspect_package", { serial, packageName }),
  installApkPaths: (
    serial: string,
    apkPaths: string[],
    replace: boolean,
    downgrade: boolean,
    grantAll: boolean,
    asSplit = false,
  ) =>
    invoke<string>("re_install_apk_paths", {
      serial,
      apkPaths,
      replace,
      downgrade,
      grantAll,
      asSplit,
    }),
  pickAndInstallApk: (
    serial: string,
    replace: boolean,
    downgrade: boolean,
    grantAll: boolean,
    asSplit = false,
  ) =>
    invoke<string | null>("re_pick_and_install_apk", {
      serial,
      replace,
      downgrade,
      grantAll,
      asSplit,
    }),
  pullPackageApk: (serial: string, packageName: string) =>
    invoke<string>("re_pull_package_apk", { serial, packageName }),
  launchApp: (serial: string, packageName: string) =>
    invoke<string>("re_launch_app", { serial, packageName }),
  forceStopApp: (serial: string, packageName: string) =>
    invoke<string>("re_force_stop_app", { serial, packageName }),
  clearAppData: (serial: string, packageName: string) =>
    invoke<string>("re_clear_app_data", { serial, packageName }),
  uninstallApp: (serial: string, packageName: string) =>
    invoke<string>("re_uninstall_app", { serial, packageName }),
  listPorts: (serial: string) => invoke<PortRule[]>("re_list_ports", { serial }),
  addPort: (serial: string, direction: string, local: string, remote: string) =>
    invoke<string>("re_add_port", { serial, direction, local, remote }),
  removePort: (serial: string, direction: string, target: string) =>
    invoke<string>("re_remove_port", { serial, direction, target }),
  clearPorts: (serial: string) => invoke<string>("re_clear_ports", { serial }),
  listProcesses: (serial: string) =>
    invoke<ProcessItem[]>("re_list_processes", { serial }),
  listProcessSo: (serial: string, pid: number, filter: string) =>
    invoke<string[]>("re_list_process_so", { serial, pid, filter }),
  killProcess: (serial: string, pid: number) =>
    invoke<string>("re_kill_process", { serial, pid }),
  fridaStatus: (serial: string) =>
    invoke<FridaStatus>("re_frida_status", { serial }),
  fridaStart: (serial: string, remoteBin: string) =>
    invoke<string>("re_frida_start", { serial, remoteBin }),
  fridaStop: (serial: string) => invoke<string>("re_frida_stop", { serial }),
  fridaPush: (serial: string) =>
    invoke<string | null>("re_frida_push", { serial }),
  ceStatus: (serial: string, port: number) =>
    invoke<FridaStatus>("re_ce_status", { serial, port }),
  ceStart: (serial: string, remoteBin: string, port: number) =>
    invoke<string>("re_ce_start", { serial, remoteBin, port }),
  ceStop: (serial: string) => invoke<string>("re_ce_stop", { serial }),
  cePush: (serial: string) =>
    invoke<string | null>("re_ce_push", { serial }),
  getDebugEnv: (serial: string) =>
    invoke<DebugEnvInfo>("re_get_debug_env", { serial }),
  setProxy: (serial: string, proxyAddr: string) =>
    invoke<string>("re_set_proxy", { serial, proxyAddr }),
  toggleDevFlag: (serial: string, kind: "layout" | "touches", enable: boolean) =>
    invoke<string>("re_toggle_dev_flag", { serial, kind, enable }),
  runSnippet: (serial: string, commandLine: string) =>
    invoke<string>("re_run_snippet", { serial, commandLine }),
  logcatStart: (serial: string) =>
    invoke<number>("re_logcat_start", { serial }),
  logcatStop: () => invoke<void>("re_logcat_stop"),
  logcatExport: (lines: string[]) =>
    invoke<string>("re_logcat_export", { lines }),
};
