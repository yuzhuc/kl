import type { LibraryItemState } from "../lib/uiState";

export type LibraryTab = "recommended" | "favorites" | "folders" | "images" | "all";
export type LibrarySort = "activity" | "name" | "created";
export type LibraryTypeFilter = "all" | "images" | "docs" | "sheets" | "slides" | "pdf";
export type LibrarySourceFilter = "all" | "uploaded" | "created";

export interface LibraryViewOptions {
  tab: LibraryTab;
  query: string;
  typeFilter: LibraryTypeFilter;
  sourceFilter: LibrarySourceFilter;
  sort: LibrarySort;
  descending: boolean;
}

const IMAGE_EXTENSIONS = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg"];
const DOC_EXTENSIONS = [".md", ".markdown", ".txt", ".text", ".doc", ".docx", ".rtf"];
const SHEET_EXTENSIONS = [".csv", ".tsv", ".xls", ".xlsx", ".numbers"];
const SLIDE_EXTENSIONS = [".ppt", ".pptx", ".key"];
const PDF_EXTENSIONS = [".pdf"];
const ALL_EXTENSIONS = [...IMAGE_EXTENSIONS, ...DOC_EXTENSIONS, ...SHEET_EXTENSIONS, ...SLIDE_EXTENSIONS, ...PDF_EXTENSIONS];

function hasExtension(title: string, extensions: string[]): boolean {
  const value = title.toLocaleLowerCase();
  return extensions.some((extension) => value.endsWith(extension));
}

export function libraryTitle(item: LibraryItemState, untitled = ""): string {
  if (item.title.trim()) return item.title.trim();
  const line = item.content.split(/\r?\n/).find((value) => value.trim())?.trim() ?? "";
  if (!line) return untitled;
  return line.length <= 32 ? line : `${line.slice(0, 32)}…`;
}

export function libraryPreview(item: LibraryItemState, limit = 180): string {
  return item.content.length <= limit ? item.content : `${item.content.slice(0, limit)}…`;
}

export function isLibraryImage(item: LibraryItemState, title = libraryTitle(item)): boolean {
  return hasExtension(title, IMAGE_EXTENSIONS);
}

export function libraryUpdatedAt(item: LibraryItemState): number {
  const updated = Date.parse(item.updatedAt);
  if (Number.isFinite(updated)) return updated;
  const created = Date.parse(item.createdAt);
  return Number.isFinite(created) ? created : 0;
}

export type LibraryItemKind = "image" | "doc" | "sheet" | "slides" | "pdf" | "note";

export function libraryItemKind(item: LibraryItemState, title = libraryTitle(item)): LibraryItemKind {
  if (hasExtension(title, IMAGE_EXTENSIONS)) return "image";
  if (hasExtension(title, DOC_EXTENSIONS)) return "doc";
  if (hasExtension(title, SHEET_EXTENSIONS)) return "sheet";
  if (hasExtension(title, SLIDE_EXTENSIONS)) return "slides";
  if (hasExtension(title, PDF_EXTENSIONS)) return "pdf";
  return "note";
}

function matchesType(item: LibraryItemState, title: string, filter: LibraryTypeFilter): boolean {
  if (filter === "all") return true;
  const kind = libraryItemKind(item, title);
  if (filter === "images") return kind === "image";
  if (filter === "docs") return kind === "doc" || kind === "note";
  if (filter === "sheets") return kind === "sheet";
  if (filter === "slides") return kind === "slides";
  return kind === "pdf";
}

function matchesTab(item: LibraryItemState, title: string, tab: LibraryTab): boolean {
  if (tab === "favorites") return item.isStarred;
  if (tab === "folders") return false;
  if (tab === "images") return isLibraryImage(item, title);
  return true;
}

function compareNames(left: string, right: string): number {
  return left.localeCompare(right, undefined, { sensitivity: "base" }) || left.localeCompare(right);
}

export function selectLibraryItems(
  items: LibraryItemState[],
  options: LibraryViewOptions,
  untitled = "",
): LibraryItemState[] {
  const query = options.query.trim().toLocaleLowerCase();
  const rows = items
    .map((item) => ({ item, title: libraryTitle(item, untitled) }))
    .filter(({ item, title }) =>
      matchesTab(item, title, options.tab)
      && matchesType(item, title, options.typeFilter)
      && (options.sourceFilter === "all"
        || (options.sourceFilter === "uploaded" ? item.isUploaded : !item.isUploaded))
      && (!query
        || title.toLocaleLowerCase().includes(query)
        || item.content.toLocaleLowerCase().includes(query)))
    .sort((left, right) => {
      let result: number;
      if (options.sort === "name") result = compareNames(left.title, right.title);
      else if (options.sort === "created") result = Date.parse(left.item.createdAt) - Date.parse(right.item.createdAt) || 0;
      else result = libraryUpdatedAt(left.item) - libraryUpdatedAt(right.item);
      if (!Number.isFinite(result)) result = 0;
      return (options.descending ? -result : result) || left.item.id.localeCompare(right.item.id);
    })
    .map(({ item }) => item);

  return options.tab === "recommended" ? rows.slice(0, 20) : rows;
}
