# ProxyLane

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows&logoColor=white)
![Tauri 2](https://img.shields.io/badge/Tauri-2-FFC131?logo=tauri&logoColor=black)
![Vue 3](https://img.shields.io/badge/Vue-3-4FC08D?logo=vuedotjs&logoColor=white)

面向 Windows 的进程级 AI 应用代理启动器与本地 Token 用量统计工具，基于 **Tauri 2 + Rust + Vue 3 + TypeScript + Tailwind CSS 4** 构建。

A Windows process-scoped proxy launcher and local AI usage analytics console built with [Tauri 2](https://tauri.app/), Rust, Vue 3, TypeScript, and Tailwind CSS 4.

---

## 核心功能

- **进程级按应用分配代理**：为指定桌面客户端或 CLI 工具注入独立代理参数与环境变量（`HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY`），尽量避免为了单个应用开启全局 TUN。
- **主流 AI 客户端与 CLI 开箱即用**：内置常用工具自动路径探测，也支持自定义添加任意桌面应用或命令行工具。
- **Clash 状态与网络纯净度面板**：
  - 自动识别 Clash Verge Rev 的混合端口、代理模式、系统代理与 TUN 状态。
  - 并行聚合 `ippure.com`、`ipquery.io`、`ip-api.com` 三源出口 IP 情报（归属地、ASN/运营商、住宅/机房/代理属性、广播 IP 差异与风险分）。
  - 实时测量本地代理握手延迟与目标服务可达性（端到端 HTTP/TLS 响应时间）。
- **本地 AI Token 用量与成本看板**：
  - 增量扫描本地会话日志（支持 Claude Code、Codex、Gemini、Antigravity、Copilot、OpenCode、Kimi、CodeBuddy、WorkBuddy、Pi、OMP、GrokBuild、DSH、MCode 等），写入本地 SQLite 数据库。
  - 内置模型定价表与汇率同步，支持自定义单价覆盖，并通过 ECharts 可视化展示按日/按模型/按工具的 Token 消耗与费用趋势。
- **桌面体验**：支持浅色 / 深色外观切换、流式查看子进程运行日志、已在运行策略管理（询问 / 自动重启 / 仅提示）与最小化到系统托盘。

---

## 内置应用与代理机制说明

| 应用 | 类型 | 探测方式 | 代理注入机制 |
| :--- | :--- | :--- | :--- |
| **Antigravity** | 桌面应用 | 自动探测本机安装路径 | `--proxy-server` + 代理环境变量 |
| **Gemini** | 桌面应用 | 自动探测本机安装路径 | 跳过 `--proxy-server`（官方客户端会拦截该参数）；自动启用注册表 `HKCU\Software\Google\GeminiApp\EnableProxyResolver = 1`，使其通过 WinHTTP 走 Windows 系统代理 |
| **Claude** | 桌面应用 | 自动探测 WindowsApps MSIX 别名 `claude-desktop.exe` | `--proxy-server` + 代理环境变量，运行状态映射到 `Claude.exe` |
| **ChatGPT** | 桌面应用 | 自动探测 WindowsApps MSIX 别名 `chatgpt-desktop.exe` | `--proxy-server` + `--disable-quic` + 代理环境变量，运行状态映射到 `ChatGPT.exe` |
| **Codex CLI** | CLI 工具 | 自动探测 `codex` 可执行命令 | 代理环境变量 |
| **Claude Code** | CLI 工具 | 自动探测 `claude` 可执行命令 | 代理环境变量 |
| **自定义程序** | 桌面 / CLI | 手动指定路径或命令名 | 按配置可选注入 Electron/Chromium 命令行参数 + 环境变量 |

> **提示**：Gemini 桌面版依赖 Windows 系统代理生效，启动时 ProxyLane 会检查系统代理状态并给出真实反馈。

---

## 快速开始

### 环境要求（Windows）

- **Node.js** 20+（含 npm）
- **Rust** 工具链（支持 `edition = "2024"`，推荐最新 stable）
- **Visual Studio Build Tools**（C++ 桌面开发组件）
- **WebView2 Runtime**（Windows 10/11 通常已预装）

### 安装与本地开发

```bash
git clone https://github.com/NoirElaina/proxy-lane.git
cd proxy-lane

npm install
npm run app:dev
```

### 验证与测试

```bash
# 前端类型检查与构建
npm run build

# Rust 编译检查与单元测试
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

### 打包发布

```bash
npm run app:build
```

打包产物位于 `src-tauri/target/release/bundle/`。

---

## 项目结构

```text
proxy-lane/
├── src/                        # Vue 3 + TypeScript 前端界面
│   ├── App.vue                 # 主控制台（应用列表、代理与 IP 纯净度面板、日志/配置弹窗）
│   ├── composables/            # 启动器与用量统计状态管理
│   ├── components/
│   │   ├── ui/                 # shadcn-vue (reka-ui) 基础组件
│   │   └── usage/              # Token 用量与成本统计看板（ECharts）
│   └── lib/                    # Tauri IPC API 封装
├── src-tauri/                  # Rust / Tauri 2 后端
│   └── src/
│       ├── config.rs           # 应用配置持久化、自动探测与 Clash 状态读取
│       ├── launcher.rs         # 进程级代理启动、MSIX 映射与 Windows 注册表读写
│       ├── diagnostics.rs      # 代理连通性测速与三源出口 IP 纯净度聚合
│       ├── usage/              # 本地 SQLite 数据库、增量日志导入器、定价与汇率计算
│       └── lib.rs              # Tauri 命令注册与系统托盘
└── .github/                    # GitHub Issue 模板
```

---

## 隐私与免责声明

- **本地优先**：应用配置、日志游标与 Token 用量 SQLite 数据库均仅存储在本地设备，项目不包含任何遥测或后台数据上报。
- **网络请求说明**：仅在你触发网络检测、同步模型定价或汇率时，应用会向对应公开接口发起请求（出口 IP 检测经由你配置的本地代理转发）。
- **合规使用**：本工具仅用于本机开发调试与进程级代理管理，请遵守所在地区法律法规以及相关 AI 服务提供商的服务条款。

---

## 参与贡献

欢迎提交 Issue 与 Pull Request，具体协作说明请参见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
