export type InlineNode =
  | { type: "text"; text: string }
  | { type: "code"; text: string }
  | { type: "strong"; children: InlineNode[] }
  | { type: "em"; children: InlineNode[] }
  | { type: "strike"; children: InlineNode[] }
  | { type: "link"; href: string; children: InlineNode[] };

export type MarkdownBlock =
  | { type: "paragraph"; inlines: InlineNode[] }
  | { type: "heading"; level: 1 | 2 | 3 | 4 | 5 | 6; inlines: InlineNode[] }
  | { type: "code"; lang: string; code: string }
  | { type: "list"; ordered: boolean; start: number; items: InlineNode[][] }
  | { type: "quote"; blocks: MarkdownBlock[] }
  | { type: "table"; headers: InlineNode[][]; rows: InlineNode[][][] }
  | { type: "hr" };

function findClosing(source: string, marker: string, from: number): number {
  const index = source.indexOf(marker, from);
  if (index <= from) return -1;
  return index;
}

function parseInlineRange(source: string): InlineNode[] {
  const nodes: InlineNode[] = [];
  let text = "";
  const flush = () => {
    if (text) {
      nodes.push({ type: "text", text });
      text = "";
    }
  };
  for (let i = 0; i < source.length;) {
    const rest = source.slice(i);
    if (rest.startsWith("\\") && i + 1 < source.length) {
      text += source[i + 1];
      i += 2;
      continue;
    }
    if (source[i] === "`") {
      let ticks = 1;
      while (source[i + ticks] === "`") ticks += 1;
      const marker = "`".repeat(ticks);
      const end = source.indexOf(marker, i + ticks);
      if (end > i + ticks - 1) {
        flush();
        nodes.push({ type: "code", text: source.slice(i + ticks, end).trim() });
        i = end + ticks;
        continue;
      }
    }
    const link = /^\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/.exec(rest);
    if (link) {
      flush();
      nodes.push({ type: "link", href: link[2], children: parseInline(link[1]) });
      i += link[0].length;
      continue;
    }
    const pairs: Array<[string, "strong" | "em" | "strike"]> = [
      ["**", "strong"], ["__", "strong"], ["~~", "strike"], ["*", "em"], ["_", "em"],
    ];
    let matched = false;
    for (const [marker, type] of pairs) {
      if (!rest.startsWith(marker)) continue;
      if (type === "em" && (marker === "_" && /[A-Za-z0-9]/.test(source[i - 1] ?? ""))) continue;
      const end = findClosing(source, marker, i + marker.length);
      if (end < 0) continue;
      const inner = source.slice(i + marker.length, end);
      if (!inner.trim() || inner.startsWith(" ") || inner.endsWith(" ")) continue;
      flush();
      nodes.push({ type, children: parseInline(inner) } as InlineNode);
      i = end + marker.length;
      matched = true;
      break;
    }
    if (matched) continue;
    text += source[i];
    i += 1;
  }
  flush();
  return nodes;
}

export function parseInline(source: string): InlineNode[] {
  return parseInlineRange(source.replace(/\r\n?/g, "\n"));
}

function splitTableRow(line: string): string[] {
  let row = line.trim();
  if (row.startsWith("|")) row = row.slice(1);
  if (row.endsWith("|")) row = row.slice(0, -1);
  return row.split("|").map((cell) => cell.trim());
}

function isTableSeparator(line: string): boolean {
  const cells = splitTableRow(line);
  return cells.length > 0 && cells.every((cell) => /^:?-{2,}:?$/.test(cell));
}

function listMatch(line: string): { ordered: boolean; marker: string; text: string; start: number } | null {
  const unordered = /^\s*[-*+]\s+(.*)$/.exec(line);
  if (unordered) return { ordered: false, marker: "-", text: unordered[1], start: 1 };
  const ordered = /^\s*(\d+)[.)]\s+(.*)$/.exec(line);
  if (ordered) return { ordered: true, marker: "1.", text: ordered[2], start: Number(ordered[1]) };
  return null;
}

function isBlockStart(lines: string[], index: number): boolean {
  const line = lines[index];
  return /^\s*(```|~~~)/.test(line)
    || /^\s{0,3}#{1,6}\s+/.test(line)
    || /^\s{0,3}>\s?/.test(line)
    || /^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/.test(line)
    || listMatch(line) !== null
    || (line.includes("|") && index + 1 < lines.length && isTableSeparator(lines[index + 1]));
}

/** Browser-safe Markdown subset used by chat and skill previews. */
export function parseMarkdown(source: string): MarkdownBlock[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const blocks: MarkdownBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i += 1;
      continue;
    }

    const fence = /^\s*(```|~~~)\s*([^\s`]*)\s*$/.exec(line);
    if (fence) {
      const marker = fence[1][0];
      const lang = fence[2] || "text";
      const code: string[] = [];
      i += 1;
      while (i < lines.length && !new RegExp(`^\\s*${marker}{3,}`).test(lines[i])) {
        code.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) {
        i += 1;
      } else if (code.at(-1) === "") {
        code.pop();
      }
      blocks.push({ type: "code", lang, code: code.join("\n") });
      continue;
    }

    const heading = /^\s{0,3}(#{1,6})\s+(.*?)(?:\s+#+)?\s*$/.exec(line);
    if (heading) {
      blocks.push({ type: "heading", level: heading[1].length as 1 | 2 | 3 | 4 | 5 | 6, inlines: parseInline(heading[2]) });
      i += 1;
      continue;
    }

    if (/^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/.test(line)) {
      blocks.push({ type: "hr" });
      i += 1;
      continue;
    }

    if (/^\s{0,3}>\s?/.test(line)) {
      const quote: string[] = [];
      while (i < lines.length && /^\s{0,3}>\s?/.test(lines[i])) {
        quote.push(lines[i].replace(/^\s{0,3}>\s?/, ""));
        i += 1;
      }
      blocks.push({ type: "quote", blocks: parseMarkdown(quote.join("\n")) });
      continue;
    }

    if (line.includes("|") && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
      const headers = splitTableRow(line).map(parseInline);
      i += 2;
      const rows: InlineNode[][][] = [];
      while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
        const cells = splitTableRow(lines[i]);
        rows.push(headers.map((_, index) => parseInline(cells[index] ?? "")));
        i += 1;
      }
      blocks.push({ type: "table", headers, rows });
      continue;
    }

    const firstItem = listMatch(line);
    if (firstItem) {
      const ordered = firstItem.ordered;
      const start = firstItem.start;
      const items: InlineNode[][] = [];
      while (i < lines.length) {
        const item = listMatch(lines[i]);
        if (!item || item.ordered !== ordered) break;
        let text = item.text;
        i += 1;
        while (i < lines.length && /^\s{2,}\S/.test(lines[i]) && !listMatch(lines[i])) {
          text += "\n" + lines[i].trim();
          i += 1;
        }
        items.push(parseInline(text));
      }
      blocks.push({ type: "list", ordered, start, items });
      continue;
    }

    const paragraph: string[] = [line];
    i += 1;
    while (i < lines.length && lines[i].trim() && !isBlockStart(lines, i)) {
      paragraph.push(lines[i]);
      i += 1;
    }
    blocks.push({ type: "paragraph", inlines: parseInline(paragraph.join("\n")) });
  }
  return blocks;
}

export function plainText(source: string): string {
  const inlineText = (nodes: InlineNode[]): string => nodes.map((node) => {
    if (node.type === "text" || node.type === "code") return node.text;
    return inlineText(node.children);
  }).join("");
  const blockText = (block: MarkdownBlock): string => {
    switch (block.type) {
      case "paragraph": case "heading": return inlineText(block.inlines);
      case "code": return block.code;
      case "list": return block.items.map(inlineText).join("\n");
      case "quote": return block.blocks.map(blockText).join("\n");
      case "table": return [...block.headers, ...block.rows.flat()].map(inlineText).join(" ");
      case "hr": return "";
    }
  };
  return parseMarkdown(source).map(blockText).join("\n");
}