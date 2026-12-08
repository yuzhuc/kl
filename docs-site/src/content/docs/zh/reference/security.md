---
title: 安全模型
description: KL 的策略、审批、沙箱、凭据和审计边界。
sidebar:
  order: 3
---

KL 将 Rust Core 视为可信边界。客户端可以请求操作，但只有 Core 会评估策略、获取
审批、调用沙箱并写入审计记录。

## 权限模式

| 模式 | 行为 |
|---|---|
| `ask` | 敏感操作需要审批 |
| `plan` | 禁止写入和 Shell 操作 |
| `acceptEdits` | 自动批准编辑，Shell 和插件仍需审批 |
| `dontAsk` | 未被拒绝的操作无需交互确认 |
| `auto` | 使用已配置的自动审批策略 |
| `read-only` | 只允许读取操作 |

审批结果包括 `allow`、`deny` 和 `allow_session`。`allow_session` 会在当前会话中
记住该规则。

## 路径和命令安全

- 路径基于规范化工作区解析，除非明确授权，否则必须位于允许的根目录内。
- `.env`、凭据、`.ssh`、`.aws`、`.gnupg` 和 `.git` 等敏感路径会被拒绝或要求审批。
- Shell 命令在审批前会经过命令模式检查。
- Git 写入需要审批；只读检查会被单独识别。
- `web_fetch` 需要配置允许列表，并拒绝回环、私有、链路本地、组播和带 userinfo
  的 URL，包括重定向目标。

## 沙箱后端

`strict` 是默认沙箱模式。它要求真实操作系统后端；后端不可用时会拒绝执行。

| 平台 | 后端 | 主要控制 |
|---|---|---|
| Windows | AppContainer | 工作区授权、子进程 Job Object、回环隔离 |
| Linux | bubblewrap | 只读宿主、可写根目录、命名空间和网络隔离 |
| macOS | Seatbelt | 默认拒绝配置、授权根目录和网络策略 |

Shell 命令和 MCP 服务器进程都通过当前沙箱运行。无法包装的后端会拒绝 PTY 请求，
包括 Windows AppContainer。

## 凭据与审计

模型 API 密钥只存放在 `~/.kl/credentials/<provider>.key`，由 Core 读写。客户端通过
`provider.set_api_key` 提交新密钥，只能看到密钥是否已配置。

每次工具请求都会生成审计记录和持久化会话事件。策略拒绝会发出
`sandbox.violation`；审批会发出 `tool.approval.requested` 和
`tool.approval.resolved`。

## 已知限制

- GUI 内置终端不受 Core 策略、沙箱和审计保护。
- MCP 服务器使用 Core 启动时的工作区，而不是每个会话独立的工作区。
- 真实模型和 MCP 冒烟测试需要凭据或本地服务器。
- DNS 重绑定防护基于请求前解析。

## 延伸阅读

- 仓库文档 `docs/security/policy.md`
- 插件契约 `docs/plugin-api/README.md`
