import { Fragment, type ReactNode } from "react";
import { matchTextRanges } from "../domain/palette";

export default function HighlightText({ text, query }: { text: string; query: string }) {
  const ranges = matchTextRanges(text, query);
  if (ranges.length === 0) return <>{text}</>;
  const parts: ReactNode[] = [];
  let cursor = 0;
  ranges.forEach((range, index) => {
    if (range.start > cursor) parts.push(text.slice(cursor, range.start));
    parts.push(<mark key={index} className="text-match">{text.slice(range.start, range.end)}</mark>);
    cursor = range.end;
  });
  if (cursor < text.length) parts.push(text.slice(cursor));
  return <Fragment>{parts}</Fragment>;
}