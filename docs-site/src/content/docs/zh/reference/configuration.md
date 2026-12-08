---
title: 配置与运维
description: KL home 目录、运行时配置、诊断、限制和备份说明。
sidebar:
  order: 2
---

## KL home

除非传入 `--home`，KL 将用户状态保存在 `~/.kl`：

| 路径 | 内容 |
|---|---|
| `config.toml` | 模型提供商、模型、代理、策略、沙箱和审查设置 |
| `credentials/` | Core 管理的模型密钥和远程 Core 令牌 |
| `agents/` | 自定义代理预设 |
| `skills/` | 用户级技能 |
| `mcp.toml` | 启用的 MCP 服务器 |
| `sessions/` | Core 管理的会话数据和事件日志 |
| `gui/state.json` | GUI 工作区、布局、自动化和连接设置 |
| `gui/webview2/` | 内置浏览器配置，可安全重建 |
| `plugins/` | 共享本地插件目录 |
| `logs/core.log` | 后台本地 Core 日志 |
| `server.json` | 本地或远程端点发现信息 |

工作区中的 `AGENTS.md`、`.kl/memory/` 和项目技能会根据会话选择的工作区发现。

## 运行时覆盖

| 设置 | 用途 |
|---|---|
| `--home <path>` | 使用独立的 KL home；远程部署必须设置 |
| `--config <path>` | 使用指定配置文件启动 Core |
| `KL_CORE_PATH` | 让组件构建连接到指定 `kl-core` |
| `KL_CORE_ENDPOINT` | 使用 `tcp://`、`tls://` 或 `host:port` 连接远程 Core |
| `KL_CORE_TOKEN` | 授权非回环远程 Core 连接 |
| `KL_CORE_TLS_FINGERPRINT` | 固定校验远程 Core 证书指纹 |

环境变量会覆盖 GUI 中保存的连接设置，适合一次性会话。已发现的远程端点连接失败时
不会回退到本地 Core。

## 本地 Core 生命周期

GUI 会启动后台 `kl-core --daemon`。关闭窗口会把 GUI 隐藏到托盘，Core 继续为同一
home 中的客户端服务。托盘退出操作会发送 `kl.shutdown` 并停止它。

后台 Core 会在 KL home 下写入 `server.json` 和 `logs/core.log`。端点名称由 KL home
派生，因此不同 home 不会冲突。同一个 home 一次只能运行一个 Core。

## 诊断

```bash
kl doctor
kl --version
kl chat --workspace .
```

常用检查：

- `kl doctor` 检查本地运行时、配置和 Core 连接。
- `kl.handshake` 返回协商后的协议版本。
- `server.info` 报告当前端点和传输方式。
- 审计记录随会话保存；JSONL 是事实来源，SQLite 是查询索引。
- GUI 设置页显示 Core 版本、协议、模型提供商/模型、密钥是否已配置、Core 路径和
  KL home。

## 容量与行为限制

- 远程 Core 最多接受 64 个并发 TCP/TLS 连接。
- 每个客户端有 1024 行出站事件队列；读取过慢的客户端会断开，并可从最后序号重连。
- TLS 写入和刷新超时为 30 秒。普通 TCP 没有写入超时，不受信任网络必须使用 TLS。
- 一个 home 只能有一个 Core；两个服务共享 home 会竞争会话存储。
- 一个会话只有一个写入租约，其他客户端以只读观察者身份连接。
- `kl.shutdown` 只在本地命名管道或 UDS 上接受。
- GUI 内置终端不受 Core 策略、沙箱和审计保护。

## 备份与恢复

复制会话数据前先停止 Core。应备份整个 KL home；至少同时备份 `config.toml`、
`sessions/` 和 `credentials/`。凭据属于敏感数据，备份必须加密并限制访问。

恢复 home 时，Core 的协议范围必须能够读取原会话。保留上一版发布包，直到新 Core
成功启动并至少打开一个会话。

## 延伸阅读

- [部署指南](/zh/guides/deployment/)
- [架构](/zh/reference/architecture/)
- [安全模型](/zh/reference/security/)