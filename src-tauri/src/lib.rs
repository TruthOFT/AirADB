mod adb;
mod apk_icon;
mod local_fs;
mod pty;
mod re_tools;
mod scrcpy;

use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::adb::{Device, DeviceBrief, DeviceHardwareInfo, MdnsService, RemoteEntry};
use crate::local_fs::LocalDirResponse;
use crate::pty::PtyManager;
use crate::re_tools::{
    AppPackageInfo, DebugEnvInfo, ForegroundInfo, FridaStatus, LogcatManager, PackageListEntry,
    PortRule, ProcessItem,
};
use crate::scrcpy::{ScrcpyDetectResult, ScrcpyManager, ScrcpyStartOptions, ScrcpyStartResult};

#[tauri::command]
async fn adb_list_devices() -> Result<Vec<Device>, String> {
    tauri::async_runtime::spawn_blocking(adb::list_devices)
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_list_devices_brief() -> Result<Vec<DeviceBrief>, String> {
    tauri::async_runtime::spawn_blocking(adb::list_devices_brief)
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_list_mdns() -> Result<Vec<MdnsService>, String> {
    tauri::async_runtime::spawn_blocking(adb::list_mdns_services)
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_check_mdns() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(adb::check_mdns_status)
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_get_hardware_info(serial: String) -> Result<DeviceHardwareInfo, String> {
    tauri::async_runtime::spawn_blocking(move || adb::get_device_hardware_info(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_enable_wifi_debug(serial: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::enable_wifi_debug(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_connect(address: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::connect(&address))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_disconnect(address: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::disconnect(&address))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_pair(address: String, code: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::pair(&address, &code))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
fn adb_open_external_shell(serial: String) -> Result<(), String> {
    adb::open_external_shell(&serial)
}

#[tauri::command]
async fn adb_send_keyevent(serial: String, keycode: u16) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || adb::send_keyevent(&serial, keycode))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_set_rotation(serial: String, mode: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::set_rotation(&serial, &mode))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_take_screenshot(serial: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = local_fs::default_local_dir();
        adb::take_screenshot(&serial, &dir)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_copy_screenshot(serial: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::copy_screenshot_to_clipboard(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn adb_capture_screen_bytes(serial: String) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || adb::capture_screenshot_bytes(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn theme_read_windows_wallpaper() -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(local_fs::read_windows_wallpaper_bytes)
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_local_init() -> Result<LocalDirResponse, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let dir = local_fs::default_local_dir();
        local_fs::list_local_dir(&dir)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_list_local(path: String) -> Result<LocalDirResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        local_fs::list_local_dir(PathBuf::from(path).as_path())
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_mkdir_local(parent_dir: String, name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        local_fs::create_local_dir(PathBuf::from(parent_dir).as_path(), &name)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_rename_local(old_path: String, new_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        local_fs::rename_local_item(PathBuf::from(old_path).as_path(), &new_name)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_list_remote(serial: String, remote_dir: String) -> Result<Vec<RemoteEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || adb::list_remote_dir(&serial, &remote_dir))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_mkdir_remote(serial: String, remote_dir: String, name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::mkdir_remote(&serial, &remote_dir, &name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_rename_remote(
    serial: String,
    remote_path: String,
    new_name: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::rename_remote(&serial, &remote_path, &new_name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_push_paths(
    serial: String,
    local_paths: Vec<String>,
    remote_dir: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = local_paths.into_iter().map(PathBuf::from).collect();
        adb::push_paths(&serial, &paths, &remote_dir)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_pull_paths(
    serial: String,
    remote_paths: Vec<String>,
    local_dir: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        adb::pull_paths(&serial, &remote_paths, PathBuf::from(local_dir).as_path())
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn fs_remove_remote(serial: String, remote_path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || adb::remove_remote(&serial, &remote_path))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn pty_spawn(
    app: AppHandle,
    manager: State<'_, PtyManager>,
    serial: String,
    rows: u16,
    cols: u16,
) -> Result<u64, String> {
    manager.spawn_adb_shell(app, serial, rows, cols)
}

#[tauri::command]
fn pty_write(manager: State<'_, PtyManager>, session_id: u64, data: Vec<u8>) -> Result<(), String> {
    manager.write(session_id, &data)
}

#[tauri::command]
fn pty_resize(
    manager: State<'_, PtyManager>,
    session_id: u64,
    rows: u16,
    cols: u16,
) -> Result<(), String> {
    manager.resize(session_id, rows, cols)
}

#[tauri::command]
fn pty_close(manager: State<'_, PtyManager>, session_id: Option<u64>) {
    manager.close(session_id);
}

#[tauri::command]
async fn scrcpy_detect() -> Result<ScrcpyDetectResult, String> {
    tauri::async_runtime::spawn_blocking(scrcpy::detect_scrcpy)
        .await
        .map_err(|e| format!("后台任务失败: {e}"))
}

#[tauri::command]
async fn scrcpy_start(
    app: AppHandle,
    manager: State<'_, ScrcpyManager>,
    opts: ScrcpyStartOptions,
) -> Result<ScrcpyStartResult, String> {
    manager.start(app, opts)
}

#[tauri::command]
fn scrcpy_stop(manager: State<'_, ScrcpyManager>) -> Result<(), String> {
    manager.stop()
}

// === 应用管理 & 逆向调试辅助 ===

#[tauri::command]
async fn re_get_foreground(serial: String) -> Result<ForegroundInfo, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::get_foreground_info(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_list_packages(
    serial: String,
    third_party_only: bool,
) -> Result<Vec<PackageListEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        re_tools::list_packages_with_paths(&serial, third_party_only)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_get_app_icon(
    serial: String,
    package_name: String,
    apk_path: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        apk_icon::get_app_icon_data_url(&serial, &package_name, apk_path.as_deref())
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_inspect_package(serial: String, package_name: String) -> Result<AppPackageInfo, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::inspect_package(&serial, &package_name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_install_apk_paths(
    serial: String,
    apk_paths: Vec<String>,
    replace: bool,
    downgrade: bool,
    grant_all: bool,
    as_split: Option<bool>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        re_tools::install_apk_paths(
            &serial,
            &apk_paths,
            replace,
            downgrade,
            grant_all,
            as_split.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_pick_and_install_apk(
    serial: String,
    replace: bool,
    downgrade: bool,
    grant_all: bool,
    as_split: Option<bool>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        re_tools::pick_and_install_apk(
            &serial,
            replace,
            downgrade,
            grant_all,
            as_split.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_pull_package_apk(serial: String, package_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::pull_package_apk(&serial, &package_name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_launch_app(serial: String, package_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::launch_app(&serial, &package_name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_force_stop_app(serial: String, package_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::force_stop_app(&serial, &package_name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_clear_app_data(serial: String, package_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::clear_app_data(&serial, &package_name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_uninstall_app(serial: String, package_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::uninstall_app(&serial, &package_name))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_list_ports(serial: String) -> Result<Vec<PortRule>, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::list_port_rules(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_add_port(
    serial: String,
    direction: String,
    local: String,
    remote: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        re_tools::add_port_rule(&serial, &direction, &local, &remote)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_remove_port(
    serial: String,
    direction: String,
    target: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        re_tools::remove_port_rule(&serial, &direction, &target)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_clear_ports(serial: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::clear_all_port_rules(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_list_processes(serial: String) -> Result<Vec<ProcessItem>, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::list_processes(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_list_process_so(
    serial: String,
    pid: u32,
    filter: String,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::list_process_so_maps(&serial, pid, &filter))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_kill_process(serial: String, pid: u32) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::kill_process(&serial, pid))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_frida_status(serial: String) -> Result<FridaStatus, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::get_frida_status(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_frida_start(serial: String, remote_bin: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::start_frida_server(&serial, &remote_bin))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_frida_stop(serial: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::stop_frida_server(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_frida_push(serial: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::push_frida_binary(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_ce_status(serial: String, port: u16) -> Result<FridaStatus, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::get_ceserver_status(&serial, port))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_ce_start(serial: String, remote_bin: String, port: u16) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::start_ceserver(&serial, &remote_bin, port))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_ce_stop(serial: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::stop_ceserver(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_ce_push(serial: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::push_ceserver_binary(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_get_debug_env(serial: String) -> Result<DebugEnvInfo, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::get_debug_env_info(&serial))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_set_proxy(serial: String, proxy_addr: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::set_http_proxy(&serial, &proxy_addr))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_toggle_dev_flag(serial: String, kind: String, enable: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::toggle_dev_flag(&serial, &kind, enable))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_run_snippet(serial: String, command_line: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::run_adb_snippet(&serial, &command_line))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn re_logcat_start(
    app: AppHandle,
    manager: State<'_, LogcatManager>,
    serial: String,
) -> Result<u64, String> {
    manager.start(app, serial)
}

#[tauri::command]
fn re_logcat_stop(manager: State<'_, LogcatManager>) -> Result<(), String> {
    manager.stop()
}

#[tauri::command]
async fn re_logcat_export(lines: Vec<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || re_tools::export_logcat_to_desktop(&lines))
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(PtyManager::new())
        .manage(ScrcpyManager::new())
        .manage(LogcatManager::new())
        .invoke_handler(tauri::generate_handler![
            adb_list_devices,
            adb_list_devices_brief,
            adb_list_mdns,
            adb_check_mdns,
            adb_get_hardware_info,
            adb_enable_wifi_debug,
            adb_connect,
            adb_disconnect,
            adb_pair,
            adb_open_external_shell,
            adb_send_keyevent,
            adb_set_rotation,
            adb_take_screenshot,
            adb_copy_screenshot,
            adb_capture_screen_bytes,
            theme_read_windows_wallpaper,
            fs_local_init,
            fs_list_local,
            fs_mkdir_local,
            fs_rename_local,
            fs_list_remote,
            fs_mkdir_remote,
            fs_rename_remote,
            fs_push_paths,
            fs_pull_paths,
            fs_remove_remote,
            pty_spawn,
            pty_write,
            pty_resize,
            pty_close,
            scrcpy_detect,
            scrcpy_start,
            scrcpy_stop,
            re_get_foreground,
            re_list_packages,
            re_get_app_icon,
            re_inspect_package,
            re_install_apk_paths,
            re_pick_and_install_apk,
            re_pull_package_apk,
            re_launch_app,
            re_force_stop_app,
            re_clear_app_data,
            re_uninstall_app,
            re_list_ports,
            re_add_port,
            re_remove_port,
            re_clear_ports,
            re_list_processes,
            re_list_process_so,
            re_kill_process,
            re_frida_status,
            re_frida_start,
            re_frida_stop,
            re_frida_push,
            re_ce_status,
            re_ce_start,
            re_ce_stop,
            re_ce_push,
            re_get_debug_env,
            re_set_proxy,
            re_toggle_dev_flag,
            re_run_snippet,
            re_logcat_start,
            re_logcat_stop,
            re_logcat_export,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AirADB");
}
