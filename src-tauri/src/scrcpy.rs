use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::local_fs::default_local_dir;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrcpyDetectResult {
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub major_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrcpyStartOptions {
    pub serial: String,
    pub video_bit_rate_mbps: u32,
    pub max_fps: u32,
    pub max_size: u32,
    pub orientation: String,
    pub always_on_top: bool,
    pub stay_awake: bool,
    pub turn_screen_off: bool,
    pub fullscreen: bool,
    pub sync_clipboard: bool,
    pub no_audio: bool,
    pub record_video: bool,
    pub window_title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScrcpyStartResult {
    pub session_id: u64,
    pub record_path: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct ScrcpyLogPayload {
    pub session_id: u64,
    pub stream: String,
    pub line: String,
}

#[derive(Clone, Serialize)]
pub struct ScrcpyExitPayload {
    pub session_id: u64,
    pub code: Option<i32>,
}

struct ActiveScrcpy {
    id: u64,
    child: Child,
}

pub struct ScrcpyManager {
    next_id: AtomicU64,
    active: Mutex<Option<ActiveScrcpy>>,
}

impl ScrcpyManager {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            active: Mutex::new(None),
        }
    }

    pub fn start(&self, app: AppHandle, opts: ScrcpyStartOptions) -> Result<ScrcpyStartResult, String> {
        let detected = detect_scrcpy();
        let exe_path = detected.path.ok_or_else(|| {
            "未在项目目录或可执行文件旁找到 scrcpy/scrcpy.exe".to_string()
        })?;

        let record_path = if opts.record_video {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let safe_serial: String = opts
                .serial
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .take(20)
                .collect();
            Some(
                default_local_dir()
                    .join(format!("AirADB_rec_{safe_serial}_{ts}.mp4"))
                    .to_string_lossy()
                    .to_string(),
            )
        } else {
            None
        };

        let mut args = build_scrcpy_args(&opts, detected.major_version);
        if let Some(rec) = &record_path {
            args.push(format!("--record={rec}"));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);

        let _ = app.emit(
            "scrcpy-log",
            ScrcpyLogPayload {
                session_id: id,
                stream: "cmd".to_string(),
                line: format!("启动命令: {} {}", exe_path, args.join(" ")),
            },
        );

        let mut cmd = Command::new(&exe_path);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        // 若系统 PATH 存在 adb.exe，则让 scrcpy 共用同一份 adb，避免 adb 版本不一致重连设备
        if let Some(adb_exe) = find_adb_in_path() {
            cmd.env("ADB", adb_exe);
        }

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 scrcpy 失败 ({exe_path}): {e}"))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        {
            let mut guard = self
                .active
                .lock()
                .map_err(|_| "投屏状态锁异常".to_string())?;
            if let Some(mut old) = guard.take() {
                let _ = old.child.kill();
                let _ = old.child.wait();
            }
            *guard = Some(ActiveScrcpy { id, child });
        }

        if let Some(out) = stdout {
            let app_out = app.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = app_out.emit(
                        "scrcpy-log",
                        ScrcpyLogPayload {
                            session_id: id,
                            stream: "stdout".to_string(),
                            line,
                        },
                    );
                }
            });
        }

        if let Some(err) = stderr {
            let app_err = app.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = app_err.emit(
                        "scrcpy-log",
                        ScrcpyLogPayload {
                            session_id: id,
                            stream: "stderr".to_string(),
                            line,
                        },
                    );
                }
            });
        }

        let app_exit = app.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let state = app_exit.state::<ScrcpyManager>();
                let Ok(mut guard) = state.active.lock() else {
                    break;
                };
                let Some(active) = guard.as_mut() else {
                    break;
                };
                if active.id != id {
                    break;
                }
                match active.child.try_wait() {
                    Ok(Some(status)) => {
                        guard.take();
                        let _ = app_exit.emit(
                            "scrcpy-exit",
                            ScrcpyExitPayload {
                                session_id: id,
                                code: status.code(),
                            },
                        );
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        guard.take();
                        let _ = app_exit.emit(
                            "scrcpy-exit",
                            ScrcpyExitPayload {
                                session_id: id,
                                code: None,
                            },
                        );
                        break;
                    }
                }
            }
        });

        Ok(ScrcpyStartResult {
            session_id: id,
            record_path,
        })
    }

    pub fn stop(&self) -> Result<(), String> {
        let mut guard = self
            .active
            .lock()
            .map_err(|_| "投屏状态锁异常".to_string())?;
        if let Some(mut active) = guard.take() {
            let _ = active.child.kill();
            let _ = active.child.wait();
        }
        Ok(())
    }
}

impl Default for ScrcpyManager {
    fn default() -> Self {
        Self::new()
    }
}

fn find_adb_in_path() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let exe = dir.join("adb.exe");
        if exe.is_file() {
            return Some(exe);
        }
    }
    None
}

/// 优先从项目/程序旁 `scrcpy/scrcpy.exe` 自动查找，找不到再回落到系统 `PATH`。
pub fn detect_scrcpy() -> ScrcpyDetectResult {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(exe_dir) = std::env::current_exe() {
        if let Some(parent) = exe_dir.parent() {
            candidates.push(parent.join("scrcpy").join("scrcpy.exe"));
            candidates.push(parent.join("resources").join("scrcpy").join("scrcpy.exe"));
            candidates.push(parent.join("scrcpy.exe"));
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("scrcpy").join("scrcpy.exe"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("scrcpy").join("scrcpy.exe"));
        }
    }

    if let Some(project_root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        candidates.push(project_root.join("scrcpy").join("scrcpy.exe"));
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let exe = dir.join("scrcpy.exe");
            if exe.is_file() {
                candidates.push(exe);
            }
        }
    }

    for cand in candidates {
        if cand.is_file() {
            let (version, major) = read_scrcpy_version(&cand);
            return ScrcpyDetectResult {
                found: true,
                path: Some(cand.to_string_lossy().to_string()),
                version,
                major_version: major,
            };
        }
    }

    ScrcpyDetectResult {
        found: false,
        path: None,
        version: None,
        major_version: 3,
    }
}

fn read_scrcpy_version(exe: &Path) -> (Option<String>, u32) {
    let mut cmd = Command::new(exe);
    cmd.arg("--version");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let Ok(out) = cmd.output() else {
        return (None, 3);
    };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let first = text.lines().next().unwrap_or("").trim().to_string();
    let major = parse_major_version(&first).unwrap_or(3);
    let version = (!first.is_empty()).then_some(first);
    (version, major)
}

pub(crate) fn parse_major_version(line: &str) -> Option<u32> {
    for tok in line.split_whitespace() {
        let cleaned = tok.trim_start_matches('v');
        if let Some((maj, _rest)) = cleaned.split_once('.') {
            if let Ok(num) = maj.parse::<u32>() {
                return Some(num);
            }
        }
    }
    None
}

pub(crate) fn build_scrcpy_args(opts: &ScrcpyStartOptions, major_version: u32) -> Vec<String> {
    let mut args = vec![
        "-s".to_string(),
        opts.serial.clone(),
        format!("--video-bit-rate={}M", opts.video_bit_rate_mbps.clamp(1, 50)),
    ];

    if opts.max_fps > 0 {
        args.push(format!("--max-fps={}", opts.max_fps.clamp(15, 120)));
    }
    if opts.max_size > 0 {
        args.push(format!("--max-size={}", opts.max_size));
    }
    if opts.orientation != "auto" && !opts.orientation.trim().is_empty() {
        let flag = if major_version >= 3 {
            "--orientation"
        } else {
            "--display-orientation"
        };
        args.push(format!("{flag}={}", opts.orientation.trim()));
    }
    if opts.always_on_top {
        args.push("--always-on-top".to_string());
    }
    if opts.stay_awake {
        args.push("--stay-awake".to_string());
    }
    if opts.turn_screen_off {
        args.push("--turn-screen-off".to_string());
    }
    if opts.fullscreen {
        args.push("--fullscreen".to_string());
    }
    if !opts.sync_clipboard {
        args.push("--no-clipboard-autosync".to_string());
    }
    if opts.no_audio {
        args.push("--no-audio".to_string());
    }
    if let Some(title) = &opts.window_title {
        let t = title.trim();
        if !t.is_empty() {
            args.push(format!("--window-title={t}"));
        }
    }

    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_major_version() {
        assert_eq!(
            parse_major_version("scrcpy 3.1 <https://github.com/Genymobile/scrcpy>"),
            Some(3)
        );
        assert_eq!(parse_major_version("scrcpy 2.7"), Some(2));
        assert_eq!(parse_major_version("unknown"), None);
    }

    #[test]
    fn test_build_scrcpy_args() {
        let opts = ScrcpyStartOptions {
            serial: "192.168.1.10:5555".to_string(),
            video_bit_rate_mbps: 10,
            max_fps: 60,
            max_size: 1600,
            orientation: "90".to_string(),
            always_on_top: true,
            stay_awake: true,
            turn_screen_off: false,
            fullscreen: false,
            sync_clipboard: false,
            no_audio: true,
            record_video: false,
            window_title: Some("Pixel".to_string()),
        };

        let args_v3 = build_scrcpy_args(&opts, 3);
        assert!(args_v3.contains(&"--video-bit-rate=10M".to_string()));
        assert!(args_v3.contains(&"--max-fps=60".to_string()));
        assert!(args_v3.contains(&"--max-size=1600".to_string()));
        assert!(args_v3.contains(&"--orientation=90".to_string()));
        assert!(args_v3.contains(&"--always-on-top".to_string()));
        assert!(args_v3.contains(&"--no-clipboard-autosync".to_string()));
        assert!(args_v3.contains(&"--no-audio".to_string()));
        assert!(args_v3.contains(&"--window-title=Pixel".to_string()));

        let args_v2 = build_scrcpy_args(&opts, 2);
        assert!(args_v2.contains(&"--display-orientation=90".to_string()));
    }

    #[test]
    fn test_detect_project_scrcpy() {
        let res = detect_scrcpy();
        assert!(res.found, "expected project scrcpy/scrcpy.exe to be detected");
        assert!(res.path.unwrap_or_default().ends_with("scrcpy.exe"));
    }
}
