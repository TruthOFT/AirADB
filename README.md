# AirADB

**在 Windows 上通过 USB 或 Wi-Fi 管理 Android 设备。**

AirADB 把 ADB 和 scrcpy 放在同一个桌面界面里。选中一台手机后，你可以把 APK 拖进窗口安装，打开投屏检查运行效果，再切到终端查看日志。连接多台设备时，可以直接切换目标设备。

![Windows x64](https://img.shields.io/badge/Windows-x64-0078D4) ![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB) ![Vue 3](https://img.shields.io/badge/Vue-3-42B883) ![Rust](https://img.shields.io/badge/Rust-2024-CE422B)

## 应用截图

![AirADB 设备管理页，展示设备状态、硬件信息和无线配对入口](docs/screenshots/devices.jpg)

| 投屏控制与录屏设置 | 深色主题与动态取色 |
| :---: | :---: |
| ![投屏参数、按键模拟与录屏选项](docs/screenshots/mirror.jpg) | ![深色模式下的主题与动态取色面板](docs/screenshots/theme.jpg) |

*截图中的设备标识和网络地址已替换为示例值。*

## 功能

| 页面 | 可以做什么 |
| --- | --- |
| 设备管理 | 查看设备状态和硬件信息，通过 mDNS 发现设备，使用二维码或六位配对码进行无线配对 |
| 屏幕投屏 | 使用 scrcpy 显示手机画面，调整最大分辨率，截图到剪贴板或同步录制 MP4 |
| 应用管理 | 拖入 APK 安装或覆盖更新，查看已安装应用，启动、停止、导出或卸载应用 |
| 逆向调试 | 查看进程和应用日志，管理端口转发，检查调试环境 |
| 指令终端 | 打开交互式 ADB Shell，保存和复用常用命令 |
| 文件传输 | 浏览手机目录，拖入文件或文件夹上传，下载、重命名或删除文件 |

## 快速开始

### 运行桌面版

如果已下载 Windows 发行包，可以选择以下任一种方式。

- **安装版** — 双击 `AirADB_*_x64-setup.exe`，按提示安装。
- **便携版** — 完整解压 `AirADB-*-x64-portable.zip`，运行其中的 `AirADB.exe`。请保留同目录下的 ADB、scrcpy 和 DLL 文件。

### 连接手机

**USB 连接** — 在手机的开发者选项中开启 USB 调试，用支持数据传输的 USB 线连接电脑。解锁手机并确认调试授权，在 AirADB 的「设备管理」中选择设备。

**无线连接（Android 11 及以上）**

1. 让电脑和手机接入同一局域网，在手机上打开「开发者选项 → 无线调试」。
2. 在 AirADB 的「设备管理」中选择「二维码配对」，再用手机无线调试页的扫码功能扫描二维码。
3. 如果使用配对码，在手机上点「使用配对码配对设备」，将弹窗中的 IP、端口和六位配对码填入 AirADB，点击「配对」。
4. 配对后，如果设备没有自动上线，返回手机的无线调试主页，使用那里显示的 IP 和端口连接。

> **配对成功却连不上？** 配对弹窗显示的是临时配对端口。手动连接时要用无线调试主页的连接端口。重新开启无线调试后，连接端口可能会变化。

## 从源码运行

以下命令在 Windows 项目根目录执行。准备好 Node.js 22、npm、Rust 稳定版（MSVC 工具链）、Visual Studio C++ 生成工具、Windows SDK 和 WebView2 Runtime。

- **ADB** — 安装 [Android SDK Platform-Tools](https://developer.android.com/tools/releases/platform-tools)，将包含 `adb.exe` 的目录加入 `PATH`。在新终端运行 `adb version` 确认配置。
- **投屏** — 从 [scrcpy Releases](https://github.com/Genymobile/scrcpy/releases) 下载 Windows 版。将完整压缩包内容解压到项目根目录的 `scrcpy/`，确保路径为 `scrcpy/scrcpy.exe`，或者将 scrcpy 加入 `PATH`。该目录已被 Git 忽略。

```powershell
npm ci
npm run tauri dev
```

开发模式会启动 Vite 和 Tauri 桌面窗口。单独运行 `npm run dev` 只会启动前端，设备管理等功能需要 Rust 后端。

### 构建 Windows EXE

```powershell
npm run tauri build -- --no-bundle
```

默认输出为 `src-tauri/target/release/airadb-tauri.exe`。当前项目配置关闭了自动生成安装包。上面的命令只编译主程序，分发时还需一并提供 ADB、scrcpy 及其运行依赖。

## 常见问题

**设备显示 unauthorized**

解锁手机并确认 USB 调试授权。如果没有弹出授权窗口，重新插拔数据线后再查看设备列表。

**无线设备没有出现在列表里**

检查两台设备能否在局域网内互相访问。若网络限制了 mDNS 发现，可以在设备管理中手动输入连接地址。

**ADB 能连接，投屏却启动失败**

运行 `scrcpy --version`，或在项目根目录运行 `.\scrcpy\scrcpy.exe --version`。如果提示缺少 DLL，请重新完整解压 scrcpy，并保留 `scrcpy-server` 文件。

## 项目结构

```text
src/
├── views/          设备、投屏、应用、调试、终端、文件页面
├── components/     通用组件和配对对话框
├── composables/    设备偏好、命令片段和消息提示
└── api.ts          前端与 Tauri 命令的调用接口
src-tauri/
├── src/            Rust 后端、ADB、终端和投屏进程管理
└── tauri.conf.json 桌面窗口和构建配置
```

## 反馈与贡献

欢迎提交 Issue 和 Pull Request。报告问题时请附上 Windows 版本、Android 版本、连接方式、复现步骤和报错信息。提交日志或截图前，请遮盖设备序列号、IP 地址和配对码。

## 致谢

AirADB 使用 [Tauri](https://tauri.app/)、[Vue](https://vuejs.org/)、[xterm.js](https://xtermjs.org/)、[Android Debug Bridge](https://developer.android.com/tools/adb) 和 [scrcpy](https://github.com/Genymobile/scrcpy)。各第三方组件适用其各自的许可证。

## License

[GNU General Public License v3.0](LICENSE)
