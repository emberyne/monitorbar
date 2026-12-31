# MonitorBar — 任务栏系统监控条

[![CI](https://github.com/emberyne/monitorbar/actions/workflows/ci.yml/badge.svg)](https://github.com/emberyne/monitorbar/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![GitHub release](https://img.shields.io/github/v/release/emberyne/monitorbar?display_name=tag)](https://github.com/emberyne/monitorbar/releases)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4)

**系统状态，一眼掌握。** MonitorBar 是一款轻量的 Windows 10 / 11 任务栏系统监控条：
CPU、内存、GPU、网络、温度、磁盘与进程管理，支持 24 小时历史与阈值告警。
基于 **Rust + Tauri v2 + WebView2** 构建，单可执行文件，无遥测。

[English](README.md) · [安装](#安装) · [截图](#截图) · [使用](#使用) · [更新记录](CHANGELOG.zh-CN.md) · [参与贡献](#参与贡献)

![MonitorBar：任务栏停靠、底部仪表盘、进程管理与侧边抽屉](docs/assets/showcase-zh.png)

## 目录

- [功能](#功能)
- [截图](#截图)
- [安装](#安装)
- [使用](#使用)
- [数据与隐私](#数据与隐私)
- [从源码构建](#从源码构建)
- [架构](#架构)
- [性能](#性能)
- [说明](#说明)
- [参与贡献](#参与贡献)
- [许可证](#许可证)

## 功能

- **三种形态**
  - **任务栏停靠** — 贴合所选任务栏上沿的极简胶囊，可左右拖动，支持主 / 副屏任务栏。
  - **底部仪表盘** — 注册为 Windows AppBar，系统自动让出空间，最大化窗口不遮挡。
  - **侧边抽屉** — 12px 贴边热区，悬停展开，并以同宽详情视图替换指标列。
- **实时监控** — CPU 占用、逐核负载与频率；内存与虚拟内存；GPU 占用、显存与温度（NVML）；网络上下行速率与会话累计；CPU / GPU 温度；磁盘容量与读写速率；电池与时钟。
- **24 小时历史** — 每分钟一点，持久化保存并在重启后保留；1 分钟 / 10 分钟 / 1 小时 / 24 小时趋势图，支持悬停读数与峰值标记。
- **进程管理**（`Ctrl+Alt+P`）— 每进程 CPU、内存、磁盘与 GPU；结束进程或进程树；调整优先级；查看发布者、版本、启动时间与完整路径。
- **阈值告警** — CPU、内存、CPU / GPU 温度与磁盘余量；冷却时间、告警记录、静音 1 小时、全屏静默。
- **外观与语言** — 深色 / 浅色 / 跟随系统；5 套配色与自定义强调色；窗口不透明度；透明任务栏圆角模式；简体中文 / English；托盘图标随深浅色任务栏切换。
- **自动更新** — 安装版每天检查一次 GitHub Releases，下载并校验签名后自动安装；绿色版只检查版本并跳转 Releases。可在设置中关闭自动检查。
- **轻量且私密** — 原生可执行文件，无遥测、无统计，配置与历史仅保存在本地。

## 截图

![MonitorBar 实时仪表盘](docs/assets/dashboard-zh.png)

<sub>截图使用示例数据。顶部拼图展示了任务栏胶囊、底部仪表盘、进程管理与侧边抽屉。</sub>

## 安装

**环境要求：** Windows 10 或 11（64 位），以及 WebView2 运行时（Windows 11 已自带；
Windows 10 可从 [Microsoft 官网下载](https://developer.microsoft.com/microsoft-edge/webview2/)）。

### 安装版（推荐）

从 [Releases](https://github.com/emberyne/monitorbar/releases) 下载
`MonitorBar_<version>_x64-setup.exe`。安装程序按用户安装，创建开始菜单与桌面快捷方式、
「应用和功能」卸载项；升级时会自动结束正在运行的旧版本，后续版本通过带签名的应用内自动更新获取。

### 绿色版

直接运行 `MonitorBar.exe`，或使用 Release 中的 `MonitorBar-v<version>-portable.exe`。
如果启用开机自启，建议放在固定目录中。绿色版会检查更新，但不会原地替换自身；
下载按钮会打开 Releases 页面。

> 当前发布版本未签名，Windows SmartScreen 可能在首次运行时提示风险：选择
> **更多信息 → 仍要运行**。每个 Release 都会附带 `SHA256SUMS.txt` 校验和。

## 使用

- **打开面板：** 点击胶囊或贴条；点击其他位置关闭。
- **移动胶囊：** 任务栏停靠模式下左右拖动；设置 → 对齐 可恢复靠左 / 居中 / 靠右。
- **切换形态：** 设置 → 显示模式，或右键胶囊 / 托盘图标。
- **托盘菜单：** 显示 / 隐藏、显示模式、点击穿透、全屏隐藏、开机自启、进程管理、设置、重置位置、退出。
- **快捷键：** `Ctrl+Alt+B` 展开 / 收起面板；`Ctrl+Alt+P` 打开进程管理。
- **设置项：** 语言、主题与强调色、不透明度、胶囊显示项、刷新间隔（1 / 2 / 3 秒）、告警阈值、网络接口、自动检查更新与手动检查更新。

## 数据与隐私

MonitorBar **没有遥测，也没有统计分析**。为检查更新，程序会在启动后请求 GitHub Releases
上的 `latest.json`，最多每 24 小时一次（可在设置中关闭自动检查）。该请求不包含账号或设备标识，
仅包含常规 HTTP 信息（例如 IP 地址）。发现新版本时，安装版会下载 NSIS 安装包，仅在其
minisign 签名通过应用内公钥校验后才执行；绿色版只会打开 Releases 页面。可选的 CPU 温度来源
会访问本机 `127.0.0.1:8085` 上的 LibreHardwareMonitor 服务。

配置、历史与日志保存在：

```text
%APPDATA%\io.github.emberyne.monitorbar\
  config.json     设置
  history.json    24 小时历史
  monitorbar.log  诊断日志
```

1.6.x 及更早版本使用 `%APPDATA%\com.monitorbar.app`；首次启动会自动迁移配置与历史，
旧目录保留作为备份。

## 从源码构建

需要 Rust（MSVC 工具链）、WebView2 运行时，以及 `tauri-cli` 2
（`cargo install tauri-cli --version "^2"`）。

```bash
cd src-tauri
cargo tauri build
# NSIS 安装程序：src-tauri/target/release/bundle/nsis/MonitorBar_<version>_x64-setup.exe
# 更新包签名：  MonitorBar_<version>_x64-setup.exe.sig
# 便携 exe：   src-tauri/target/release/MonitorBar.exe
```

发布构建还需要更新签名密钥：`TAURI_SIGNING_PRIVATE_KEY`（密钥内容或文件路径）与
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。密钥保管与发布步骤见
[docs/UPDATING.md](docs/UPDATING.md)。

可选：生成绿色版 zip（exe + 安装 / 卸载脚本 + 文档）：

```powershell
powershell -ExecutionPolicy Bypass -File tools/package.ps1
```

检查命令：

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cd src-tauri && cargo check && cargo clippy --all-targets && cd ..
node --check ui/app.js && node --check ui/procs.js && node --check ui/alert.js
```

开发辅助工具（CDP 脚本、精度校准、形态 / 拖动检查）见
[CONTRIBUTING.md](CONTRIBUTING.md)。

## 架构

| 层 | 文件 | 职责 |
|---|---|---|
| 应用外壳 | `src-tauri/src/lib.rs` | 窗口、托盘、设置、命令、生命周期 |
| 采集 | `monitor.rs` | sysinfo / NVML / WMI / LHM / 磁盘 I/O；推送 `Metrics` |
| 历史 | `history.rs` | 每分钟一点，保留 24 小时，JSON 持久化 |
| 窗口布局 | `taskbar.rs`, `appbar.rs`, `side.rs`, `winutil.rs` | 任务栏停靠、AppBar、侧边抽屉 |
| 平台辅助 | `hotkey.rs` | 全局快捷键 |
| 更新 | `lib.rs`, `tauri-plugin-updater` | 签名 GitHub Release 检查、下载与安装（安装版） |
| 前端 | `ui/` | 胶囊 / 面板 / 趋势、进程管理、告警、设置、i18n |
| 打包 | `packaging/`, `tools/package.ps1` | 绿色版 zip；NSIS 配置在 `tauri.conf.json` |

采样与历史层基本可移植，窗口集成是 Windows 专用。数据流与扩展点见
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## 性能

在 16 线程笔记本、1 秒刷新间隔下的 release 实测：

- 平均 CPU：**0.01%–0.27%**
- 主进程：约 66 MB；WebView2 运行时进程合计约 300–400 MB（WebView2 应用常见水位，包含共享渲染缓存）。
- 单帧渲染：< 2 ms；仅当面板或进程管理窗口打开时才枚举进程。
- 历史写入：每分钟约 100 KB。

## 说明

- CPU 温度优先读取 LibreHardwareMonitor（需开启本地 Web 服务器），其次回退到 ACPI 热区；都不可用时隐藏温度卡。GPU 温度来自 NVML。
- 任务栏停靠使用置顶覆盖定位而非嵌入任务栏：Windows 11 任务栏运行在特权窗口层，普通应用无法绘制在其内部。该方案与 TrafficMonitor 相同，不会产生 z-order 闪烁。
- GPU 指标需要 NVIDIA 显卡；其他指标与硬件厂商无关。
- 原地自动更新仅适用于安装版；绿色版不会替换正在运行的可执行文件，只跳转 Releases 页面。

## 参与贡献

欢迎参与贡献。开发环境与 PR 说明见 [CONTRIBUTING.md](CONTRIBUTING.md)，社区行为规范见
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。安全漏洞请按 [SECURITY.md](SECURITY.md)
中的方式私下报告。

## 许可证

本项目采用 **MIT OR Apache-2.0** 双许可，任选其一：

- Apache License, Version 2.0（[LICENSE-APACHE](LICENSE-APACHE)）
- MIT license（[LICENSE-MIT](LICENSE-MIT)）

除非另有明确说明，任何有意提交并纳入本项目的贡献都将按上述双许可授权，不附加其他条款。
