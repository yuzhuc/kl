# KL 热更新计划（草案）

> 状态：P2 草案，未开始实施。2026-12-24 按当前栈（Rust Core / Tauri GUI / Rust TUI / kl-plugin-host）精简；原 .NET/Avalonia 草案见 git 历史。
>
> 目标：参考 YooAsset 的版本目录 + 内容寻址对象存储思路，为 KL 做按文件增量更新。

## 1. 结论

- **按文件增量下载：可行。** 清单 + 本地哈希对比 + 内容寻址对象存储，只下载有变化的文件。
- **运行中替换主程序：不行。** Windows 会锁定运行中的 `kl.exe` / `kl-core.exe`；Tauri GUI 的前端资源内嵌在包内（CEF 运行时随包分发），主程序类更新一律下载后重启。
- **`kl-core` 可进程级热重启。** GUI/TUI 不退出：停 core、替换文件、重启；`kl-sdk` 按 `LastSeq` 重连并 `session.resume` / `attach`，会话不丢。
- **资源可运行中热加载。** i18n、主题、字体/图片、prompt、skills 等从内嵌改为外部文件后监听重载。
- **插件走 `plugin.reload`。** sidecar / WASM 插件由 Core/插件宿主导出重载，不需要换主程序。
- **`~/.kl` 数据不受更新影响。** 会话、配置、凭据与安装目录分离，更新器不得触碰。

## 2. 能力矩阵

| 内容 | 不重启更新 | 说明 |
|---|---|---|
| `kl-core`、`kl-sandbox-runner` | 可以（进程级） | 停 core → 替换 → 重启 → 客户端自动重连并恢复会话 |
| `kl.exe`（Tauri GUI）、CEF 运行时、GUI 前端资源 | 不行 | 下载后提示重启 |
| `tui/kl.exe`（TUI） | 不行 | 下载后提示重启 |
| 插件（sidecar / WASM） | 可以 | `plugin.reload`（已在 Core 协议中） |
| i18n、主题、字体/图片、prompt、skills | 可以 | 需从内嵌资源改为外部文件并监听 |
| 会话 / 配置 / 数据 | 不需要 | 已在 `~/.kl`，与安装目录分离 |

## 3. 推荐架构：版本目录 + 对象存储

不要原地覆盖正在运行的文件。使用版本目录 + 独立更新器：

```text
安装目录/
├── current/                 ← 当前版本（目录结构同 bin/：gui/、tui/ 等）
├── versions/
│   └── 0.2.0/               ← 新版本暂存，全部就绪后原子切换
├── objects/
│   └── ab/cd/abcdef...      ← 按 SHA-256 存放的下载对象
├── updates/
├── kl-updater.exe           ← 独立更新器（Rust 小工具）
└── manifest.json            ← 本地已安装文件清单（current/ 内）
```

## 4. 远程清单

```json
{
  "version": "0.2.0",
  "channel": "stable",
  "protocol": 1,
  "published_at": "2026-11-25T12:00:00Z",
  "files": [
    {
      "path": "gui/kl.exe",
      "size": 1234567,
      "sha256": "....",
      "url": "https://example.com/objects/ab/cd/abcdef..."
    },
    {
      "path": "gui/kl-core.exe",
      "size": 123456,
      "sha256": "....",
      "url": "https://example.com/objects/ab/cd/..."
    }
  ],
  "deleted": ["gui/old-helper.exe"],
  "signature": "base64-ed25519-signature"
}
```

- `path` 相对 `current/`；`sha256` 同时用于内容校验和对象去重。
- `deleted` 列出新版本中不再需要的旧文件。
- `signature` 对清单正文签名，客户端内置公钥。
- `protocol` 与 Core 协议版本不兼容时拒绝更新。

## 5. 更新流程

1. 拉取并**验签**远程 `manifest.json`。
2. 对比本地文件哈希，只下载缺失或哈希不一致的文件。
3. 下载对象按 SHA-256 校验后写入 `objects/`。
4. 组装新版本到 `versions/<version>/`，不触碰 `current/`。
5. 所有文件就绪后提示重启：
   - 有正在跑的 turn：先完成或取消，不强杀会话；
   - core 更新可以只重启 core；
   - GUI/TUI 更新需要退出应用。
6. `kl-updater` 在所有 KL 进程退出后：
   - 等待进程退出；`current` → `current.old`；`versions/<version>` → `current`；
   - 启动新版本并健康检查；失败自动回滚 `current.old`。
7. 成功后清理旧版本和不再被引用的对象。

## 6. 三条路径

- **二进制（Core / sandbox runner）**：进程级替换 + 重启；客户端在重连期间显示重连状态，恢复后历史完整。
- **二进制（GUI / TUI 主程序）**：下载新版本 → 提示重启 → 由更新器原子切换并重启。
- **插件与外部资源**：插件经 `plugin.reload` 重载；i18n / 主题 / 字体图片 / prompt / skills 外部化后监听重载。

## 7. 需要新增的模块

1. `scripts/update_manifest.py` —— 遍历发布目录生成 `manifest.json`，计算 SHA-256、按对象去重、Ed25519 签名。
2. `kl-updater`（Rust 小工具）—— 等进程退出、原子切换版本目录、健康检查、失败回滚、重启。
3. 更新服务（Core RPC 或独立模块）—— 拉清单、验签、对比本地哈希、下载、校验、暂存。
4. GUI —— 设置页“检查更新”、启动时低频检查（如 24 小时一次）、“重启以更新”提示（当前左下角下载按钮只打开最新版本发布页）。
5. TUI —— `kl update` 复用同一更新服务与更新器。
6. Release workflow —— 生成清单、签名、上传 GitHub Releases 或静态 HTTPS 源。

## 8. 分阶段实施

1. **文件级增量更新器**：manifest + 哈希对比 + updater + 重启提示。
2. **外部化资源**：i18n / 主题 / skills / prompt 运行中热加载。
3. **core 独立热重启**：GUI 不退出、自动重连并恢复会话。
4. **插件/市场更新编排**：`plugin.reload` 与市场条目自动更新。
5. **增量压缩 / 灰度通道**：zstd、分块 Range、stable / beta。

## 9. 安全要求

- 清单必须验签；客户端内置公钥，拒绝未签名或签名错误。
- 下载对象按 SHA-256 校验后才允许落盘/替换。
- 只允许 HTTPS 更新源。
- Windows 二进制做 Authenticode 签名，减少 SmartScreen 拦截。
- 更新失败必须回滚，不能留下半个版本。
- 不触碰 `~/.kl` 下的会话、配置、凭据。

## 10. 验收标准

- 只下载有变化的文件；未变化文件不重复下载。
- 下载中断可续传，校验失败不落盘。
- 替换失败自动回滚，旧版本可继续启动。
- 有进行中的 turn 时，更新不会强杀会话。
- core 更新期间 GUI 显示重连，恢复后历史完整。
- 协议版本不兼容时拒绝更新并给出提示。
- 安装目录之外不写任何文件（日志/缓存除外）。

## 11. 待确认

- 更新源：GitHub Releases，还是自己的 HTTPS 地址？
- 签名方式：Ed25519 自签名，还是代码签名证书？
- 安装目录：`%LOCALAPPDATA%\Programs\KL`，还是用户自选？
- 是否先只做 Windows，再扩到 macOS？
- 是否需要灰度通道（stable / beta）？