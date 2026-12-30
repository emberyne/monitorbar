# MonitorBar — 任务栏系统监控条

[English](README.md) | 简体中文

开源仓库：<https://github.com/emberyne/monitorbar> ·
[Releases](https://github.com/emberyne/monitorbar/releases) ·
[MIT OR Apache-2.0](LICENSE-MIT)

**系统状态，一眼掌握。** 一款停靠在 Windows 10 / 11 任务栏上沿的轻量系统监控工具
（Rust + Tauri v2 + WebView2），参考
[TrafficMonitor](https://github.com/zhongyang219/TrafficMonitor) 的交互与
iStat/stats 的视觉风格：玻璃质感、迷你曲线、等宽数字。

![MonitorBar](docs/assets/banner-zh.png)

## 功能

**三种显示模式（右键 → 设置 → 显示模式）**

| 模式 | 说明 |
|------|------|
| **任务栏停靠**（默认） | 极简胶囊**无缝贴在任务栏上沿**（底部平齐任务栏顶边、底部直角；Win11 任务栏属于特权窗口层，普通应用无法绘制在任务栏内部，因此停靠在其上沿），**显示项可自由配置**（CPU/内存/GPU/网络/温度/磁盘/时间任意组合，默认 CPU+内存）；单击打开详情面板；每秒位置自愈（分辨率/任务栏/DPI 变化后自动归位）；设置 → 任务栏屏幕可选主屏/副屏（副屏需在 Windows 设置中开启“在所有显示器上显示任务栏”）；跟随任务栏自动隐藏 |
| **底部贴条** | AppBar API 注册为系统底部停靠栏，系统自动让出空间，最大化窗口永不遮挡；面板向上展开并保持条底边与贴靠位置不变 |
| **侧边抽屉** | 贴屏幕左/右边缘（可选主屏/副屏），收起时只保留 **12px 贴边可见区域**（窗口位置不动、裁切显示：双屏下不会滑到隔壁屏，窗口内容也不重排，动画顺滑），鼠标靠近展开、离开 0.6s 自动收回；面板打开期间锁定展开，并用**同宽（300px）详情视图替换指标列**（不是横向宽面板叠加）；高度超出屏幕时自动限制并滚动；切换方向/屏幕时瞬移；混合 DPI 自动重适配 |

> 显示模式在 **设置页第一位**，也可在**托盘右键菜单**中直接切换。

**监控项**
- CPU：总占用 + 迷你曲线 + 展开面板（60s 历史、逐核负载、实时频率）
- 内存：占用 + 曲线 + 物理内存/虚拟内存明细
- GPU：占用 / 显存 / 温度（NVML，N 卡驱动自带，无需管理员）
- 网络：实时上/下行速率 + 会话累计流量
- 温度：CPU 温度自动多来源降级（LibreHardwareMonitor → ACPI 热区性能计数器 → 隐藏），GPU 温度（NVML）
- 磁盘：各分区用量 + **剩余空间**（<10% 红色警示），最多 8 个分区（超出折叠为汇总行），系统盘突出显示；面板磁盘卡显示**系统读/写速率**，胶囊显示项可选「磁盘 IO」；进程管理按「磁盘」排序可定位到具体进程
- 电池：电量 / 充电状态（台式机自动隐藏）
- 网络接口：多网卡时可指定统计接口（默认自动排除虚拟网卡/过滤驱动，避免与物理网卡重复计数）
- 温度来源设置页内引导：检测不到 LibreHardwareMonitor 时提供获取入口
- 时钟：时间 + 日期（可关）

**其他**
- 点击条展开详情面板：历史曲线、逐核负载、磁盘明细、进程 TOP6（CPU 为单核百分比口径，多线程进程可超过 100%）
- 界面语言：简体中文 / English，默认跟随系统，可在 设置 → 语言 切换（托盘菜单、进程管理、提醒气泡同步）
- 托盘图标：左键显示/隐藏，右键菜单（设置、进程管理、点击穿透、全屏隐藏、开机自启、重置位置、退出）
- 全屏时自动隐藏（游戏/视频不干扰，可开）
- 适配透明任务栏：任务栏停靠模式下开启后，胶囊四角全圆角（配合 TranslucentTB/Windhawk 等透明任务栏）
- 拖动胶囊：任务栏停靠模式下可左右拖动胶囊，位置持久化并限制在所选任务栏内；单击仍打开面板，贴靠按钮可恢复自动对齐
- 全局快捷键：Ctrl+Alt+B 展开/收起面板，Ctrl+Alt+P 打开进程管理
- 点击穿透模式（托盘解锁）
- 深色 / 浅色 / 跟随系统主题；5 套配色；整体不透明度可调
- 自定义强调色：取色器选主色，自动派生 CPU / 内存 / GPU 与图表配色
- 阈值告警：CPU / 内存 / CPU 温度 / GPU 温度 / 磁盘余量，超出时贴边气泡 + 胶囊标记，10 分钟冷却
- 告警历史与静音：面板底部最近告警记录；支持静音 1 小时、全屏时静音（静音仍记录历史）
- 历史趋势：趋势按钮查看 1 分钟 / 10 分钟 / 1 小时 / 24 小时曲线；1 分钟粒度持久化 24 小时（`history.json`，重启不丢），睡眠/关机造成的数据空档断线显示；鼠标悬停读数、告警阈值虚线
- 进程管理（Ctrl+Alt+P）：结束进程树、调整优先级、每进程磁盘读写速率、GPU 引擎占用（PDH）、启动时间 / 运行时长 / 发布者 / 文件版本 / 路径；详情面板；1.5 秒刷新，可暂停观察
- 模块可逐个开关；刷新间隔 1/2/3 秒
- 设置与历史持久化到 `%APPDATA%\io.github.emberyne.monitorbar`：`config.json`、`history.json`（24 小时，每分钟一点）、`monitorbar.log`
- 单实例保护：重复启动自动唤起已有窗口

## 截图

![三种形态](docs/assets/modes-zh.png)

<p align="center">
  <img src="docs/assets/panel-zh.png" width="720" alt="MonitorBar 面板：CPU、内存、GPU、网络、温度、磁盘、进程占用与底部状态条">
</p>

<sub>截图使用示例数据。</sub>

## 性能（release 实测）

- 平均 CPU：**0.01%~0.27%**（16 线程，1 秒采样）
- 内存：monitor-bar 主进程约 66MB；WebView2 运行时进程合计约 370MB（WebView2 应用的常规水位，进程间共享渲染缓存）
- 渲染单帧实测 < 2ms；面板关闭时不枚举进程（TOP6 仅面板展开时每 3 秒采样）
- 隐藏状态（全屏/托盘）时暂停推送，不浪费 IPC
- 发布版为单个约 10MB 的 exe（`src-tauri/target/release/MonitorBar.exe`），无外部依赖（WebView2 系统自带）；NSIS 安装程序约 2.4MB
- 应用图标为多尺寸 ICO（16/24/32/48/64/128/256）：小尺寸去掉光晕、加粗并简化脉冲；托盘图标独立为透明底脉冲，随深色/浅色任务栏自动切换

## 构建

需要 Rust (MSVC) 与 WebView2 运行时（Win11 自带；Win10 需
[安装 WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)）：

```bash
cd src-tauri
cargo tauri build
# 产物：
#   正式安装程序：src-tauri/target/release/bundle/nsis/MonitorBar_<版本>_x64-setup.exe
#                 （NSIS 向导：按用户安装、快捷方式、卸载项、升级自动结束旧进程）
#   绿色单文件：  src-tauri/target/release/MonitorBar.exe
```

打绿色版 zip（exe + 安装/卸载脚本 + 说明 + 更新记录，脚本源在 `packaging/`）：

```powershell
powershell -ExecutionPolicy Bypass -File tools/package.ps1
# 产物：dist/MonitorBar-v<version>-Setup.zip
```

调试构建：`cargo build`，配合 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9223"`
可用 `node tools/cdp.mjs panel|settings|errors` 自动化检查。

## 目录结构

```
MonitorBar/
├── src-tauri/src/
│   ├── lib.rs       # 应用入口：窗口、托盘、命令、设置持久化
│   ├── monitor.rs   # 采集线程：sysinfo 轮询 / NVML / 温度来源链 / 进程 / 每进程 GPU
│   ├── history.rs   # 24 小时历史：每分钟一点、持久化与裁剪
│   ├── taskbar.rs   # 任务栏停靠（TOPMOST 锚定 + 自愈 / 副屏回退）
│   ├── appbar.rs    # AppBar 注册（底部贴条）+ TaskbarCreated 监听
│   ├── side.rs      # 侧边抽屉（鼠标热区 + 16ms 缓动动画）
│   ├── hotkey.rs    # 全局快捷键（Ctrl+Alt+B / Ctrl+Alt+P）
│   ├── netcheck.rs  # 更新清单 HTTP(S) 抓取（WinHTTP）
│   └── winutil.rs   # 工作区/全屏检测/电池/窗口布局
├── ui/              # 前端（原生 HTML/CSS/JS，无框架、无构建步骤）
├── packaging/       # 安装/卸载脚本与安装说明（打包源）
├── tools/           # 图标生成、打包与 CDP 测试辅助脚本
├── docs/assets/     # README 截图
└── CHANGELOG.md     # 更新记录
```

## 已知说明

- CPU 温度依赖主板 ACPI 热区；若主板不暴露该计数器，将只显示 GPU 温度
  （可自行运行 [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)
  并开启 Web 服务器，监控条会自动检测并读取精确的 CPU Package 温度）
- 任务栏停靠模式为 TOPMOST 覆盖定位（非 SetParent 嵌入）：Win11 的 XAML 任务栏属于
  特权窗口层，普通应用无法绘制在其内部；覆盖定位是 TrafficMonitor 在 Win11 的同款方案，
  交互可靠且跟随任务栏

## 准确性校准

改过采样逻辑后跑一遍对照验证（需要 debug 版并开 CDP 端口）：

```bash
# 1) 启动调试版
cd src-tauri && cargo build
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223 ./target/debug/monitor-bar.exe
# 2) 运行校准（对比 Windows 官方计数器，CPU 5s 平均误差 <5%、内存 <2% 为 PASS）
node tools/verify-accuracy.mjs 9223
```

## macOS 移植可行性

架构上可行度较高（初估 70% 代码可复用），同一代码库加平台层即可：

| 层 | Windows 现状 | macOS 对应方案 |
|----|-------------|----------------|
| UI（HTML/CSS/JS） | ✅ | 直接复用 |
| 采集（CPU/内存/网络/磁盘/电池） | sysinfo | sysinfo 原生跨平台，直接复用 |
| 菜单栏常驻 | TOPMOST 覆盖任务栏 | NSStatusItem 自定义视图显示数值（官方支持，比 Windows 更稳） |
| 温度 | WMI 热区 / LHM | AppleSMC（IOKit，iStat/stats 同款，普通权限可读） |
| GPU | NVML | IOKit IOAccelerator / Apple Silicon 用 IOReport（stats 的实现） |
| 弹出面板 | 置顶窗口 | NSPanel（nonactivating），点开不抢焦点 |
| 开机自启 | 计划任务/注册表 | LaunchAgent plist |

注意：macOS 版必须在 macOS + Xcode 上构建（无法在 Windows 交叉编译），约需新增
800–1200 行平台层代码（objc2 绑定 + `#[cfg(target_os = "macos")]` 模块拆分，
现有 `monitor/ui` 层基本不动）。工作区当前环境无 Mac，无法真机验证。

## 许可证

本项目采用 **MIT OR Apache-2.0** 双许可，任选其一：
[LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)。

## 参与贡献

见 [CONTRIBUTING.md](CONTRIBUTING.md) 与 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。
问题与建议请通过 GitHub Issues 提交。

更新记录见 [CHANGELOG.zh-CN.md](CHANGELOG.zh-CN.md)（[English](CHANGELOG.md)）。
