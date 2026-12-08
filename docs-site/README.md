# KL Docs

KL 项目的文档站，基于 [Astro Starlight](https://starlight.astro.build/)，使用 Bun。

## 开发

```sh
bun install
bun run dev      # http://localhost:4321
bun run build    # 输出到 dist/
bun run preview  # 预览构建结果
```

## 语言（i18n）

所有语言都带路径前缀，没有根路径默认语言：

| 内容 | URL | 语言 |
| --- | --- | --- |
| `src/content/docs/en/…` | `/en/…` | 英文 |
| `src/content/docs/zh/…` | `/zh/…` | 简体中文 |
| `src/content/docs/zh-tw/…` | `/zh-tw/…` | 繁体中文（界面语言 `zh-TW`） |

- 根路径 `/` 由 `src/pages/index.astro` 跳转，优先级：语言切换器记住的选择（`localStorage`）→ 浏览器语言 → `en`。`zh-TW`/`zh-HK`/`zh-MO`/`zh-Hant` 去 `/zh-tw/`，其他 `zh*` 去 `/zh/`。
- 某语言缺页时自动回退到英文内容（默认语言），不会回退到简体中文，所以每个页面尽量三种语言都放。
- 回退页会自动加 `<meta name="robots" content="noindex">`，不参与搜索收录（见 `src/components/Head.astro`）。
- 语言切换、侧边栏分组由 Starlight 自动处理；新增页面时在三个目录下用相同路径。
- 需要覆盖 Starlight 界面文案时，改 `src/content/i18n/{en,zh,zh-tw}.json`（键名见 Starlight 文档 Translations）。

## 添加语言

1. `astro.config.mjs` 的 `i18n.locales` 加语言。带大小写的语言用扩展写法，`path` 必须小写，否则内容会被当成英文回退：

   ```js
   locales: ['en', 'zh', { path: 'zh-tw', codes: ['zh-TW'] }]
   ```

   （Astro 用 slug 生成内容条目 id 时会转小写，locale key 必须和内容目录名一致。）

2. 新建 `src/content/docs/<path>/` 并翻译页面。
3. 同步 `sidebar` 的 `translations`、根路径跳转逻辑、`sitemap` 的 `i18n.locales`。

## 404

`src/pages/404.astro` 是所有语言共用的 404 页（静态托管只有一个 `/404.html`），内容中、英、繁体三种语言。`disable404Route: true` 关闭 Starlight 自动注入的重复 404 路由；页面通过 `StarlightPage` 保持站点布局，并设置 `pagefind: false` 避免进入搜索索引。

修改标题或文案直接改这个文件。

## SEO

- 每页自动生成 canonical、hreflang（en / zh / zh-TW / x-default）、OG/Twitter 卡片和 JSON-LD（`src/components/Head.astro`）。
- `public/robots.txt` 指向 `/sitemap-index.xml`；sitemap 会排除根跳转页和缺翻译的回退页。
- 有 git 历史后，sitemap 每条 URL 带 `<lastmod>`（内容文件最后一次提交时间），页面底部也显示更新时间；没有 git 历史时自动省略，不会报错。
- 根跳转页和缺翻译回退页都带 `noindex`；回退页的 `<html lang>` 会被改成英文（正文本来就是英文），由 `src/starlightRouteData.ts` 处理。
- 分享图 `public/og-image.png`（1200×630）。换图后同步 `astro.config.mjs` 里 `og:image` / `twitter:image` 的地址。

## 定制

- 颜色/字体：改 `src/styles/custom.css`（已在 `customCss` 注册），覆盖 `--sl-color-accent*` 等 Starlight 变量；深色主题用 `:root[data-theme='dark']`。不要引入网络字体，现在的系统字体栈就是最快的。
- 组件：`starlight({ components: { Footer: './src/components/Footer.astro' } })`。小幅追加可以包一层默认组件（`import Default from '@astrojs/starlight/components/Footer.astro'`），结构大改就复制 `node_modules/@astrojs/starlight/dist/components/<Name>.astro` 过来改。
- 已有覆盖：`src/components/Head.astro`（noindex、JSON-LD），`src/starlightRouteData.ts`（回退页语言）。新增 meta 加到 config 的 `head` 或 Head 里，不要再建第二个 Head。
- 根页面 `/` 是普通 Astro 页面（`src/pages/index.astro`），不走 Starlight 布局。想做成带布局的落地页可以用 `StarlightPage`，但要同时去掉它的 `noindex`，并把 URL 加进 sitemap `serialize` 的白名单。

## 部署

产物是纯静态文件（`bun run build` → `dist/`），不需要 Node.js 运行时，任何 Pages / 静态托管都能直接托管。

`site` 已设为 `https://kl.arsfox.com`，sitemap（`/sitemap-index.xml`）、canonical、hreflang 都会自动生成。
换域名时改 `astro.config.mjs` 里的 `site`。

在 Pages 平台（Cloudflare Pages、EdgeOne Pages 等）连仓库：项目根目录设为 `docs-site`，构建命令 `bun run build`，输出目录 `dist`。
识别 `bun.lock` 的平台会自动用 bun；不支持 bun 时用 `npm install` + `npm run build`，Astro 本身不依赖包管理器。
自定义域名在平台控制台配置，仓库里不需要额外文件。

如果以后改用 GitHub Pages，需要另外加 `public/.nojekyll`（否则 `_astro/` 不会被发布）并配置自定义域名。

## 部署到 Cloudflare Workers
纯静态托管（无 Worker 脚本）：先构建再部署。
```sh
bun run build
npx wrangler deploy
```
- `wrangler.jsonc` 只声明了 `dist/` 静态资源目录，部署后不跑任何代码。
- `public/_headers` 让带哈希的资源（`/_astro/*`、`/pagefind/*`）缓存一年，回头客几乎不产生请求；HTML 走默认缓存。
- 自定义域名在 Cloudflare 控制台 Workers → Custom Domains 里加，仓库里配不了。
- 首次部署先 `npx wrangler login` 登录。

## 部署到阿里云 ESA Pages
在 ESA 控制台导入 GitHub 仓库，项目根目录设为 `docs-site`，构建会自动读取 `esa.jsonc`（有它在时控制台里的构建配置会被忽略）。
- `installCommand` / `buildCommand` 用 bun，和本地一致。
- `notFoundStrategy` 用 `404Page`：多页站，未匹配路径返回 `dist/404.html`。
- 注意 `name` 必须和控制台里的现有项目同名，否则会新建一个项目而不是更新旧的。
