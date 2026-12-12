// @ts-check
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import sitemap from '@astrojs/sitemap';

const root = fileURLToPath(new URL('.', import.meta.url));
const docsDir = join(root, 'src', 'content', 'docs');

/** Source file for a page URL, or undefined for pages that only exist as a redirect or fallback. */
function sourceFile(url) {
	const slug = new URL(url).pathname.replace(/^\/|\/$/g, '');
	const base = join(docsDir, slug);
	return [base + '.md', base + '.mdx', join(base, 'index.md'), join(base, 'index.mdx')].find((file) =>
		existsSync(file),
	);
}

/** ISO date of the last git commit touching the file, or undefined when there is no history. */
function lastCommit(file) {
	try {
		const date = execFileSync('git', ['log', '--format=%ct', '--max-count=1', '--', relative(root, file).split(sep).join('/')], {
			cwd: root,
			encoding: 'utf8',
		}).trim();
		return date ? new Date(Number(date) * 1000).toISOString() : undefined;
	} catch {
		return undefined;
	}
}

// https://astro.build/config
export default defineConfig({
	site: 'https://kl.arsfox.com',
	trailingSlash: 'always',
	// All locales are prefixed: /en/…, /zh/… (no unprefixed default locale).
	i18n: {
		defaultLocale: 'en',
		locales: ['en', 'zh', { path: 'zh-tw', codes: ['zh-TW'] }],
		routing: { prefixDefaultLocale: true, redirectToDefaultLocale: false },
	},
	integrations: [
		starlight({
			title: 'KL Docs',
			lastUpdated: true,
			disable404Route: true,
			customCss: ['./src/styles/custom.css'],
			components: { Head: './src/components/Head.astro' },
			routeMiddleware: ['./src/starlightRouteData.ts'],
			// Remember the language picked in the language switcher; the "/" page uses it.
			head: [
				{
					tag: 'meta',
					attrs: { property: 'og:image', content: 'https://kl.arsfox.com/og-image.png' },
				},
				{ tag: 'meta', attrs: { property: 'og:image:alt', content: 'KL Docs' } },
				{ tag: 'meta', attrs: { property: 'og:image:width', content: '1200' } },
				{ tag: 'meta', attrs: { property: 'og:image:height', content: '630' } },
				{ tag: 'meta', attrs: { name: 'twitter:image', content: 'https://kl.arsfox.com/og-image.png' } },
				{ tag: 'meta', attrs: { name: 'theme-color', content: '#ffffff', media: '(prefers-color-scheme: light)' } },
				{ tag: 'meta', attrs: { name: 'theme-color', content: '#0b0f19', media: '(prefers-color-scheme: dark)' } },
				{
					tag: 'script',
					content: `document.addEventListener('change', (e) => {
	const select = e.target.closest?.('starlight-lang-select select');
	if (!select) return;
	try { localStorage.setItem('kl-locale', new URL(select.value, location.origin).pathname.split('/')[1]); } catch {}
});`,
				},
				{
					tag: 'script',
					attrs: {
						defer: true,
						src: 'https://anystats.arsfox.com/script.js',
						'data-website-id': 'e2670b5e-bd02-4459-a5c4-fc4354867170',
					},
				},
			],
			sidebar: [
				{
					label: 'Guides',
					translations: { zh: '指南', 'zh-tw': '指南' },
					items: [{ autogenerate: { directory: 'guides' } }],
				},
				{
					label: 'Reference',
					translations: { zh: '参考', 'zh-tw': '參考' },
					items: [{ autogenerate: { directory: 'reference' } }],
				},
			],
		}),
		// Replaces Starlight's built-in sitemap to drop the "/" redirect page and
		// untranslated fallback pages (no source file for the URL) and add <lastmod>.
		sitemap({
			i18n: { defaultLocale: 'en', locales: { en: 'en', zh: 'zh', 'zh-tw': 'zh-TW' } },
			serialize: (item) => {
				const file = sourceFile(item.url);
				if (!file) return undefined;
				const next = { ...item, links: item.links?.filter((link) => sourceFile(link.url)) };
				const lastmod = lastCommit(file);
				return lastmod ? { ...next, lastmod } : next;
			},
		}),
	],
});
