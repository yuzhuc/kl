---
title: 部署
description: 构建并验证 KL 发布包，以及通过 TCP 或 TLS 运行远程 Core。
sidebar:
  order: 2
---

KL 可以以桌面发布包、多个客户端共享的本地 Core，或通过 TCP/TLS 访问的远程
Core 运行。选择哪种模式，取决于工具和模型调用应该在什么地方执行。

## 部署模式

| 模式 | 适用场景 | Core 位置 |
|---|---|---|
| 桌面发布包 | 单个用户的工作站 | 与 TUI/GUI 可执行文件放在一起 |
| 本地 Core | 多个本地客户端共享会话 | 后台本地进程 |
| 远程 Core | 共享构建机或服务器 | 客户端通过 TCP 或 TLS 访问 |

无论使用哪种模式，Rust Core 都负责执行工具、调用模型和实施策略。客户端不会
获得模型 API 密钥，也不会直接执行工具。

## 发布矩阵

当前发布流程支持：

| RID | Rust target | 包含 GUI |
|---|---|---|
| `win-x64` | `x86_64-pc-windows-msvc` | 是 |
| `win-arm64` | `aarch64-pc-windows-msvc` | 是 |
| `linux-x64` | `x86_64-unknown-linux-musl` | 否 |
| `linux-arm64` | `aarch64-unknown-linux-musl` | 否 |
| `osx-arm64` | `aarch64-apple-darwin` | 是 |

Linux 发布包目前只包含 TUI 和 Core。增加或删除 RID 需要先写架构决策记录。

## 构建发布包

Windows x64，包含 GUI：

```powershell
python scripts/package.py --self-contained --gui --rid win-x64 --rust-target x86_64-pc-windows-msvc
python scripts/verify_package.py --gui --rid win-x64
```

在 Linux 构建机上构建 Linux x64：

```bash
python scripts/package.py --self-contained --rid linux-x64 \
  --rust-target x86_64-unknown-linux-musl --zig
python scripts/verify_package.py --rid linux-x64
```

macOS arm64：

```bash
python scripts/package.py --self-contained --gui --rid osx-arm64 --rust-target aarch64-apple-darwin
python scripts/verify_package.py --gui --rid osx-arm64
```

输出位置：

```text
bin/<rid>/
bin/kl-<rid>.zip        # Windows
bin/kl-<rid>.tar.gz     # Linux 和 macOS
```

发布包包含 C# 客户端、`kl-core`、`kl-sandbox-runner`，使用
`--self-contained` 时还包含 .NET 运行时。包含 GUI 时，GUI 位于 `gui/`。

如果只需要当前主机上的快速部署，可以运行 `python scripts/build.py`，输出到
`bin/gui` 和 `bin/tui`。它不会生成发布归档。

## 运行本地构建

`python scripts/build.py` 会生成当前主机的启动器：

Windows：

```powershell
bin\run-gui.bat
bin\run-tui.bat
```

Linux 或 macOS：

```bash
bin/run-gui.sh
bin/run-tui.sh
```

## 运行发布归档

解压 `scripts/package.py` 生成的归档。

- TUI：Windows 运行 `kl.exe`，Linux/macOS 运行 `./kl`。
- GUI：发布包包含 GUI 时，Windows 运行 `gui\kl.exe`，macOS 运行 `./gui/kl`。



## 部署远程 Core

在服务器上使用独立的 KL home，并避免把令牌写进 Shell 历史：

```bash
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --config /srv/kl-home/config.toml
```

监听非回环地址时必须提供 `--token`。同一个 home 目录只能运行一个 Core。

### 启用 TLS

生成证书和私钥：

```bash
python scripts/make-tls-cert.py --out-dir tls
```

使用 TLS 启动：

```bash
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --tls-cert tls/cert.pem \
  --tls-key tls/key.pem
```

Core 会输出证书指纹，并将 `tls://host:port` 端点写入 `server.json`。客户端固定
校验 SHA-256 指纹，不校验 CA 链。请通过独立渠道分发指纹；重新生成证书后必须更新
所有客户端。

### 配置客户端

所有基于 `Kl.Client` 的客户端都支持：

```bash
export KL_CORE_ENDPOINT="tls://build-box:8787"
export KL_CORE_TOKEN="<secret>"
export KL_CORE_TLS_FINGERPRINT="<sha256>"
```

Windows PowerShell 使用 `$env:KL_CORE_ENDPOINT`、`$env:KL_CORE_TOKEN` 和
`$env:KL_CORE_TLS_FINGERPRINT`。

GUI 也可以在 **设置 → 连接 → 控制其他设备 → 远程 KL Core** 中保存地址、令牌和指纹。端点和指纹
保存在 `gui/state.json`，令牌保存在 `credentials/core.token`。

## 运维与升级

- 替换二进制文件时保留 `~/.kl` 或配置的 KL home；其中包含配置、会话和凭据。
- 替换 Core 前先停止旧进程。本地传输可用 `kl.shutdown`；远程 TCP/TLS 客户端
  不能关闭 Core。
- 保留上一版发布包目录，以便切换启动器回滚。
- 用 `kl --version`、`kl doctor` 和一个测试会话验证新版本。
- 将远程 Core 视为对服务器账号的 Shell 访问。使用 TLS 和防火墙；令牌只负责
  授权，不负责隔离服务器。
- 同时备份 `config.toml`、`sessions/` 和 `credentials/`，并保护备份，因为其中
  包含模型 API 密钥。

## 发布流程

GitHub Actions 发布流程需要手动启动，并创建 `v<version>-rc1`、
`v<version>-rc2` 等标签。它构建上述五个 RID，运行发布包验证，然后把归档发布到
GitHub Release。

## 延伸阅读

- [配置与运维](/zh/reference/configuration/)
- [安全模型](/zh/reference/security/)
- 仓库文档 `docs/remote-core.md`