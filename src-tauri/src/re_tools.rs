use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::adb::exec_adb;
use crate::local_fs::default_local_dir;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForegroundInfo {
    pub package_name: String,
    pub activity: String,
    pub pid: Option<u32>,
    pub raw_line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPackageInfo {
    pub package_name: String,
    pub apk_path: Option<String>,
    pub version_name: Option<String>,
    pub version_code: Option<String>,
    pub uid: Option<String>,
    pub target_sdk: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortRule {
    pub direction: String, // "forward" | "reverse"
    pub serial: String,
    pub local: String,
    pub remote: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessItem {
    pub user: String,
    pub pid: u32,
    pub ppid: Option<u32>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FridaStatus {
    pub binaries: Vec<String>,
    pub running_pids: Vec<u32>,
    pub port_forwarded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebugEnvInfo {
    pub selinux: String,
    pub root_status: String,
    pub debuggable: String,
    pub http_proxy: String,
    pub local_pc_ip: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct LogcatBatchPayload {
    pub session_id: u64,
    pub lines: Vec<String>,
}

struct ActiveLogcat {
    id: u64,
    child: Child,
}

pub struct LogcatManager {
    next_id: AtomicU64,
    active: Mutex<Option<ActiveLogcat>>,
}

impl LogcatManager {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            active: Mutex::new(None),
        }
    }

    pub fn start(&self, app: AppHandle, serial: String) -> Result<u64, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut cmd = Command::new("adb");
        cmd.args(["-s", &serial, "logcat", "-v", "time", "-T", "150"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("无法启动 adb logcat: {e}"))?;

        let stdout = child.stdout.take();

        {
            let mut guard = self
                .active
                .lock()
                .map_err(|_| "Logcat 状态锁异常".to_string())?;
            if let Some(mut old) = guard.take() {
                let _ = old.child.kill();
                let _ = old.child.wait();
            }
            *guard = Some(ActiveLogcat { id, child });
        }

        if let Some(out) = stdout {
            let app_out = app.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                let mut batch = Vec::with_capacity(32);
                let mut last_flush = std::time::Instant::now();

                for line_res in reader.lines() {
                    let Ok(line) = line_res else {
                        break;
                    };
                    batch.push(line);
                    if batch.len() >= 25 || last_flush.elapsed().as_millis() >= 60 {
                        let _ = app_out.emit(
                            "logcat-batch",
                            LogcatBatchPayload {
                                session_id: id,
                                lines: std::mem::take(&mut batch),
                            },
                        );
                        last_flush = std::time::Instant::now();
                    }
                }
                if !batch.is_empty() {
                    let _ = app_out.emit(
                        "logcat-batch",
                        LogcatBatchPayload {
                            session_id: id,
                            lines: batch,
                        },
                    );
                }

                let state = app_out.state::<LogcatManager>();
                if let Ok(mut guard) = state.active.lock() {
                    if guard.as_ref().is_some_and(|a| a.id == id) {
                        if let Some(mut a) = guard.take() {
                            let _ = a.child.wait();
                        }
                    }
                }
            });
        }

        Ok(id)
    }

    pub fn stop(&self) -> Result<(), String> {
        let mut guard = self
            .active
            .lock()
            .map_err(|_| "Logcat 状态锁异常".to_string())?;
        if let Some(mut active) = guard.take() {
            let _ = active.child.kill();
            let _ = active.child.wait();
        }
        Ok(())
    }
}

impl Default for LogcatManager {
    fn default() -> Self {
        Self::new()
    }
}

/// 抓取当前手机前台 Activity、包名与进程 PID。
pub fn get_foreground_info(serial: &str) -> Result<ForegroundInfo, String> {
    let probe_args: [&[&str]; 5] = [
        &["-s", serial, "shell", "dumpsys", "window", "displays"],
        &["-s", serial, "shell", "dumpsys", "activity", "activities"],
        &["-s", serial, "shell", "dumpsys", "window", "windows"],
        &["-s", serial, "shell", "dumpsys", "window"],
        &["-s", serial, "shell", "dumpsys", "activity", "top"],
    ];

    let mut parsed: Option<ForegroundInfo> = None;
    let mut last_err: Option<String> = None;

    for args in probe_args {
        match exec_adb(args) {
            Ok(out) => {
                if let Some(info) = parse_foreground_output(&out) {
                    parsed = Some(info);
                    break;
                }
            }
            Err(err) => {
                last_err = Some(err);
            }
        }
    }

    let mut info = parsed.ok_or_else(|| {
        last_err.unwrap_or_else(|| {
            "未能解析到当前前台 Activity（请确认手机已亮屏解锁并处于应用界面）".to_string()
        })
    })?;

    if !info.package_name.is_empty() {
        if let Ok(pid_out) = exec_adb(&["-s", serial, "shell", "pidof", &info.package_name]) {
            info.pid = pid_out
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u32>().ok());
        }
    }

    Ok(info)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageListEntry {
    pub package_name: String,
    pub apk_path: Option<String>,
}

/// 列出已安装应用包名及其 `base.apk` 路径（基于 `pm list packages -f`）。
pub fn list_packages_with_paths(
    serial: &str,
    third_party_only: bool,
) -> Result<Vec<PackageListEntry>, String> {
    let out = if third_party_only {
        exec_adb(&["-s", serial, "shell", "pm", "list", "packages", "-3", "-f"])?
    } else {
        exec_adb(&["-s", serial, "shell", "pm", "list", "packages", "-f"])?
    };

    Ok(parse_packages_with_paths(&out))
}

pub(crate) fn parse_packages_with_paths(output: &str) -> Vec<PackageListEntry> {
    let mut pkgs = Vec::new();
    for raw in output.lines() {
        let Some(body) = raw.trim().strip_prefix("package:") else {
            continue;
        };
        let (apk_path, pkg) = match body.rsplit_once('=') {
            Some((path, name)) => (
                Some(path.trim().to_string()).filter(|s| !s.is_empty()),
                name.trim().to_string(),
            ),
            None => (None, body.trim().to_string()),
        };
        if !pkg.is_empty() {
            pkgs.push(PackageListEntry {
                package_name: pkg,
                apk_path,
            });
        }
    }
    pkgs.sort_by_key(|a| a.package_name.to_lowercase());
    pkgs
}

/// 获取指定包的 APK 路径、版本号、UID 与 targetSdk。
pub fn inspect_package(serial: &str, package_name: &str) -> Result<AppPackageInfo, String> {
    let apk_path = exec_adb(&["-s", serial, "shell", "pm", "path", package_name])
        .ok()
        .and_then(|out| {
            out.lines()
                .find_map(|l| l.trim().strip_prefix("package:").map(|s| s.trim().to_string()))
        });

    let dump = exec_adb(&["-s", serial, "shell", "dumpsys", "package", package_name])
        .unwrap_or_default();

    let mut version_name = None;
    let mut version_code = None;
    let mut uid = None;
    let mut target_sdk = None;

    for raw in dump.lines() {
        let line = raw.trim();
        if version_code.is_none() && line.starts_with("versionCode=") {
            for part in line.split_whitespace() {
                if let Some(v) = part.strip_prefix("versionCode=") {
                    version_code = Some(v.to_string());
                } else if let Some(v) = part.strip_prefix("targetSdk=") {
                    target_sdk = Some(v.to_string());
                }
            }
        } else if version_name.is_none() && line.starts_with("versionName=") {
            version_name = line
                .strip_prefix("versionName=")
                .map(|s| s.trim().to_string());
        } else if uid.is_none() && (line.starts_with("userId=") || line.starts_with("uid=")) {
            uid = line
                .split_once('=')
                .map(|(_, v)| v.split_whitespace().next().unwrap_or("").to_string())
                .filter(|s| !s.is_empty());
        }
    }

    Ok(AppPackageInfo {
        package_name: package_name.to_string(),
        apk_path,
        version_name,
        version_code,
        uid,
        target_sdk,
    })
}

fn sanitize_filename_part(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ if c.is_control() => '_',
            _ => c,
        })
        .collect()
}

pub(crate) fn build_versioned_apk_stem(
    package_name: &str,
    version_name: Option<&str>,
    version_code: Option<&str>,
) -> String {
    let pkg = sanitize_filename_part(package_name);
    let vname = version_name
        .map(sanitize_filename_part)
        .filter(|s| !s.is_empty());
    let vcode = version_code
        .map(|s| s.split_whitespace().next().unwrap_or(s))
        .map(sanitize_filename_part)
        .filter(|s| !s.is_empty());

    match (vname, vcode) {
        (Some(vn), Some(vc)) => format!("{pkg}_v{vn}({vc})"),
        (Some(vn), None) => format!("{pkg}_v{vn}"),
        (None, Some(vc)) => format!("{pkg}_c{vc}"),
        (None, None) => pkg,
    }
}

pub(crate) fn looks_like_split_apks(paths: &[String]) -> bool {
    if paths.len() <= 1 {
        return false;
    }
    paths.iter().any(|p| {
        let fname = PathBuf::from(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        fname == "base.apk" || fname.starts_with("split_") || fname.contains(".config.")
    })
}

fn push_install_flags<'a>(args: &mut Vec<&'a str>, replace: bool, downgrade: bool, grant_all: bool) {
    if replace {
        args.push("-r");
    }
    if downgrade {
        args.push("-d");
    }
    if grant_all {
        args.push("-g");
    }
}

fn exec_install_multiple(
    serial: &str,
    apk_paths: &[String],
    replace: bool,
    downgrade: bool,
    grant_all: bool,
) -> Result<String, String> {
    let mut args = vec!["-s", serial, "install-multiple"];
    push_install_flags(&mut args, replace, downgrade, grant_all);
    for p in apk_paths {
        args.push(p.as_str());
    }
    let out = exec_adb(&args)?;
    let line = out.lines().last().unwrap_or(out.trim()).trim();
    Ok(format!("Split APK ({} 个切片): {line}", apk_paths.len()))
}

fn extract_apks_from_bundle(bundle_path: &str) -> Result<(PathBuf, Vec<String>), String> {
    #[cfg(windows)]
    {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let temp_dir =
            std::env::temp_dir().join(format!("airadb_split_{}_{ts}", std::process::id()));
        std::fs::create_dir_all(&temp_dir)
            .map_err(|e| format!("创建临时解压目录失败: {e}"))?;

        let bundle_q = bundle_path.replace('\'', "''");
        let dir_q = temp_dir.to_string_lossy().replace('\'', "''");
        let script = format!(
            r#"
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead('{bundle_q}')
try {{
  $i = 0
  foreach ($entry in $zip.Entries) {{
    if ($entry.FullName -match '\.apk$') {{
      $i++
      $base = [System.IO.Path]::GetFileName($entry.FullName)
      if ([string]::IsNullOrWhiteSpace($base)) {{ continue }}
      $dest = Join-Path '{dir_q}' ("$i" + "_" + $base)
      [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dest, $true)
      Write-Output $dest
    }}
  }}
}} finally {{
  $zip.Dispose()
}}
"#
        );

        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Command", &script]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd
            .output()
            .map_err(|e| format!("解压 Split 包失败: {e}"))?;
        if !out.status.success() {
            let _ = std::fs::remove_dir_all(&temp_dir);
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "无法读取 .apks/.xapk 压缩包".to_string()
            } else {
                err
            });
        }

        let extracted: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if extracted.is_empty() {
            let _ = std::fs::remove_dir_all(&temp_dir);
            return Err("压缩包内未找到任何 .apk 文件".to_string());
        }
        Ok((temp_dir, extracted))
    }
    #[cfg(not(windows))]
    {
        let _ = bundle_path;
        Err("当前仅支持在 Windows 解压 .apks/.xapk".to_string())
    }
}

/// 安装一个或多个本地 `.apk` / `.apks` / `.xapk` 或 Split APK 目录。
pub fn install_apk_paths(
    serial: &str,
    apk_paths: &[String],
    replace: bool,
    downgrade: bool,
    grant_all: bool,
    as_split: bool,
) -> Result<String, String> {
    if apk_paths.is_empty() {
        return Err("未提供 APK 文件路径".to_string());
    }

    let mut logs = Vec::new();
    let mut standalone_apks: Vec<String> = Vec::new();

    for raw_path in apk_paths {
        let p = PathBuf::from(raw_path);
        let lower = raw_path.to_ascii_lowercase();

        if p.is_dir() {
            let mut dir_apks: Vec<String> = std::fs::read_dir(&p)
                .map_err(|e| format!("读取目录失败: {e}"))?
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|fp| {
                    fp.is_file()
                        && fp
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
                })
                .map(|fp| fp.to_string_lossy().to_string())
                .collect();
            dir_apks.sort();
            if dir_apks.is_empty() {
                return Err(format!("目录内未找到 .apk 文件: {raw_path}"));
            }
            if dir_apks.len() > 1 {
                logs.push(exec_install_multiple(
                    serial,
                    &dir_apks,
                    replace,
                    downgrade,
                    grant_all,
                )?);
            } else {
                standalone_apks.extend(dir_apks);
            }
        } else if lower.ends_with(".apks") || lower.ends_with(".xapk") {
            let (temp_dir, extracted) = extract_apks_from_bundle(raw_path)?;
            let res = exec_install_multiple(serial, &extracted, replace, downgrade, grant_all);
            let _ = std::fs::remove_dir_all(&temp_dir);
            let msg = res?;
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| raw_path.clone());
            logs.push(format!("{name} -> {msg}"));
        } else {
            standalone_apks.push(raw_path.clone());
        }
    }

    if !standalone_apks.is_empty() {
        if standalone_apks.len() > 1 && (as_split || looks_like_split_apks(&standalone_apks)) {
            logs.push(exec_install_multiple(
                serial,
                &standalone_apks,
                replace,
                downgrade,
                grant_all,
            )?);
        } else {
            for apk in &standalone_apks {
                let mut args = vec!["-s", serial, "install"];
                push_install_flags(&mut args, replace, downgrade, grant_all);
                args.push(apk.as_str());
                let out = exec_adb(&args)?;
                let name = PathBuf::from(apk)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| apk.clone());
                let line = out.lines().last().unwrap_or(out.trim()).trim();
                logs.push(format!("{name}: {line}"));
            }
        }
    }

    Ok(logs.join("；"))
}

/// 弹出 Windows 文件选择框选择 `.apk` / `.apks` / `.xapk`（支持多选 Split APK）并安装。
pub fn pick_and_install_apk(
    serial: &str,
    replace: bool,
    downgrade: bool,
    grant_all: bool,
    as_split: bool,
) -> Result<Option<String>, String> {
    let Some(apks) = pick_windows_files(
        "选择要安装的 APK（可多选 Split APK 或 .apks/.xapk）",
        "Android 安装包 (*.apk;*.apks;*.xapk)|*.apk;*.apks;*.xapk",
    )? else {
        return Ok(None);
    };
    let msg = install_apk_paths(serial, &apks, replace, downgrade, grant_all, as_split)?;
    Ok(Some(msg))
}

/// 将指定包名的 APK（单包按版本号命名；Split APK 全量拉取到版本号目录）提取到电脑桌面。
pub fn pull_package_apk(serial: &str, package_name: &str) -> Result<String, String> {
    let path_out = exec_adb(&["-s", serial, "shell", "pm", "path", package_name])?;
    let remote_apks: Vec<String> = path_out
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    if remote_apks.is_empty() {
        return Err(format!("未找到 {package_name} 的安装包路径"));
    }

    let info = inspect_package(serial, package_name).ok();
    let stem = build_versioned_apk_stem(
        package_name,
        info.as_ref().and_then(|i| i.version_name.as_deref()),
        info.as_ref().and_then(|i| i.version_code.as_deref()),
    );

    if remote_apks.len() == 1 {
        let dest = default_local_dir().join(format!("{stem}.apk"));
        let dest_str = dest.to_string_lossy().to_string();
        exec_adb(&["-s", serial, "pull", &remote_apks[0], &dest_str])?;
        Ok(dest_str)
    } else {
        let split_dir = default_local_dir().join(format!("{stem}_splits"));
        std::fs::create_dir_all(&split_dir)
            .map_err(|e| format!("创建 Split APK 导出目录失败: {e}"))?;
        for (idx, remote) in remote_apks.iter().enumerate() {
            let fname = remote
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("split_{idx}.apk"));
            let dest = split_dir.join(fname);
            let dest_str = dest.to_string_lossy().to_string();
            exec_adb(&["-s", serial, "pull", remote, &dest_str])?;
        }
        Ok(format!(
            "{}（共 {} 个 Split APK）",
            split_dir.to_string_lossy(),
            remote_apks.len()
        ))
    }
}

pub fn launch_app(serial: &str, package_name: &str) -> Result<String, String> {
    exec_adb(&[
        "-s",
        serial,
        "shell",
        "monkey",
        "-p",
        package_name,
        "-c",
        "android.intent.category.LAUNCHER",
        "1",
    ])?;
    Ok(format!("已启动 {package_name}"))
}

pub fn force_stop_app(serial: &str, package_name: &str) -> Result<String, String> {
    exec_adb(&["-s", serial, "shell", "am", "force-stop", package_name])?;
    Ok(format!("已强行停止 {package_name}"))
}

pub fn clear_app_data(serial: &str, package_name: &str) -> Result<String, String> {
    let out = exec_adb(&["-s", serial, "shell", "pm", "clear", package_name])?;
    Ok(format!("{package_name}: {}", out.trim()))
}

pub fn uninstall_app(serial: &str, package_name: &str) -> Result<String, String> {
    let out = exec_adb(&["-s", serial, "uninstall", package_name])?;
    Ok(format!("卸载 {package_name}: {}", out.trim()))
}

/// 列出当前 `adb forward` 与 `adb reverse` 规则。
pub fn list_port_rules(serial: &str) -> Result<Vec<PortRule>, String> {
    let mut rules = Vec::new();
    if let Ok(fwd) = exec_adb(&["forward", "--list"]) {
        rules.extend(parse_port_rules("forward", &fwd, serial));
    }
    if let Ok(rev) = exec_adb(&["-s", serial, "reverse", "--list"]) {
        rules.extend(parse_port_rules("reverse", &rev, serial));
    }
    Ok(rules)
}

pub fn add_port_rule(
    serial: &str,
    direction: &str,
    local: &str,
    remote: &str,
) -> Result<String, String> {
    let local = local.trim();
    let remote = remote.trim();
    if local.is_empty() || remote.is_empty() {
        return Err("请填写本地端口与远端端口（如 tcp:27042）".to_string());
    }
    match direction {
        "forward" => {
            exec_adb(&["-s", serial, "forward", local, remote])?;
            Ok(format!("已添加 forward: {local} -> {remote}"))
        }
        "reverse" => {
            exec_adb(&["-s", serial, "reverse", remote, local])?;
            Ok(format!("已添加 reverse: 手机 {remote} -> 电脑 {local}"))
        }
        other => Err(format!("不支持的映射方向: {other}")),
    }
}

pub fn remove_port_rule(serial: &str, direction: &str, target: &str) -> Result<String, String> {
    match direction {
        "forward" => {
            exec_adb(&["-s", serial, "forward", "--remove", target])?;
            Ok(format!("已移除 forward {target}"))
        }
        "reverse" => {
            exec_adb(&["-s", serial, "reverse", "--remove", target])?;
            Ok(format!("已移除 reverse {target}"))
        }
        other => Err(format!("不支持的映射方向: {other}")),
    }
}

pub fn clear_all_port_rules(serial: &str) -> Result<String, String> {
    let _ = exec_adb(&["-s", serial, "forward", "--remove-all"]);
    let _ = exec_adb(&["-s", serial, "reverse", "--remove-all"]);
    Ok("已清空当前设备的全部 forward / reverse 端口规则".to_string())
}

/// 列出手机运行中的进程。
pub fn list_processes(serial: &str) -> Result<Vec<ProcessItem>, String> {
    let out = exec_adb(&["-s", serial, "shell", "ps", "-A", "-o", "USER,PID,PPID,NAME"])
        .or_else(|_| exec_adb(&["-s", serial, "shell", "ps", "-A"]))?;
    Ok(parse_process_output(&out))
}

/// 读取指定 PID 加载的 `.so` 动态库列表（优先 `su -c`，无 root 回退普通权限）。
pub fn list_process_so_maps(serial: &str, pid: u32, filter: &str) -> Result<Vec<String>, String> {
    let cmd_str = format!("cat /proc/{pid}/maps 2>/dev/null | grep '\\.so'");
    let out = exec_adb(&["-s", serial, "shell", "su", "-c", &cmd_str])
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| exec_adb(&["-s", serial, "shell", &cmd_str]).ok())
        .unwrap_or_default();

    if out.trim().is_empty() {
        return Err(format!(
            "未能读取 PID {pid} 的 .so 内存映射（可能需要 Root 权限或进程已退出）"
        ));
    }

    let q = filter.trim().to_lowercase();
    let mut libs = BTreeSet::new();
    for line in out.lines() {
        if let Some(path) = line.split_whitespace().last() {
            if path.contains(".so") && (q.is_empty() || path.to_lowercase().contains(&q)) {
                libs.insert(path.to_string());
            }
        }
    }
    Ok(libs.into_iter().collect())
}

pub fn kill_process(serial: &str, pid: u32) -> Result<String, String> {
    let pid_str = pid.to_string();
    let cmd_str = format!("kill -9 {pid_str}");
    if exec_adb(&["-s", serial, "shell", "su", "-c", &cmd_str]).is_ok()
        || exec_adb(&["-s", serial, "shell", "kill", "-9", &pid_str]).is_ok()
    {
        Ok(format!("已结束进程 PID {pid}"))
    } else {
        Err(format!("结束进程 PID {pid} 失败（可能权限不足）"))
    }
}

fn inspect_daemon_status(serial: &str, keyword: &str, port: u16) -> Result<FridaStatus, String> {
    let ls_out = exec_adb(&["-s", serial, "shell", "ls", "/data/local/tmp"]).unwrap_or_default();
    let binaries: Vec<String> = ls_out
        .split_whitespace()
        .filter(|name| name.to_lowercase().contains(keyword))
        .map(|s| format!("/data/local/tmp/{s}"))
        .collect();

    let procs = list_processes(serial).unwrap_or_default();
    let running_pids: Vec<u32> = procs
        .into_iter()
        .filter(|p| p.name.to_lowercase().contains(keyword))
        .map(|p| p.pid)
        .collect();

    let port_str = port.to_string();
    let rules = list_port_rules(serial).unwrap_or_default();
    let port_forwarded = rules
        .iter()
        .any(|r| r.direction == "forward" && r.remote.contains(&port_str));

    Ok(FridaStatus {
        binaries,
        running_pids,
        port_forwarded,
    })
}

fn stop_daemon(serial: &str, keyword: &str, label: &str) -> Result<String, String> {
    let status = inspect_daemon_status(serial, keyword, 0)?;
    if status.running_pids.is_empty() {
        return Ok(format!("当前未检测到运行中的 {label} 进程"));
    }
    for pid in status.running_pids {
        let _ = kill_process(serial, pid);
    }
    Ok(format!("已停止 {label} 进程"))
}

fn push_daemon_binary(
    serial: &str,
    dialog_title: &str,
    fallback_name: &str,
) -> Result<Option<String>, String> {
    let Some(local_file) = pick_windows_file(dialog_title, "所有文件 (*.*)|*.*")? else {
        return Ok(None);
    };
    let name = PathBuf::from(&local_file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| fallback_name.to_string());
    let dest = format!("/data/local/tmp/{name}");
    exec_adb(&["-s", serial, "push", &local_file, &dest])?;
    let _ = exec_adb(&["-s", serial, "shell", "chmod", "+x", &dest]);
    Ok(Some(dest))
}

/// 检测 `/data/local/tmp/` 下 frida-server、运行状态及 27042 转发状态。
pub fn get_frida_status(serial: &str) -> Result<FridaStatus, String> {
    inspect_daemon_status(serial, "frida", 27042)
}

pub fn start_frida_server(serial: &str, remote_bin: &str) -> Result<String, String> {
    let clean = remote_bin.trim();
    if clean.is_empty() {
        return Err("请先指定手机端 frida-server 路径".to_string());
    }
    exec_adb(&["-s", serial, "forward", "tcp:27042", "tcp:27042"])?;
    let launch_cmd = format!("su -c 'chmod +x {clean} && nohup {clean} >/dev/null 2>&1 &'");
    exec_adb(&["-s", serial, "shell", &launch_cmd])?;
    Ok(format!("已尝试启动 {clean} 并转发 tcp:27042"))
}

pub fn stop_frida_server(serial: &str) -> Result<String, String> {
    stop_daemon(serial, "frida", "frida-server")
}

pub fn push_frida_binary(serial: &str) -> Result<Option<String>, String> {
    push_daemon_binary(serial, "选择 frida-server 二进制文件", "frida-server")
}

/// 检测 `/data/local/tmp/` 下 Cheat Engine `ceserver`、运行状态及默认 52736 转发状态。
pub fn get_ceserver_status(serial: &str, port: u16) -> Result<FridaStatus, String> {
    inspect_daemon_status(serial, "ceserver", port)
}

pub fn start_ceserver(serial: &str, remote_bin: &str, port: u16) -> Result<String, String> {
    let clean = remote_bin.trim();
    if clean.is_empty() {
        return Err("请先指定手机端 ceserver 路径".to_string());
    }
    let port_spec = format!("tcp:{port}");
    exec_adb(&["-s", serial, "forward", &port_spec, &port_spec])?;
    let launch_cmd =
        format!("su -c 'chmod +x {clean} && nohup {clean} -p {port} >/dev/null 2>&1 &'");
    exec_adb(&["-s", serial, "shell", &launch_cmd])?;
    Ok(format!("已尝试启动 {clean} (-p {port}) 并转发 {port_spec}"))
}

pub fn stop_ceserver(serial: &str) -> Result<String, String> {
    stop_daemon(serial, "ceserver", "ceserver")
}

pub fn push_ceserver_binary(serial: &str) -> Result<Option<String>, String> {
    push_daemon_binary(serial, "选择 Cheat Engine ceserver 二进制文件", "ceserver")
}

/// 获取调试安全环境与当前全局 HTTP 代理设置。
pub fn get_debug_env_info(serial: &str) -> Result<DebugEnvInfo, String> {
    let debuggable = exec_adb(&["-s", serial, "shell", "getprop", "ro.debuggable"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let selinux = exec_adb(&["-s", serial, "shell", "getenforce"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Unknown".to_string());

    let root_status = if exec_adb(&["-s", serial, "shell", "su", "-c", "id"])
        .is_ok_and(|s| s.contains("uid=0"))
    {
        "已获 Root (uid=0)".to_string()
    } else if exec_adb(&["-s", serial, "shell", "which", "su"])
        .is_ok_and(|s| !s.trim().is_empty())
    {
        "存在 su（未授权或受限）".to_string()
    } else {
        "未 Root".to_string()
    };

    let http_proxy = exec_adb(&["-s", serial, "shell", "settings", "get", "global", "http_proxy"])
        .map(|s| {
            let t = s.trim();
            if t.is_empty() || t == "null" || t == ":0" {
                "未设置".to_string()
            } else {
                t.to_string()
            }
        })
        .unwrap_or_else(|_| "未知".to_string());

    Ok(DebugEnvInfo {
        selinux,
        root_status,
        debuggable: if debuggable == "1" {
            "1 (可全局调试)".to_string()
        } else {
            format!("{debuggable} (仅 debug 包可调)")
        },
        http_proxy,
        local_pc_ip: detect_local_lan_ip(),
    })
}

pub fn set_http_proxy(serial: &str, proxy_addr: &str) -> Result<String, String> {
    let trimmed = proxy_addr.trim();
    if trimmed.is_empty() {
        exec_adb(&["-s", serial, "shell", "settings", "put", "global", "http_proxy", ":0"])?;
        Ok("已清除手机全局 HTTP 代理".to_string())
    } else {
        exec_adb(&["-s", serial, "shell", "settings", "put", "global", "http_proxy", trimmed])?;
        Ok(format!("已设置手机全局 HTTP 代理: {trimmed}"))
    }
}

pub fn toggle_dev_flag(serial: &str, kind: &str, enable: bool) -> Result<String, String> {
    match kind {
        "layout" => {
            let val = if enable { "true" } else { "false" };
            exec_adb(&["-s", serial, "shell", "setprop", "debug.layout", val])?;
            let _ = exec_adb(&["-s", serial, "shell", "service", "call", "activity", "1599295570"]);
            Ok(if enable { "已开启显示布局边界" } else { "已关闭显示布局边界" }.to_string())
        }
        "touches" => {
            let val = if enable { "1" } else { "0" };
            exec_adb(&["-s", serial, "shell", "settings", "put", "system", "show_touches", val])?;
            Ok(if enable { "已开启显示触摸点" } else { "已关闭显示触摸点" }.to_string())
        }
        other => Err(format!("未知开关类型: {other}")),
    }
}

pub(crate) fn split_shell_tokens(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;

    for ch in input.chars() {
        match quote {
            Some(q) if ch == q => {
                quote = None;
            }
            Some(_) => {
                current.push(ch);
            }
            None if ch == '\'' || ch == '"' => {
                quote = Some(ch);
                has_token = true;
            }
            None if ch.is_whitespace() => {
                if has_token {
                    tokens.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            None => {
                current.push(ch);
                has_token = true;
            }
        }
    }

    if quote.is_some() {
        return Err("指令中存在未闭合的引号".to_string());
    }
    if has_token {
        tokens.push(current);
    }
    Ok(tokens)
}

/// 在指定设备上安全执行单条 ADB 快捷指令（支持 `adb ...` / `shell ...` 写法）。
pub fn run_adb_snippet(serial: &str, command_line: &str) -> Result<String, String> {
    let mut rest = command_line.trim();
    if rest.is_empty() {
        return Err("指令不能为空".to_string());
    }

    if let Some(after_adb) = rest.strip_prefix("adb") {
        if after_adb.is_empty() || after_adb.starts_with(char::is_whitespace) {
            rest = after_adb.trim_start();
        }
    }

    if let Some(after_s) = rest.strip_prefix("-s") {
        if after_s.starts_with(char::is_whitespace) {
            let trimmed = after_s.trim_start();
            if let Some((_, tail)) = trimmed.split_once(char::is_whitespace) {
                rest = tail.trim_start();
            } else {
                return Err("请填写完整的 adb 子命令（例如 shell ...）".to_string());
            }
        }
    }

    if rest.is_empty() {
        return Err("请填写完整的 adb 子命令（例如 shell ...）".to_string());
    }

    let out = if rest == "shell" {
        return Err("请输入要在手机 shell 中执行的命令".to_string());
    } else if let Some(after_shell) = rest.strip_prefix("shell") {
        if after_shell.starts_with(char::is_whitespace) {
            let remote_cmd = after_shell.trim_start();
            if remote_cmd.is_empty() {
                return Err("请输入要在手机 shell 中执行的命令".to_string());
            }
            exec_adb(&["-s", serial, "shell", remote_cmd])?
        } else {
            let tokens = split_shell_tokens(rest)?;
            let mut args: Vec<&str> = Vec::with_capacity(tokens.len() + 2);
            args.push("-s");
            args.push(serial);
            for t in &tokens {
                args.push(t.as_str());
            }
            exec_adb(&args)?
        }
    } else {
        let tokens = split_shell_tokens(rest)?;
        let mut args: Vec<&str> = Vec::with_capacity(tokens.len() + 2);
        args.push("-s");
        args.push(serial);
        for t in &tokens {
            args.push(t.as_str());
        }
        exec_adb(&args)?
    };

    let trimmed = out.trim_end();
    if trimmed.is_empty() {
        Ok("（执行完成，无标准输出）".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn export_logcat_to_desktop(lines: &[String]) -> Result<String, String> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let dest = default_local_dir().join(format!("AirADB_logcat_{ts}.log"));
    let content = lines.join("\n");
    std::fs::write(&dest, content).map_err(|e| format!("导出日志失败: {e}"))?;
    Ok(dest.to_string_lossy().to_string())
}

fn detect_local_lan_ip() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let addr = sock.local_addr().ok()?;
    Some(addr.ip().to_string())
}

fn run_file_dialog(title: &str, filter: &str, multiselect: bool) -> Result<Option<Vec<String>>, String> {
    #[cfg(windows)]
    {
        let title_q = title.replace('\'', "''");
        let filter_q = filter.replace('\'', "''");
        let multi_flag = if multiselect { "$true" } else { "$false" };
        let script = format!(
            r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = '{title_q}'
$dlg.Filter = '{filter_q}'
$dlg.Multiselect = {multi_flag}
if ($dlg.ShowDialog() -eq 'OK') {{ $dlg.FileNames | ForEach-Object {{ Write-Output $_ }} }}
"#
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", &script]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| format!("打开文件选择框失败: {e}"))?;
        let paths: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if paths.is_empty() {
            Ok(None)
        } else {
            Ok(Some(paths))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (title, filter, multiselect);
        Err("当前仅支持 Windows 文件选择框".to_string())
    }
}

fn pick_windows_file(title: &str, filter: &str) -> Result<Option<String>, String> {
    Ok(run_file_dialog(title, filter, false)?.and_then(|v| v.into_iter().next()))
}

fn pick_windows_files(title: &str, filter: &str) -> Result<Option<Vec<String>>, String> {
    run_file_dialog(title, filter, true)
}

fn extract_component_from_line(line: &str) -> Option<(String, String)> {
    for token in line.split(|c: char| c.is_whitespace() || c == '{' || c == '}') {
        let Some((pkg_raw, act_raw)) = token.split_once('/') else {
            continue;
        };
        let pkg = pkg_raw.trim();
        let act = act_raw
            .trim()
            .trim_end_matches(|c: char| c == ',' || c == ')' || c == ']');
        if !pkg.is_empty()
            && pkg.contains('.')
            && pkg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
            && !act.is_empty()
            && !act.contains('=')
        {
            let full_act = if act.starts_with('.') {
                format!("{pkg}{act}")
            } else {
                act.to_string()
            };
            return Some((pkg.to_string(), full_act));
        }
    }
    None
}

pub(crate) fn parse_foreground_output(output: &str) -> Option<ForegroundInfo> {
    let mut best: Option<(u8, ForegroundInfo)> = None;

    for raw in output.lines() {
        let line = raw.trim();
        let prio = if line.contains("mCurrentFocus=") {
            0
        } else if line.contains("topResumedActivity=") {
            1
        } else if line.contains("mResumedActivity:") || line.contains("ResumedActivity:") {
            2
        } else if line.contains("mTopFullscreenOpaqueWindowState=") {
            3
        } else if line.contains("mFocusedApp=") {
            4
        } else if line.starts_with("ACTIVITY ") {
            5
        } else {
            continue;
        };

        if let Some((package_name, activity)) = extract_component_from_line(line) {
            let candidate = ForegroundInfo {
                package_name,
                activity,
                pid: None,
                raw_line: line.to_string(),
            };
            if prio == 0 {
                return Some(candidate);
            }
            if best.as_ref().is_none_or(|(p, _)| prio < *p) {
                best = Some((prio, candidate));
            }
        }
    }

    best.map(|(_, info)| info)
}

pub(crate) fn parse_port_rules(direction: &str, output: &str, serial: &str) -> Vec<PortRule> {
    let mut rules = Vec::new();
    for raw in output.lines() {
        let parts: Vec<&str> = raw.split_whitespace().collect();
        if parts.len() >= 3 && (parts[0] == serial || direction == "reverse") {
            let (s, local, remote) = if parts[0] == serial {
                (parts[0].to_string(), parts[1].to_string(), parts[2].to_string())
            } else {
                (serial.to_string(), parts[1].to_string(), parts[2].to_string())
            };
            rules.push(PortRule {
                direction: direction.to_string(),
                serial: s,
                local,
                remote,
            });
        }
    }
    rules
}

pub(crate) fn parse_process_output(output: &str) -> Vec<ProcessItem> {
    let mut items = Vec::new();
    for raw in output.lines().skip(1) {
        let cols: Vec<&str> = raw.split_whitespace().collect();
        if cols.len() >= 4 {
            let user = cols[0].to_string();
            if let Ok(pid) = cols[1].parse::<u32>() {
                let ppid = cols[2].parse::<u32>().ok();
                let name = cols.last().unwrap_or(&"").to_string();
                if !name.is_empty() {
                    items.push(ProcessItem {
                        user,
                        pid,
                        ppid,
                        name,
                    });
                }
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_foreground_output() {
        let raw = "  mCurrentFocus=Window{a1b2c3d u0 com.haze.lab/com.haze.lab.MainActivity}\n";
        let info = parse_foreground_output(raw).unwrap();
        assert_eq!(info.package_name, "com.haze.lab");
        assert_eq!(info.activity, "com.haze.lab.MainActivity");

        let android15 = "  ResumedActivity: ActivityRecord{227791542 u0 com.haze.lab/.MainActivity t3168}\n";
        let info2 = parse_foreground_output(android15).unwrap();
        assert_eq!(info2.package_name, "com.haze.lab");
        assert_eq!(info2.activity, "com.haze.lab.MainActivity");

        let top_out = "  ACTIVITY com.tencent.mm/.ui.LauncherUI f2b7b37 pid=12328\n";
        let info3 = parse_foreground_output(top_out).unwrap();
        assert_eq!(info3.package_name, "com.tencent.mm");
        assert_eq!(info3.activity, "com.tencent.mm.ui.LauncherUI");
    }

    #[test]
    fn test_parse_process_output() {
        let raw = "USER           PID  PPID NAME\n\
                   root             1     0 init\n\
                   u0_a210      12345   800 com.haze.lab\n";
        let procs = parse_process_output(raw);
        assert_eq!(procs.len(), 2);
        assert_eq!(procs[1].pid, 12345);
        assert_eq!(procs[1].name, "com.haze.lab");
    }

    #[test]
    fn test_parse_port_rules() {
        let raw = "192.168.31.9:42575 tcp:27042 tcp:27042\nother tcp:1 tcp:2\n";
        let rules = parse_port_rules("forward", raw, "192.168.31.9:42575");
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].local, "tcp:27042");
    }

    #[test]
    fn test_parse_packages_with_paths() {
        let raw = "package:/data/app/~~abc==/com.haze.lab-xyz==/base.apk=com.haze.lab\n";
        let list = parse_packages_with_paths(raw);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].package_name, "com.haze.lab");
        assert_eq!(
            list[0].apk_path.as_deref(),
            Some("/data/app/~~abc==/com.haze.lab-xyz==/base.apk")
        );
    }

    #[test]
    fn test_versioned_apk_stem_and_split_detection() {
        assert_eq!(
            build_versioned_apk_stem("com.demo.app", Some("2.4.1"), Some("20401 targetSdk=34")),
            "com.demo.app_v2.4.1(20401)"
        );
        assert_eq!(
            build_versioned_apk_stem("com.demo.app", Some("1.0/beta:test"), None),
            "com.demo.app_v1.0_beta_test"
        );
        assert!(looks_like_split_apks(&[
            "C:\\apks\\base.apk".to_string(),
            "C:\\apks\\split_config.arm64_v8a.apk".to_string(),
        ]));
        assert!(!looks_like_split_apks(&[
            "C:\\apks\\app1.apk".to_string(),
            "C:\\apks\\app2.apk".to_string(),
        ]));
        assert_eq!(
            split_shell_tokens(r#"logcat -d -s "MyTag:V" 'Other:D'"#).unwrap(),
            vec!["logcat", "-d", "-s", "MyTag:V", "Other:D"]
        );
    }
}
