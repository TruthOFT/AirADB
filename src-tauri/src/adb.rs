use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows 上隐藏子进程黑色控制台窗口的标志 (`CREATE_NO_WINDOW`)
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// ADB 设备连接状态
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Device,
    Unauthorized,
    Offline,
    Authorizing,
    Unknown(String),
}

impl Status {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "device" => Self::Device,
            "unauthorized" => Self::Unauthorized,
            "offline" => Self::Offline,
            "authorizing" => Self::Authorizing,
            other => Self::Unknown(other.to_string()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Device => "在线".to_string(),
            Self::Unauthorized => "未授权".to_string(),
            Self::Offline => "离线".to_string(),
            Self::Authorizing => "认证中".to_string(),
            Self::Unknown(s) => s.clone(),
        }
    }
}

/// 一台已识别的 ADB 设备
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub serial: String,
    pub status: Status,
    pub status_label: String,
    pub is_online: bool,
    pub model: Option<String>,
    pub ip: Option<String>,
    pub mac: Option<String>,
    pub is_wireless: bool,
}

/// 用于前端轻量轮询比较的摘要结构
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceBrief {
    pub serial: String,
    pub status: Status,
}

/// 通过 `adb mdns services` 发现的局域网无线调试服务 (Android 11+)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MdnsService {
    pub instance_name: String,
    pub service_type: String,
    pub address: String,
    pub is_pairing: bool,
}

/// Android 设备目录中的单条文件/文件夹信息
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: String,
    pub permissions: String,
}

/// 执行 `adb` 子命令，返回标准输出文本；出错时返回可读错误信息。
pub fn exec_adb(args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("adb");
    cmd.args(args);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("无法启动 adb（请确认已安装并加入 PATH）: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if !output.status.success() {
        let msg = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            format!("adb 返回错误退出码: {:?}", output.status.code())
        };
        return Err(msg);
    }

    Ok(stdout)
}

/// 快速列出当前 `adb devices` 的序列号与状态（不查询型号/IP，适合后台定时轮询）。
pub fn list_devices_brief() -> Result<Vec<DeviceBrief>, String> {
    let output = exec_adb(&["devices"])?;
    Ok(parse_devices_output(&output)
        .into_iter()
        .map(|d| DeviceBrief {
            serial: d.serial,
            status: d.status,
        })
        .collect())
}

/// 列出当前 `adb devices` 中的所有设备，并为在线设备补充型号、Wi-Fi IP 与 MAC。
pub fn list_devices() -> Result<Vec<Device>, String> {
    let output = exec_adb(&["devices"])?;
    let mut devices = parse_devices_output(&output);

    for dev in &mut devices {
        if dev.is_online {
            dev.model = get_device_model(&dev.serial);
            dev.ip = get_device_ip(&dev.serial).ok();
            dev.mac = get_device_mac(&dev.serial);
        }
    }

    Ok(devices)
}

/// 发现局域网内的 Android 11+ mDNS 无线调试广播服务。
pub fn list_mdns_services() -> Result<Vec<MdnsService>, String> {
    let output = exec_adb(&["mdns", "services"])?;
    Ok(parse_mdns_output(&output))
}

/// 检查当前 `adb` 的 mDNS 后台发现能力是否可用。
pub fn check_mdns_status() -> Result<String, String> {
    let output = exec_adb(&["mdns", "check"])?;
    let trimmed = output.trim().to_string();
    if trimmed.to_ascii_lowercase().contains("error")
        || trimmed.to_ascii_lowercase().contains("unavailable")
    {
        return Err(trimmed);
    }
    Ok(trimmed)
}

/// 将指定 USB 设备一键开启无线调试并连接（端口固定 5555）。
pub fn enable_wifi_debug(serial: &str) -> Result<String, String> {
    let ip = get_device_ip(serial)?;
    exec_adb(&["-s", serial, "tcpip", "5555"])?;

    std::thread::sleep(Duration::from_millis(800));

    let target = format!("{ip}:5555");
    connect(&target)?;
    Ok(target)
}

/// 连接指定 `IP:端口` 的无线 ADB 设备。
pub fn connect(address: &str) -> Result<String, String> {
    let address = address.trim();
    if address.is_empty() {
        return Err("请输入 IP:端口".to_string());
    }
    let out = exec_adb(&["connect", address])?;
    let trimmed = out.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("failed") || lower.contains("cannot") || lower.contains("unable") {
        return Err(trimmed.to_string());
    }
    Ok(trimmed.to_string())
}

/// 断开指定无线 ADB 设备。
pub fn disconnect(address: &str) -> Result<String, String> {
    let out = exec_adb(&["disconnect", address.trim()])?;
    Ok(out.trim().to_string())
}

/// Android 11+ 无线调试配对（`adb pair <IP:端口> <6位配对码>`）。
pub fn pair(address: &str, code: &str) -> Result<String, String> {
    let address = address.trim();
    let code = code.trim();
    if address.is_empty() || code.is_empty() {
        return Err("请输入配对 IP:端口 与 6 位配对码".to_string());
    }
    let out = exec_adb(&["pair", address, code])?;
    let trimmed = out.trim();
    if trimmed.to_ascii_lowercase().contains("failed") {
        return Err(trimmed.to_string());
    }
    Ok(trimmed.to_string())
}

/// 在 Windows 系统独立窗口打开原生 CMD 并直接连入手机 `adb shell`。
pub fn open_external_shell(serial: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/c", "start", "cmd", "/k", "adb", "-s", serial, "shell"])
            .spawn()
            .map_err(|e| format!("无法打开系统终端: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = serial;
        Err("当前仅支持在 Windows 打开外部 cmd 终端".to_string())
    }
}

/// 向手机发送按键事件 (`adb -s <serial> shell input keyevent <code>`)。
pub fn send_keyevent(serial: &str, keycode: u16) -> Result<(), String> {
    let code = keycode.to_string();
    exec_adb(&["-s", serial, "shell", "input", "keyevent", &code])?;
    Ok(())
}

/// 切换手机屏幕方向：`portrait`（强制竖屏）、`landscape`（强制横屏）、`auto`（自动旋转）。
pub fn set_rotation(serial: &str, mode: &str) -> Result<String, String> {
    match mode {
        "portrait" => {
            exec_adb(&["-s", serial, "shell", "settings", "put", "system", "accelerometer_rotation", "0"])?;
            exec_adb(&["-s", serial, "shell", "settings", "put", "system", "user_rotation", "0"])?;
            Ok("已切换为强制竖屏".to_string())
        }
        "landscape" => {
            exec_adb(&["-s", serial, "shell", "settings", "put", "system", "accelerometer_rotation", "0"])?;
            exec_adb(&["-s", serial, "shell", "settings", "put", "system", "user_rotation", "1"])?;
            Ok("已切换为强制横屏".to_string())
        }
        "auto" => {
            exec_adb(&["-s", serial, "shell", "settings", "put", "system", "accelerometer_rotation", "1"])?;
            Ok("已恢复自动旋转".to_string())
        }
        other => Err(format!("不支持的旋转模式: {other}")),
    }
}

/// 截取当前手机屏幕并返回原始 PNG 字节流。
pub fn capture_screenshot_bytes(serial: &str) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("adb");
    cmd.args(["-s", serial, "exec-out", "screencap", "-p"]);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("无法执行 adb 截屏: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "手机截屏失败".to_string()
        } else {
            stderr
        });
    }

    let png_magic = b"\x89PNG\r\n\x1a\n";
    if output.stdout.starts_with(png_magic) {
        Ok(output.stdout)
    } else {
        Err("未收到有效的 PNG 截屏数据（请确认设备屏幕已解锁或在线）".to_string())
    }
}

/// 截取当前手机屏幕为 PNG 文件并保存到本地目录（返回保存后的完整路径）。
pub fn take_screenshot(serial: &str, save_dir: &Path) -> Result<String, String> {
    let bytes = capture_screenshot_bytes(serial)?;

    std::fs::create_dir_all(save_dir)
        .map_err(|e| format!("创建截屏保存目录失败: {e}"))?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let safe_serial: String = serial
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(20)
        .collect();
    let filename = format!("AirADB_{safe_serial}_{ts}.png");
    let dest = save_dir.join(filename);
    std::fs::write(&dest, &bytes).map_err(|e| format!("保存截屏文件失败: {e}"))?;
    Ok(dest.to_string_lossy().to_string())
}

/// 截取当前手机屏幕并直接写入 Windows 系统剪贴板（可直接在其他软件 Ctrl+V 粘贴）。
pub fn copy_screenshot_to_clipboard(serial: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        let bytes = capture_screenshot_bytes(serial)?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let temp_path =
            std::env::temp_dir().join(format!("airadb_clip_{}_{ts}.png", std::process::id()));
        std::fs::write(&temp_path, &bytes)
            .map_err(|e| format!("写入临时截屏失败: {e}"))?;

        let path_q = temp_path.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
             $img = [System.Drawing.Image]::FromFile('{path_q}'); \
             $bmp = New-Object System.Drawing.Bitmap($img); \
             [System.Windows.Forms.Clipboard]::SetImage($bmp); \
             $bmp.Dispose(); \
             $img.Dispose()"
        );

        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", &script]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output();
        let _ = std::fs::remove_file(&temp_path);

        let out = out.map_err(|e| format!("写入剪贴板失败: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "写入系统剪贴板失败".to_string()
            } else {
                err
            });
        }

        Ok("截屏已复制到 Windows 剪贴板，可直接 Ctrl+V 粘贴".to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = serial;
        Err("当前仅支持在 Windows 写入系统剪贴板".to_string())
    }
}

/// 列出手机指定目录下的文件与子目录（基于 `ls -la`）。
pub fn list_remote_dir(serial: &str, remote_dir: &str) -> Result<Vec<RemoteEntry>, String> {
    let dir = normalize_remote_path(remote_dir);
    let quoted = shell_quote(&format!("{}/", dir.trim_end_matches('/')));
    let out = exec_adb(&["-s", serial, "shell", "ls", "-la", &quoted])?;
    Ok(parse_ls_output(&out))
}

/// 将本地多个文件或文件夹推送到手机指定目录。
pub fn push_paths(
    serial: &str,
    local_paths: &[PathBuf],
    remote_dir: &str,
) -> Result<String, String> {
    if local_paths.is_empty() {
        return Err("未选择本地文件或文件夹".to_string());
    }
    let dir = normalize_remote_path(remote_dir);
    let mut logs = Vec::new();

    for path in local_paths {
        let local_str = path.to_string_lossy().to_string();
        let out = exec_adb(&["-s", serial, "push", &local_str, &dir])?;
        let line = out.lines().last().unwrap_or(out.trim()).trim();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| local_str.clone());
        if line.is_empty() {
            logs.push(format!("已推送 {name}"));
        } else {
            logs.push(format!("{name}: {line}"));
        }
    }

    Ok(logs.join("；"))
}

/// 从手机拉取多个文件或文件夹到本地指定目录。
pub fn pull_paths(
    serial: &str,
    remote_paths: &[String],
    local_dir: &Path,
) -> Result<String, String> {
    if remote_paths.is_empty() {
        return Err("未选择手机文件或文件夹".to_string());
    }
    if !local_dir.is_dir() {
        return Err(format!("本地目标目录不存在: {}", local_dir.display()));
    }

    let mut logs = Vec::new();
    for remote in remote_paths {
        let norm_remote = normalize_remote_path(remote);
        let name = norm_remote
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("item");
        let target = local_dir.join(name);
        let target_str = target.to_string_lossy().to_string();
        let out = exec_adb(&["-s", serial, "pull", &norm_remote, &target_str])?;
        let line = out.lines().last().unwrap_or(out.trim()).trim();
        if line.is_empty() {
            logs.push(format!("已拉取 {name}"));
        } else {
            logs.push(format!("{name}: {line}"));
        }
    }

    Ok(logs.join("；"))
}

/// 删除手机上的文件或目录。
pub fn remove_remote(serial: &str, remote_path: &str) -> Result<String, String> {
    let norm = normalize_remote_path(remote_path);
    if norm == "/" {
        return Err("禁止删除根目录 /".to_string());
    }
    let quoted = shell_quote(&norm);
    exec_adb(&["-s", serial, "shell", "rm", "-rf", &quoted])?;
    Ok(format!("已删除 {norm}"))
}

/// 在手机指定目录新建文件夹。
pub fn mkdir_remote(serial: &str, remote_dir: &str, name: &str) -> Result<String, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() || clean_name.contains('/') || clean_name.contains('\\') || clean_name == "." || clean_name == ".." {
        return Err("请输入合法的文件夹名称".to_string());
    }
    let full = if normalize_remote_path(remote_dir) == "/" {
        format!("/{clean_name}")
    } else {
        format!("{}/{clean_name}", normalize_remote_path(remote_dir))
    };
    let quoted = shell_quote(&full);
    exec_adb(&["-s", serial, "shell", "mkdir", "-p", &quoted])?;
    Ok(format!("已创建手机目录 {full}"))
}

/// 重命名手机上的文件或文件夹。
pub fn rename_remote(serial: &str, remote_path: &str, new_name: &str) -> Result<String, String> {
    let clean_name = new_name.trim();
    if clean_name.is_empty() || clean_name.contains('/') || clean_name.contains('\\') || clean_name == "." || clean_name == ".." {
        return Err("请输入合法的新名称".to_string());
    }
    let src = normalize_remote_path(remote_path);
    if src == "/" {
        return Err("不能重命名根目录".to_string());
    }
    let parent = match src.rsplit_once('/') {
        Some(("", _)) => "/",
        Some((p, _)) => p,
        None => "/",
    };
    let dst = if parent == "/" {
        format!("/{clean_name}")
    } else {
        format!("{parent}/{clean_name}")
    };
    let q_src = shell_quote(&src);
    let q_dst = shell_quote(&dst);
    exec_adb(&["-s", serial, "shell", "mv", &q_src, &q_dst])?;
    Ok(format!("已重命名为 {clean_name}"))
}

/// 设备硬件与系统状态看板信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceHardwareInfo {
    pub brand: String,
    pub model: String,
    pub android_version: String,
    pub sdk_int: String,
    pub security_patch: String,
    pub abi: String,
    pub cpu_cores: String,
    pub memory_total: String,
    pub memory_avail: String,
    pub storage_summary: String,
    pub screen_size: String,
    pub screen_density: String,
    pub battery_level: String,
    pub battery_temp: String,
    pub battery_status: String,
    pub selinux: String,
}

/// 读取设备的硬件、电池、内存、存储、屏幕与系统信息。
pub fn get_device_hardware_info(serial: &str) -> Result<DeviceHardwareInfo, String> {
    let prop = |key: &str| -> String {
        exec_adb(&["-s", serial, "shell", "getprop", key])
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };

    let brand = prop("ro.product.brand");
    let model = prop("ro.product.model");
    let android_version = prop("ro.build.version.release");
    let sdk_int = prop("ro.build.version.sdk");
    let security_patch = prop("ro.build.version.security_patch");
    let abi = {
        let l = prop("ro.product.cpu.abilist");
        if l.is_empty() { prop("ro.product.cpu.abi") } else { l }
    };

    let cpu_cores = exec_adb(&["-s", serial, "shell", "nproc"])
        .map(|s| format!("{} 核", s.trim()))
        .unwrap_or_else(|_| "未知".to_string());

    let mem_raw = exec_adb(&["-s", serial, "shell", "cat", "/proc/meminfo"]).unwrap_or_default();
    let (memory_total, memory_avail) = parse_meminfo(&mem_raw);

    let df_raw = exec_adb(&["-s", serial, "shell", "df", "-h", "/data"]).unwrap_or_default();
    let storage_summary = parse_df_storage(&df_raw);

    let screen_size = exec_adb(&["-s", serial, "shell", "wm", "size"])
        .map(|s| {
            s.lines()
                .last()
                .unwrap_or("")
                .split(':')
                .last()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_else(|_| "未知".to_string());

    let screen_density = exec_adb(&["-s", serial, "shell", "wm", "density"])
        .map(|s| {
            let val = s.lines().last().unwrap_or("").split(':').last().unwrap_or("").trim();
            if val.is_empty() { "未知".to_string() } else { format!("{val} dpi") }
        })
        .unwrap_or_else(|_| "未知".to_string());

    let bat_raw = exec_adb(&["-s", serial, "shell", "dumpsys", "battery"]).unwrap_or_default();
    let (battery_level, battery_temp, battery_status) = parse_battery_info(&bat_raw);

    let selinux = exec_adb(&["-s", serial, "shell", "getenforce"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Unknown".to_string());

    Ok(DeviceHardwareInfo {
        brand,
        model,
        android_version,
        sdk_int,
        security_patch,
        abi,
        cpu_cores,
        memory_total,
        memory_avail,
        storage_summary,
        screen_size,
        screen_density,
        battery_level,
        battery_temp,
        battery_status,
        selinux,
    })
}

pub(crate) fn parse_meminfo(raw: &str) -> (String, String) {
    let mut total_kb: Option<u64> = None;
    let mut avail_kb: Option<u64> = None;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val_str) = parts.next() else { continue };
        let Ok(kb) = val_str.parse::<u64>() else { continue };
        if key == "MemTotal:" {
            total_kb = Some(kb);
        } else if key == "MemAvailable:" {
            avail_kb = Some(kb);
        }
    }
    let fmt_gb = |kb: Option<u64>| match kb {
        Some(v) => format!("{:.2} GB", (v as f64) / (1024.0 * 1024.0)),
        None => "未知".to_string(),
    };
    (fmt_gb(total_kb), fmt_gb(avail_kb))
}

pub(crate) fn parse_df_storage(raw: &str) -> String {
    for line in raw.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 5 {
            // Size Used Avail Use%
            return format!("已用 {} / 共 {} (剩余 {})", cols[2], cols[1], cols[3]);
        }
    }
    "未知".to_string()
}

pub(crate) fn parse_battery_info(raw: &str) -> (String, String, String) {
    let mut level = "未知".to_string();
    let mut temp = "未知".to_string();
    let mut status_code: Option<&str> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if let Some(v) = line.strip_prefix("level:") {
            level = format!("{}%", v.trim());
        } else if let Some(v) = line.strip_prefix("temperature:") {
            if let Ok(t) = v.trim().parse::<f64>() {
                temp = format!("{:.1}°C", t / 10.0);
            }
        } else if let Some(v) = line.strip_prefix("status:") {
            status_code = Some(v.trim());
        }
    }
    let status = match status_code {
        Some("2") => "充电中",
        Some("3") => "未充电",
        Some("4") => "未充电",
        Some("5") => "已充满",
        _ => "未知",
    }
    .to_string();
    (level, temp, status)
}

pub fn normalize_remote_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    let mut normalized = trimmed.replace('\\', "/");
    if !normalized.starts_with('/') {
        normalized.insert(0, '/');
    }
    while normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    normalized
}

fn shell_quote(s: &str) -> String {
    let escaped = s.replace('\'', "'\\''");
    format!("'{escaped}'")
}

fn get_device_model(serial: &str) -> Option<String> {
    exec_adb(&["-s", serial, "shell", "getprop", "ro.product.model"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn get_device_ip(serial: &str) -> Result<String, String> {
    let out = exec_adb(&["-s", serial, "shell", "ip", "-f", "inet", "addr", "show", "wlan0"])
        .map_err(|e| format!("读取设备 Wi-Fi IP 失败（请确认手机已连 Wi-Fi）: {e}"))?;
    parse_wlan_ip(&out)
        .ok_or_else(|| "未检测到 wlan0 的 IPv4 地址，请确认手机已连接 Wi-Fi".to_string())
}

fn get_device_mac(serial: &str) -> Option<String> {
    let out = exec_adb(&["-s", serial, "shell", "ip", "link", "show", "wlan0"]).ok()?;
    parse_wlan_mac(&out)
}

fn looks_like_wireless_serial(serial: &str) -> bool {
    if serial.contains("._adb-tls-connect._tcp") || serial.contains("._adb._tcp") {
        return true;
    }
    if let Some((host, port)) = serial.rsplit_once(':') {
        return !host.is_empty() && port.parse::<u16>().is_ok();
    }
    false
}

pub(crate) fn parse_devices_output(output: &str) -> Vec<Device> {
    let mut devices = Vec::new();
    for raw in output.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = line.split_once('\t').or_else(|| {
            let mut ws = line.split_whitespace();
            Some((ws.next()?, ws.next()?))
        });
        if let Some((serial, raw_status)) = parsed {
            let serial = serial.trim().to_string();
            let status = Status::parse(raw_status);
            let status_label = status.label();
            let is_online = status == Status::Device;
            let is_wireless = looks_like_wireless_serial(&serial);
            devices.push(Device {
                serial,
                status,
                status_label,
                is_online,
                model: None,
                ip: None,
                mac: None,
                is_wireless,
            });
        }
    }
    devices
}

pub(crate) fn parse_wlan_ip(output: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("inet ") {
            if let Some(cidr) = rest.split_whitespace().next() {
                if let Some((ip, _prefix)) = cidr.split_once('/') {
                    return Some(ip.to_string());
                }
                return Some(cidr.to_string());
            }
        }
    }
    None
}

pub(crate) fn parse_wlan_mac(output: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("link/ether ") {
            if let Some(mac) = rest.split_whitespace().next() {
                return Some(mac.to_ascii_uppercase());
            }
        }
    }
    None
}

pub(crate) fn parse_mdns_output(output: &str) -> Vec<MdnsService> {
    let mut services = Vec::new();
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("List of discovered") {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 {
            let service_type = parts[1].to_string();
            let is_pairing = service_type.contains("pairing");
            services.push(MdnsService {
                instance_name: parts[0].to_string(),
                service_type,
                address: parts[2].to_string(),
                is_pairing,
            });
        }
    }
    services
}

pub(crate) fn parse_ls_output(output: &str) -> Vec<RemoteEntry> {
    let mut entries = Vec::new();
    for raw in output.lines() {
        let line = raw.trim_end();
        if line.is_empty() || line.starts_with("total ") {
            continue;
        }
        let mut fields = Vec::with_capacity(7);
        let mut rest = line;
        for _ in 0..7 {
            rest = rest.trim_start();
            if let Some((col, tail)) = rest.split_once(char::is_whitespace) {
                fields.push(col);
                rest = tail;
            } else {
                fields.clear();
                break;
            }
        }
        if fields.len() < 7 {
            continue;
        }

        let permissions = fields[0];
        let is_dir = permissions.starts_with('d');
        let is_symlink = permissions.starts_with('l');
        let size = fields[4].to_string();

        let raw_name = rest.trim_start();
        let name = if is_symlink {
            raw_name
                .split_once(" -> ")
                .map(|(n, _)| n)
                .unwrap_or(raw_name)
        } else {
            raw_name
        };

        if name.is_empty() || name == "." || name == ".." {
            continue;
        }

        entries.push(RemoteEntry {
            name: name.to_string(),
            is_dir,
            is_symlink,
            size,
            permissions: permissions.to_string(),
        });
    }

    entries.sort_by(|a, b| {
        (b.is_dir || b.is_symlink)
            .cmp(&(a.is_dir || a.is_symlink))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_devices_output() {
        let raw = "List of devices attached\n\
                   R58M123ABC\tdevice\n\
                   192.168.1.25:5555\tunauthorized\n\
                   adb-ABC._adb-tls-connect._tcp\tdevice\n";
        let devs = parse_devices_output(raw);
        assert_eq!(devs.len(), 3);
        assert!(!devs[0].is_wireless);
        assert!(devs[0].is_online);
        assert!(devs[1].is_wireless);
        assert_eq!(devs[1].status, Status::Unauthorized);
        assert!(devs[2].is_wireless);
    }

    #[test]
    fn test_parse_ls_output() {
        let raw = "\
total 16
drwxrwx--- 4 u0_a123 media_rw 3452 2026-11-28 10:20 Download
-rw-rw---- 1 u0_a123 media_rw 1048576 2026-11-28 10:21 my photo.jpg
lrwxrwxrwx 1 root root 11 2026-11-28 10:00 sdcard -> /mnt/sdcard
";
        let entries = parse_ls_output(raw);
        assert_eq!(entries.len(), 3);
        assert!(entries[0].is_dir);
        assert_eq!(entries[0].name, "Download");
        assert!(entries[1].is_symlink);
        assert_eq!(entries[1].name, "sdcard");
        assert_eq!(entries[2].name, "my photo.jpg");
    }

    #[test]
    fn test_normalize_remote_path() {
        assert_eq!(normalize_remote_path("/sdcard/"), "/sdcard");
        assert_eq!(normalize_remote_path("sdcard\\Download\\"), "/sdcard/Download");
        assert_eq!(normalize_remote_path("/"), "/");
    }

    #[test]
    fn test_parse_mdns_output() {
        let raw = "\
List of discovered mdns services
studio-k9x2m8p1q4\t_adb-tls-pairing._tcp\t192.168.31.9:37451
adb-EXAMPLEDEVICE001-abc123\t_adb-tls-connect._tcp\t192.168.31.9:42575
";
        let svcs = parse_mdns_output(raw);
        assert_eq!(svcs.len(), 2);
        assert_eq!(svcs[0].instance_name, "studio-k9x2m8p1q4");
        assert!(svcs[0].is_pairing);
        assert_eq!(svcs[0].address, "192.168.31.9:37451");
        assert!(!svcs[1].is_pairing);
        assert_eq!(svcs[1].address, "192.168.31.9:42575");
    }
}
