use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

enum PtyMsg {
    Write(Vec<u8>),
    Resize(u16, u16),
    Close,
}

#[derive(Clone, Serialize)]
pub struct PtyOutputPayload {
    pub session_id: u64,
    pub data: Vec<u8>,
}

#[derive(Clone, Serialize)]
pub struct PtyExitPayload {
    pub session_id: u64,
}

struct ActiveSession {
    id: u64,
    tx: mpsc::Sender<PtyMsg>,
}

/// 管理当前激活的 ConPTY 伪终端会话（全部阻塞操作都在专用后台线程执行）
pub struct PtyManager {
    next_id: AtomicU64,
    active: Mutex<Option<ActiveSession>>,
}

impl PtyManager {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            active: Mutex::new(None),
        }
    }

    /// 为指定设备启动新的 `adb -s <serial> shell` ConPTY 会话，并返回新 `session_id`。
    pub fn spawn_adb_shell(
        &self,
        app: AppHandle,
        serial: String,
        rows: u16,
        cols: u16,
    ) -> Result<u64, String> {
        let mut cmd = CommandBuilder::new("adb");
        cmd.args(["-s", &serial, "shell"]);
        cmd.env("TERM", "xterm-256color");

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let app_exit = app.clone();
        let tx = spawn_pty_command(
            cmd,
            rows,
            cols,
            move |bytes| {
                let _ = app.emit(
                    "pty-output",
                    PtyOutputPayload {
                        session_id: id,
                        data: bytes,
                    },
                );
            },
            move || {
                let _ = app_exit.emit("pty-exit", PtyExitPayload { session_id: id });
            },
        )?;

        if let Ok(mut guard) = self.active.lock() {
            if let Some(old) = guard.take() {
                let _ = old.tx.send(PtyMsg::Close);
            }
            *guard = Some(ActiveSession { id, tx });
        }

        Ok(id)
    }

    pub fn write(&self, session_id: u64, data: &[u8]) -> Result<(), String> {
        let guard = self
            .active
            .lock()
            .map_err(|_| "终端状态锁异常".to_string())?;
        let Some(sess) = guard.as_ref() else {
            return Err("当前未连接终端".to_string());
        };
        if sess.id != session_id {
            return Ok(());
        }
        sess.tx
            .send(PtyMsg::Write(data.to_vec()))
            .map_err(|_| "终端控制通道已关闭".to_string())
    }

    pub fn resize(&self, session_id: u64, rows: u16, cols: u16) -> Result<(), String> {
        let guard = self
            .active
            .lock()
            .map_err(|_| "终端状态锁异常".to_string())?;
        if let Some(sess) = guard.as_ref() {
            if sess.id == session_id {
                let _ = sess.tx.send(PtyMsg::Resize(rows.max(10), cols.max(30)));
            }
        }
        Ok(())
    }

    pub fn close(&self, session_id: Option<u64>) {
        if let Ok(mut guard) = self.active.lock() {
            let should_close = match (guard.as_ref(), session_id) {
                (Some(sess), Some(id)) => sess.id == id,
                (Some(_), None) => true,
                _ => false,
            };
            if should_close {
                if let Some(old) = guard.take() {
                    let _ = old.tx.send(PtyMsg::Close);
                }
            }
        }
    }
}

impl Default for PtyManager {
    fn default() -> Self {
        Self::new()
    }
}

fn spawn_pty_command<FOut, FExit>(
    cmd: CommandBuilder,
    rows: u16,
    cols: u16,
    mut on_output: FOut,
    on_exit: FExit,
) -> Result<mpsc::Sender<PtyMsg>, String>
where
    FOut: FnMut(Vec<u8>) + Send + 'static,
    FExit: FnOnce() + Send + 'static,
{
    let rows = rows.max(10);
    let cols = cols.max(30);

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("创建系统伪终端 (ConPTY) 失败: {e}"))?;

    let mut child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("无法启动伪终端进程: {e}"))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("获取终端输出流失败: {e}"))?;
    let mut writer = pair
        .master
        .take_writer()
        .map_err(|e| format!("获取终端输入流失败: {e}"))?;
    let master = pair.master;

    let (tx, rx) = mpsc::channel::<PtyMsg>();
    let tx_reader = tx.clone();

    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    on_output(buf[..n].to_vec());
                }
            }
        }
        let _ = tx_reader.send(PtyMsg::Close);
        on_exit();
    });

    std::thread::spawn(move || {
        while let Ok(msg) = rx.recv() {
            match msg {
                PtyMsg::Write(bytes) => {
                    if writer.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = writer.flush();
                }
                PtyMsg::Resize(r, c) => {
                    let _ = master.resize(PtySize {
                        rows: r,
                        cols: c,
                        pixel_width: 0,
                        pixel_height: 0,
                    });
                }
                PtyMsg::Close => break,
            }
        }
        drop(writer);
        let _ = child.kill();
        let _ = child.wait();
        drop(master);
    });

    Ok(tx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex as StdMutex};

    #[test]
    fn test_pty_spawn_write_resize_and_close_nonblocking() {
        let mut cmd = CommandBuilder::new("cmd");
        cmd.args(["/c", "echo airadb_tauri_pty_ok"]);

        let captured = Arc::new(StdMutex::new(Vec::<u8>::new()));
        let exited = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cap_clone = Arc::clone(&captured);
        let exit_clone = Arc::clone(&exited);

        let tx_cell = Arc::new(std::sync::OnceLock::<mpsc::Sender<PtyMsg>>::new());
        let tx_for_cb = Arc::clone(&tx_cell);
        let tx = spawn_pty_command(
            cmd,
            24,
            80,
            move |bytes| {
                if bytes.windows(4).any(|w| w == b"\x1b[6n") {
                    if let Some(sender) = tx_for_cb.get() {
                        let _ = sender.send(PtyMsg::Write(b"\x1b[1;1R".to_vec()));
                    }
                }
                cap_clone.lock().unwrap().extend_from_slice(&bytes);
            },
            move || {
                exit_clone.store(true, Ordering::Release);
            },
        )
        .unwrap();
        let _ = tx_cell.set(tx.clone());

        let _ = tx.send(PtyMsg::Resize(30, 100));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut ok = false;
        while std::time::Instant::now() < deadline {
            let text = String::from_utf8_lossy(&captured.lock().unwrap()).to_string();
            if text.contains("airadb_tauri_pty_ok") {
                ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let dump = String::from_utf8_lossy(&captured.lock().unwrap()).to_string();
        let _ = tx.send(PtyMsg::Close);
        assert!(ok, "expected ConPTY command output without hanging, got: {dump:?}");
    }
}
