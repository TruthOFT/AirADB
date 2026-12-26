import { ref, watch } from "vue";

export interface CommandSnippet {
  id: string;
  title: string;
  category: string;
  command: string;
  description?: string;
}

const STORAGE_KEY = "airadb_command_snippets_v1";

export const DEFAULT_SNIPPETS: CommandSnippet[] = [
  {
    id: "apk-path",
    title: "查看 APK 路径",
    category: "逆向",
    command: "shell pm path {pkg}",
    description: "定位 base.apk 与 Split APK 切片路径",
  },
  {
    id: "pkg-pid",
    title: "查看应用 PID",
    category: "调试",
    command: "shell pidof {pkg}",
    description: "快速获取运行中进程 PID（供 Frida / CE 附加）",
  },
  {
    id: "pkg-ver",
    title: "版本与安装时间",
    category: "逆向",
    command:
      "shell dumpsys package {pkg} | grep -E 'versionName|versionCode|firstInstallTime|lastUpdateTime'",
    description: "核对应用版本号、SDK 与安装时间",
  },
  {
    id: "pkg-prefs",
    title: "沙盒 shared_prefs (Root)",
    category: "逆向",
    command: 'shell su -c "ls -la /data/data/{pkg}/shared_prefs/"',
    description: "列出目标应用私有目录下的 XML 配置文件",
  },
  {
    id: "pkg-settings",
    title: "打开应用详情页",
    category: "效率",
    command:
      "shell am start -a android.settings.APPLICATION_DETAILS_SETTINGS -d package:{pkg}",
    description: "直达手机系统设置里的应用信息/权限页面",
  },
  {
    id: "crash-log",
    title: "导出最近崩溃日志",
    category: "调试",
    command: "logcat -d -b crash -v time",
    description: "拉取最近的 FATAL EXCEPTION / Native Crash",
  },
  {
    id: "wlan-ip",
    title: "查看手机 Wi-Fi IP",
    category: "网络",
    command: "shell ip addr show wlan0 | grep 'inet '",
    description: "快速查看手机 wlan0 网卡局域网 IP",
  },
  {
    id: "top-window",
    title: "检查当前焦点窗口",
    category: "调试",
    command:
      "shell dumpsys window displays | grep -E 'mCurrentFocus|mFocusedApp'",
    description: "查看前台 Activity 与窗口焦点",
  },
];

function loadSnippets(): CommandSnippet[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_SNIPPETS.map((s) => ({ ...s }));
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed) && parsed.length > 0) {
      return parsed.filter(
        (x): x is CommandSnippet =>
          x &&
          typeof x.id === "string" &&
          typeof x.title === "string" &&
          typeof x.command === "string",
      );
    }
  } catch {
    // ignore storage errors
  }
  return DEFAULT_SNIPPETS.map((s) => ({ ...s }));
}

const snippets = ref<CommandSnippet[]>(loadSnippets());

watch(
  snippets,
  (val) => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(val));
    } catch {
      // ignore storage errors
    }
  },
  { deep: true },
);

export function resolveSnippetCommand(
  template: string,
  pkg: string,
  serial: string | null,
): string {
  return template
    .replaceAll("{pkg}", pkg.trim())
    .replaceAll("{serial}", (serial ?? "").trim());
}

export function useCommandSnippets() {
  function addSnippet(input: Omit<CommandSnippet, "id">) {
    const id = `custom_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
    snippets.value.unshift({
      id,
      title: input.title.trim(),
      category: input.category.trim() || "自定义",
      command: input.command.trim(),
      description: input.description?.trim() || undefined,
    });
  }

  function removeSnippet(id: string) {
    snippets.value = snippets.value.filter((s) => s.id !== id);
  }

  function resetDefaults() {
    snippets.value = DEFAULT_SNIPPETS.map((s) => ({ ...s }));
  }

  return {
    snippets,
    addSnippet,
    removeSnippet,
    resetDefaults,
  };
}
