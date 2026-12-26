---
title: 快速开始
description: 从源码构建、运行并验证 KL。
sidebar:
  order: 1
---

KL 是一个本地优先的 AI 编码代理。Rust Core（`kl-core`）负责会话、模型调用、
工具、策略、沙箱和审计；原生 Rust TUI 和正式 Tauri GUI（`gui/`）都使用
`kl-sdk` 访问同一个 Core。

## 环境要求

- Rust stable，版本由 `rust-toolchain.toml` 固定
- Node.js 22+，仅用于构建 Tauri GUI
- Python 3.11+，仅用于开发脚本
- Git

发布包自带运行时。从源码构建需要 Rust；构建 GUI 还需要 Node.js。

## 从源码构建

在仓库根目录执行：

```powershell
python scripts/build.py
```

构建结果输出到：

```text
bin/gui
bin/tui
```

常用选项：

- `--skip-checks`：跳过检查，加快打包循环。

仅开发 GUI 时：

```powershell
cd gui
npm ci
npm test
npm run build
npm run tauri -- build --no-bundle
cargo test --manifest-path src-tauri/Cargo.toml
```

## 运行 KL

TUI 提供诊断、聊天、一次性任务和审查命令：

```powershell
cargo run -p kl-tui -- doctor
cargo run -p kl-tui -- chat --workspace .
cargo run -p kl-tui -- run "fix the failing test" --workspace . --yes
cargo run -p kl-tui -- review --workspace .
```

源码构建完成后，启动桌面 GUI：

```powershell
bin/run-gui.bat
```

Tauri GUI 目前通过 stdio 连接本地 Core。旧版托盘、后台 daemon 和登录启动流程
保留在已删除的 Avalonia 参考项目中，尚未移植到 `gui/`。

## 组件检查

```powershell
cargo check --workspace
cargo build -p kl-sandbox --bins
cargo test --workspace
cargo test --manifest-path gui/src-tauri/Cargo.toml
(Set-Location gui; npm test; npm run build)
```

## 配置

KL 将 Core 管理的本地状态保存在 `~/.kl/`：

- `config.toml`：模型提供商、模型、策略、沙箱和审查设置
- `credentials/<provider>.key`：由 Core 管理的 API 密钥
- `sessions/`：Core 管理的会话和事件
- `mcp.toml`：启用的 MCP 服务器

Tauri GUI 将界面状态保存在 Tauri 管理的平台 app-data 目录。组件构建时，可以用
`KL_CORE_PATH` 指向已构建的 `kl-core`，或将 Core 可执行文件放在 `target/` 下。

## 下一步

- 阅读[架构说明](/zh/reference/architecture/)。
- 了解[安全模型](/zh/reference/security/)。
- 查看仓库 `docs/` 中的协议、插件和 GUI 文档。
