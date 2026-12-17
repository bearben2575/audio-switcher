# Audio Switcher

<p>
  <strong>极轻量、Apple 设计语言的桌面音频外设智能切换器</strong><br/>
  基于 <strong>Tauri v2 + Rust + React/TypeScript</strong> 构建，支持系统原生设备置顶高亮、方案模式、前台进程触发的场景模式、实时音量与全局快捷键，以及低占用托盘后台驻留。
</p>

<p>
  <img alt="Platform" src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20(macOS%20Planned)-007AFF?style=flat-square" />
  <img alt="Stack" src="https://img.shields.io/badge/Built%20With-Tauri%20v2%20%2B%20Rust-orange?style=flat-square" />
  <img alt="License" src="https://img.shields.io/badge/License-MIT-34C759?style=flat-square" />
</p>

> 🌐 **项目官网（Three.js 3D 交互展示）**：https://bearben2575.github.io/audio-switcher/

---

## 核心特性

- **原生系统接口与首位高亮**
  - Windows 端直连 Core Audio COM（`IMMDeviceEnumerator` / `IPolicyConfig` / `IMMNotificationClient` / `IAudioEndpointVolume`）与 `cfgmgr32.dll` 硬件指纹（USB `VID/PID` + 精确端点区分），彻底摆脱 WMI 慢查询、设备改名失效及多端点冲突问题。
  - 按「扬声器（输出）」与「麦克风（输入）」分类展示，**当前正在使用的设备始终排在第 1 位并高亮提示**；支持界面内实时调音量、一键静音麦克风，外部修改默认设备或热插拔外设时自动实时同步。
- **方案模式（Schemes）与自动音量**
  - 初次启动自动匹配并预置 3 套可编辑方案：**「日常音响」「沉浸耳机」「语音沟通」**，支持自由新建、编辑、删除、指定「默认兜底方案」及可选预设切换后的输出/麦克风音量。
- **场景模式（Scenes）与智能防误触**
  - 支持监听游戏、会议或浏览器等进程，**默认「仅窗口位于前台时生效」**（也可切换为「进程运行即生效」），支持**窗口标题关键字过滤**与**离开前台延迟还原（0–30 秒）**。
  - 触发时自动切到预设音/麦克风配置及音量，并发送系统通知（默认开启，可在设置或托盘关闭）；进程退出或离开前台后自动还原默认方案。
  - 前台监听器自动过滤本应用自身窗口与托盘弹窗，并在 `OpenProcess` 被反作弊游戏拒绝时自动回退 Toolhelp 进程名查询。
- **动态无冲突优先级、并发仲裁与远程保护**
  - 平时默认 **场景模式 > 方案模式**；场景期间手动切方案或设备时仅临时压制当时旧场景不被抢回；点击「切回场景模式」时先实时校验当前是否有满足条件的场景。
  - 同时触发多个场景时，支持在设置中选择裁决策略（默认：**优先级排序 → 前台窗口 → 最近触发 LIFO**），高优场景退出后平滑回退到仍在运行的其他场景。
  - 内置**远程会话防抢占保护**：检测到 RDP 或 `UU远程` 等远程声卡接管时自动暂停场景抢切。
- **全局快捷键、配置备份与极致低占用**
  - 支持在设置中录制全局快捷键（「循环切换方案」「一键切回场景模式」「静音/取消静音当前麦克风」），支持一键打开配置目录及 JSON 配置导入导出。
  - 界面自动跟随系统浅色 / 深色主题（Win11 原生 Mica / Win10 Acrylic 毛玻璃质感）。
  - 关闭窗口自动销毁 WebView2 进程树，仅保留纯 Rust 托盘与系统事件钩子常驻（实测托盘后台仅约 **4–6 MB 私有内存、0% 待机 CPU**），左键点击托盘图标可秒开界面。

---

## 快速开始

### 1. 直接使用（Windows）
前往仓库 [Releases](https://github.com/bearben2575/audio-switcher/releases)（或 [Actions](https://github.com/bearben2575/audio-switcher/actions) 构建产物）下载打包好的安装包或绿色版：
- `audio-switcher-<version>-windows-x64-setup.exe`（NSIS 安装包）
- `audio-switcher-<version>-windows-x64-portable.zip`（单文件便携版）

### 2. 本地开发与运行
前置依赖：
- Node.js >= 20
- Rust stable 工具链（`cargo` / `rustc`）
- Windows：Microsoft Edge WebView2 Runtime 与 VS Build Tools（C++ 桌面开发组件）

```bash
# 安装前端依赖
npm install

# 启动开发环境
npm run tauri dev
```

### 3. 测试与一键自动打包到 `packages/`
```bash
# 运行 Rust 核心仲裁与平台测试
cd src-tauri && cargo test --lib && cd ..

# 自动测试、构建并将安装包、便携版和校验文件输出到 ./packages/
npm run package
```

执行 `npm run package` 后，本地 `packages/` 目录将生成：
- `audio-switcher-<version>-windows-x64-setup.exe`
- `audio-switcher-<version>-windows-x64-portable.exe`
- `audio-switcher-<version>-windows-x64-portable.zip`
- `SHA256SUMS.txt`

---

## 自动 CI / 发布流水线

仓库内置两套 GitHub Actions 工作流：
- **CI 检查**（`.github/workflows/ci.yml`）：每次 `push` 或 `pull_request` 自动校验 TypeScript 编译、Vite 构建与 Rust 单元测试。
- **自动打包发布**（`.github/workflows/release.yml`）：推送版本标签（例如 `git tag v0.2.0 && git push origin v0.2.0`）或手动触发 `workflow_dispatch` 时，自动构建 Windows 安装包与便携包，从 [CHANGELOG.md](CHANGELOG.md) 提取对应版本更新说明，同时上传至 Workflow Artifacts（`packages`）并创建 **GitHub Release**。

---

## 更新日志

完整版本更新说明见 [CHANGELOG.md](CHANGELOG.md)。

---

## 项目结构

```text
audio-switcher/
├── src/                        # React + TypeScript 前端 (Apple HIG 风格界面)
│   ├── components/             # 设备列表、方案、场景、进程选择器、设置视图
│   └── styles/theme.css        # 浅色/深色系统主题自适应令牌
├── src-tauri/
│   └── src/
│       ├── core/               # 跨平台配置模型、持久化与多场景并发仲裁引擎
│       ├── platform/           # 系统抽象 Trait：Windows CoreAudio/PnP 实现 & macOS 预留桩
│       ├── tray.rs             # 系统托盘菜单与 WebView 按需创建/销毁
│       └── lib.rs              # Tauri v2 入口、全局快捷键、防抖事件循环与生命周期管理
├── scripts/package.ps1         # 本地一键测试并打包输出到 packages/
├── CHANGELOG.md                # 版本更新说明
└── .github/workflows/          # CI 测试与 GitHub Releases 自动打包工作流
```

> **关于 macOS 兼容路线**：平台层已通过 `AudioBackend` 与 `ProcessObserver` Trait 解耦，[macos_stub.rs](src-tauri/src/platform/macos_stub.rs) 预留了条件编译占位，后续补充 CoreAudio 与 `NSWorkspace` 监听即可复用全部核心逻辑与前端界面。

---

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
