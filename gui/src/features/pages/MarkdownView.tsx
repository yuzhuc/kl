import { useState, type ReactNode } from "react";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import Icon from "../../components/Icon";
import { fileWrite, openExternal } from "../../core";
import { parseMarkdown, type InlineNode, type MarkdownBlock } from "../../domain/markdown";
import { t } from "../../i18n";
import type { Lang } from "../../i18n";

function renderInline(nodes: InlineNode[], keyPrefix: string): ReactNode[] {
  return nodes.map((node, index) => {
    const key = `${keyPrefix}-${index}`;
    switch (node.type) {
      case "text": return <span key={key}>{node.text}</span>;
      case "code": return <code key={key} className="md-inline-code">{node.text}</code>;
      case "strong": return <strong key={key}>{renderInline(node.children, key)}</strong>;
      case "em": return <em key={key}>{renderInline(node.children, key)}</em>;
      case "strike": return <s key={key}>{renderInline(node.children, key)}</s>;
      case "link": return (
        <a
          key={key}
          href={node.href}
          className="md-link"
          onClick={(event) => { event.preventDefault(); void openExternal(node.href).catch(() => undefined); }}
        >{renderInline(node.children, key)}</a>
      );
    }
  });
}

function codeFileHint(language: string): [string, string] {
  const extension = language.trim().toLowerCase() === "csharp" || language.trim().toLowerCase() === "cs" || language.trim().toLowerCase() === "c#"
    ? "cs"
    : ({ rust: "rs", rs: "rs", python: "py", py: "py", javascript: "js", js: "js", typescript: "ts", ts: "ts",
      json: "json", markdown: "md", md: "md", toml: "toml", bash: "sh", sh: "sh", shell: "sh", html: "html",
      css: "css", xml: "xml", yaml: "yml", yml: "yml" } as Record<string, string>)[language.trim().toLowerCase()] ?? "txt";
  return [`snippet.${extension}`, extension];
}

function CodeBlock({ language, code, lang }: { language: string; code: string; lang: Lang }) {
  const [copied, setCopied] = useState(false);
  const [wrap, setWrap] = useState(false);
  const copy = () => {
    void navigator.clipboard.writeText(code).then(() => {
      setCopied(true);
      globalThis.setTimeout(() => setCopied(false), 1200);
    }).catch(() => undefined);
  };
  const download = async () => {
    const [fileName, extension] = codeFileHint(language);
    try {
      const path = await saveDialog({
        title: t("保存代码", lang),
        defaultPath: fileName,
        filters: [{ name: extension.toUpperCase(), extensions: [extension] }],
      });
      if (!path || Array.isArray(path)) return;
      await fileWrite(path, code);
    } catch {
      // A failed save keeps the code on screen; nothing to roll back.
    }
  };
  return (
    <div className="md-code">
      <div className="md-code-head">
        <span className="md-code-label"><Icon name="code" size={14} />{language || t("纯文本", lang)}</span>
        <div className="md-code-actions">
          <button className={wrap ? "active" : ""} onClick={() => setWrap((value) => !value)} title={t("自动换行", lang)} aria-label={t("自动换行", lang)} aria-pressed={wrap}>
            <Icon name="wrap" size={13} />
          </button>
          <button onClick={() => void download()} title={t("下载代码", lang)} aria-label={t("下载代码", lang)}>
            <Icon name="download" size={13} />
          </button>
          <button className={copied ? "copied" : ""} onClick={copy} title={t("复制代码", lang)} aria-label={t("复制代码", lang)}>
            <Icon name={copied ? "check" : "copy"} size={13} />
          </button>
        </div>
      </div>
      <pre className={wrap ? "wrap" : ""}><code>{code}</code></pre>
    </div>
  );
}

function renderBlocks(blocks: MarkdownBlock[], lang: Lang, prefix = "b"): ReactNode[] {
  return blocks.map((block, index) => {
    const key = `${prefix}-${index}`;
    switch (block.type) {
      case "paragraph": return <p key={key}>{renderInline(block.inlines, key)}</p>;
      case "heading": {
        const Tag = `h${block.level}` as "h1" | "h2" | "h3" | "h4" | "h5" | "h6";
        return <Tag key={key}>{renderInline(block.inlines, key)}</Tag>;
      }
      case "code": return <CodeBlock key={key} language={block.lang} code={block.code} lang={lang} />;
      case "quote": return <blockquote key={key}>{renderBlocks(block.blocks, lang, key)}</blockquote>;
      case "hr": return <hr key={key} />;
      case "list": {
        const List = block.ordered ? "ol" : "ul";
        return (
          <List key={key} start={block.ordered ? block.start : undefined}>
            {block.items.map((item, itemIndex) => <li key={`${key}-${itemIndex}`}>{renderInline(item, `${key}-${itemIndex}`)}</li>)}
          </List>
        );
      }
      case "table": return (
        <div key={key} className="md-table-wrap">
          <table>
            <thead><tr>{block.headers.map((cell, cellIndex) => <th key={cellIndex}>{renderInline(cell, `${key}-h-${cellIndex}`)}</th>)}</tr></thead>
            <tbody>
              {block.rows.map((row, rowIndex) => (
                <tr key={rowIndex}>{row.map((cell, cellIndex) => <td key={cellIndex}>{renderInline(cell, `${key}-${rowIndex}-${cellIndex}`)}</td>)}</tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    }
  });
}

export default function MarkdownView({ source, lang }: { source: string; lang: Lang }) {
  const blocks = parseMarkdown(source);
  return <div className="markdown-body">{renderBlocks(blocks, lang)}</div>;
}
