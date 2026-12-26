---
title: 架构
description: KL 如何隔离 Rust Core、SDK 客户端和模型提供商。
sidebar:
  order: 1
---

## 进程模型

```text
TUI (tui/)       GUI (gui/)       Headless / CI
    \                  /                      |
     +-------- kl-sdk (Rust) -----------------+
                    |
        JSON-RPC 2.0 over stdio or local socket
          (optional TCP/TLS remote Core)
                    |
              Rust Core (kl-core)
   sessions / agent / tools / policy / sandbox / audit
                    |
       provider APIs, MCP servers and plugins
```

Rust Core 是可信执行边界。对于协议客户端，只有 Core 会执行工具、调用模型、写入
会话或评估策略。原生 Rust TUI 和 Tauri GUI 的 Rust 后端都使用 `kl-sdk`；无界面
客户端也可以直接使用 `kl-sdk` 发起请求并渲染事件。

正式桌面客户端是 `gui/` 中的 Tauri 2 应用：前端使用 React/Vite，Rust 后端通过
`kl-sdk` 连接 Core。旧版 Avalonia 实现保留在 `gui/`，仅作为参考，不参与正式构建和发布。

GUI 的内置终端是例外：它是客户端直接启动的用户交互式 Shell，不受 KL 沙箱、
审批或审计保护。

## Rust 分层

| 层 | 职责 |
|---|---|
| `kl-protocol` | JSON-RPC 消息、事件、错误和 DTO |
| `kl-core` | 服务端、会话、编排和扩展装配 |
| `kl-agent` | 与模型无关的回合循环、工具调度和上下文压缩 |
| `kl-provider` | OpenAI 兼容、Anthropic 和 Responses 适配器 |
| `kl-tools` | 内置工具和统一执行管线 |
| `kl-policy` | 路径、命令、插件和审批决策 |
| `kl-sandbox` | Windows AppContainer、Linux bubblewrap 和 macOS Seatbelt |
| `kl-store` | 会话元数据、事件日志和投影 |
| `kl-audit` | 追加式 JSONL 审计和 SQLite 查询索引 |
| `kl-plugin-host` | Sidecar/WASM 监督和完整性校验 |
| `kl-exec` | 工具使用的命令规格与执行后端 |
| `kl-review` | 审查模式、严重级别与发现项 |
| `kl-index` | 仓库符号索引与索引文件 |
| `sdk/` (`kl-sdk`) | Rust 传输、握手、会话生命周期、重连和 C ABI |
| `kl-tui` | 基于 `kl-sdk` 的原生 Ratatui 终端界面 |

## 客户端

- `kl-sdk` 提供原生 Rust 传输、请求/响应、会话状态和事件流，源码拆分为
  `client`、`session`、`protocol` 和 `ffi` 模块。
- `kl-tui` 提供 Ratatui 终端聊天界面、审批和斜杠命令。
- `gui/` 是正式 Tauri 2 + React/Vite 桌面客户端；`gui/src-tauri/src/`
  中的 Rust 后端通过 `kl-sdk` 连接 Core，并向 React 前端发送事件。
- `gui/` 是旧版 Avalonia + C# 桥接参考项目。

## 协议与会话

- 每行一条 JSON-RPC 2.0 消息，通过 stdio 或本地命名管道/UDS 传输。
- `kl.handshake` 在会话方法前协商协议版本。
- Core 按会话发送带递增 `seq` 的事件；客户端用 `session_id + seq` 去重。
- `session.attach` 重放已存储事件并订阅实时事件。
- 会话租约允许一个写入者，其他客户端以只读观察者身份连接。
- 可选的 TCP/TLS 远程 Core 使用端点、令牌和证书指纹配置。

## 延伸阅读

- [安全模型](/zh/reference/security/)
- 仓库文档 `docs/architecture/overview.md`
- `crates/README.md` 中的各 crate 职责