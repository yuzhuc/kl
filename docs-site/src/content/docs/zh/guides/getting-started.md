---
title: 快速开始
description: 从源码构建、运行并验证 KL。
sidebar:
  order: 1
---

KL 是一个本地优先的 AI 编码代理。Rust Core（`kl-core`）负责会话、模型调用、
工具、策略、沙箱和审计；TUI 与 GUI 是通过共享 `Kl.Client` 协议库连接 Core 的
C# 客户端。

## 环境要求

- Rust stable，版本由 `rust-toolchain.toml` 固定
- .NET 10 SDK
- Python 3.11+，仅用于开发脚本
- Git

发布包自带运行时。从源码构建需要 Rust 和 .NET。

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

- `--framework-dependent`：生成体积较小的版本，目标机器需要 .NET 10 Runtime。
- `--single-file`：将运行时和依赖嵌入客户端可执行文件。
- `--skip-checks`：跳过检查，加快打包循环。

## 运行 KL

TUI 提供诊断、聊天、一次性任务和审查命令：

```powershell
dotnet run --project tui/Kl.Tui -- doctor
dotnet run --project tui/Kl.Tui -- chat --workspace .
dotnet run --project tui/Kl.Tui -- run "fix the failing test" --workspace . --yes
dotnet run --project tui/Kl.Tui -- review --workspace .
```

源码构建完成后，启动桌面 GUI：

```powershell
bin/run-gui.bat
```

关闭 GUI 窗口会隐藏到托盘，本地 Core 继续运行，其他客户端可以复用；托盘退出
操作会停止 Core。

## 组件检查

```powershell
cargo check --workspace
cargo test --workspace --lib
dotnet build kl.sln
dotnet test kl.sln --no-build --no-restore -m:4
```

## 配置

KL 将本地状态保存在 `~/.kl/`：

- `config.toml`：模型提供商、模型、策略、沙箱和审查设置
- `credentials/<provider>.key`：由 Core 管理的 API 密钥
- `sessions/`：Core 管理的会话和事件
- `gui/state.json`：GUI 布局和工作区状态
- `mcp.toml`：启用的 MCP 服务器

组件构建时，可以用 `KL_CORE_PATH` 指向已构建的 `kl-core`，或将 Core 可执行文件
放在 `target/` 下。

## 下一步

- 阅读[架构说明](/zh/reference/architecture/)。
- 了解[安全模型](/zh/reference/security/)。
- 查看仓库 `docs/` 中的协议、插件和 GUI 文档。
