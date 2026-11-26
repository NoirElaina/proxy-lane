# ProxyLane

进程级网络启动器 — 按应用为桌面程序和 CLI 工具分配代理。

A process-scoped proxy launcher for desktop apps and CLI tools, built with [Tauri 2](https://tauri.app/) + Vue 3 + TypeScript.

## 功能特性

- **按应用配置代理**：为每个应用（桌面程序 / CLI 命令）单独指定启动时的代理地址，不影响系统全局代理
- **内置常用应用**：自动探测常见应用的安装路径，也支持自定义添加
- **实时日志**：流式展示子进程 stdout / stderr 输出，进程退出后通知
- **连通性诊断**：一键探测代理与目标地址的连通性
- **系统托盘**：关闭窗口可最小化到托盘，后台保持运行
- **自动检测 Clash 端口**：启动时自动识别本地代理端口

## 开发

```bash
npm install
npm run app:dev    # tauri dev
```

## 构建

```bash
npm run app:build  # tauri build
```

## 技术栈

- Rust / Tauri 2（托盘、进程管理、配置持久化）
- Vue 3 `<script setup>` + TypeScript + Vite
- Tailwind CSS 4 + shadcn-vue (reka-ui)
