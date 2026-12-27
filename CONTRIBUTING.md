# Contributing to ProxyLane

感谢你关注并参与 ProxyLane 的开发与改进！

## 开发环境

目前 ProxyLane 主要面向 **Windows** 桌面环境开发，请先准备好以下工具：

- Node.js 20+
- Rust stable 工具链（支持 `edition = "2024"`）
- Visual Studio C++ Build Tools & WebView2 Runtime

## 本地开发流程

```bash
# 1. 安装前端依赖
npm install

# 2. 启动 Tauri 开发模式
npm run app:dev
```

## 提交前检查

提交 Pull Request 前，请确保以下命令全部通过：

```bash
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

## 提交规范

- 推荐使用 [Conventional Commits](https://www.conventionalcommits.org/) 风格编写提交信息，例如：
  - `feat: add ...`
  - `fix: resolve ...`
  - `docs: update ...`
  - `refactor: simplify ...`
- 请避免将任何个人本机路径、代理节点信息、API Key 或敏感凭据提交到仓库中。
- 涉及新增核心依赖或破坏性配置变更时，建议先开 Issue 讨论方案。
