// A message's Markdown, drawn (the Mac's `ChatMarkdown`): paragraphs and lists with their inline
// styles (bold, italic, links, `code` in mono on `sunken`), headings in semibold, code blocks and
// tables in a mono block. Cutting the text in blocks is drawing, not a decision (docs/decisions.md,
// « Chat ⌘K »): it stays here, as it stays in Swift on the Mac.
import { Fragment, memo, type ReactNode } from "react";
import { api } from "../api";

export type MarkdownBlock =
  | { kind: "paragraph"; source: string }
  | { kind: "heading"; source: string }
  /** A fenced code block, or a table laid out in columns. */
  | { kind: "code"; code: string };

export function markdownBlocks(text: string): MarkdownBlock[] {
  const blocks: MarkdownBlock[] = [];
  let paragraph: string[] = [];
  let table: string[] = [];
  let fence: string[] | null = null;

  const flushParagraph = () => {
    if (paragraph.length > 0) blocks.push({ kind: "paragraph", source: paragraph.join("\n") });
    paragraph = [];
  };
  const flushTable = () => {
    if (table.length > 0) blocks.push({ kind: "code", code: layOutTable(table) });
    table = [];
  };

  for (const rawLine of text.replace(/\r\n/g, "\n").split("\n")) {
    const trimmed = rawLine.trim();
    if (fence !== null) {
      if (trimmed.startsWith("```")) {
        blocks.push({ kind: "code", code: fence.join("\n") });
        fence = null;
      } else {
        fence.push(rawLine);
      }
      continue;
    }
    if (trimmed.startsWith("```")) {
      flushParagraph();
      flushTable();
      fence = [];
      continue;
    }
    if (trimmed.startsWith("|")) {
      flushParagraph();
      table.push(trimmed);
      continue;
    }
    flushTable();
    const title = heading(trimmed);
    if (trimmed === "") {
      flushParagraph();
    } else if (title !== null) {
      flushParagraph();
      blocks.push({ kind: "heading", source: title });
    } else if (trimmed.length >= 3 && /^[-*_]+$/.test(trimmed)) {
      flushParagraph();
    } else {
      paragraph.push(listItem(rawLine));
    }
  }
  if (fence !== null) blocks.push({ kind: "code", code: fence.join("\n") });
  flushParagraph();
  flushTable();
  return blocks;
}

/** « ## Titre » → « Titre ». */
function heading(line: string): string | null {
  const match = /^(#{1,6}) (.*)$/.exec(line);
  return match ? match[2].trim() : null;
}

/** « - item », « * item » → « • item », indentation kept. */
function listItem(line: string): string {
  const match = /^([ \t]*)[-*+] (.*)$/.exec(line);
  return match ? `${match[1]}• ${match[2]}` : line;
}

/** A Markdown table in columns, for a mono block; the separator row goes. */
function layOutTable(lines: string[]): string {
  const rows = lines
    .map((line) => {
      const cells = line.split("|").map((cell) => cell.trim());
      if (cells[0] === "") cells.shift();
      if (cells[cells.length - 1] === "") cells.pop();
      return cells;
    })
    .filter((cells) => !cells.every((cell) => cell !== "" && /^[-:]+$/.test(cell)))
    .map((cells) => cells.map((cell) => cell.replace(/\*\*/g, "").replace(/`/g, "")));
  const columns = Math.max(0, ...rows.map((row) => row.length));
  const widths = Array.from({ length: columns }, (_, column) =>
    Math.max(0, ...rows.map((row) => [...(row[column] ?? "")].length)),
  );
  return rows
    .map((row) =>
      widths
        .map((width, column) => {
          const cell = row[column] ?? "";
          return cell + " ".repeat(Math.max(0, width - [...cell].length));
        })
        .join("  ")
        .trimEnd(),
    )
    .join("\n");
}

// MARK: - Inline

/**
 * `code` first (nothing inside it is read), then links, bold, italic. Whitespace and line breaks
 * are kept by the stylesheet (`pre-wrap`).
 */
const INLINE =
  /(`+)([^`][\s\S]*?)\1|\[([^\]\n]+)\]\(([^)\s]+)\)|\*\*([^*\n][\s\S]*?)\*\*|__([^_\n][\s\S]*?)__|\*([^*\s][^*\n]*?)\*|(?<![\p{L}\p{N}])_([^_\s][^_\n]*?)_(?![\p{L}\p{N}])/gu;

export function Inline(props: { source: string }) {
  return <>{inline(props.source)}</>;
}

function inline(source: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  let at = 0;
  for (const match of source.matchAll(INLINE)) {
    const index = match.index ?? 0;
    if (index > at) nodes.push(source.slice(at, index));
    const key = nodes.length;
    const [, , code, linkText, href, bold, boldUnderscore, italic, italicUnderscore] = match;
    if (code !== undefined) {
      nodes.push(
        <code key={key} className="mi-md-code">
          {code}
        </code>,
      );
    } else if (linkText !== undefined && href !== undefined) {
      nodes.push(<MarkdownLink key={key} href={href} text={linkText} />);
    } else if (bold !== undefined || boldUnderscore !== undefined) {
      nodes.push(<strong key={key}>{inline(bold ?? boldUnderscore ?? "")}</strong>);
    } else {
      nodes.push(<em key={key}>{inline(italic ?? italicUnderscore ?? "")}</em>);
    }
    at = index + match[0].length;
  }
  if (at < source.length) nodes.push(source.slice(at));
  return nodes.map((node, index) => (typeof node === "string" ? <Fragment key={`t${index}`}>{node}</Fragment> : node));
}

/** A link of a message: a web page opens in the browser, never in Mirador's window. */
function MarkdownLink(props: { href: string; text: string }) {
  const web = /^https?:\/\//i.test(props.href);
  if (!web) return <>{inline(props.text)}</>;
  return (
    <a
      className="mi-md-link"
      href={props.href}
      title={props.href}
      onClick={(event) => {
        event.preventDefault();
        void api.openLink(props.href).catch(() => undefined);
      }}
    >
      {inline(props.text)}
    </a>
  );
}

/**
 * Blocks of Markdown: paragraphs, headings, mono blocks. Read again only when its text changes: the
 * thread redraws (a key typed in the composer, a read of the conversation) without reading them all.
 */
export const Markdown = memo(function Markdown(props: { text: string; className?: string }) {
  return (
    <div className={props.className ?? "mi-md"}>
      {markdownBlocks(props.text).map((block, index) => {
        switch (block.kind) {
          case "paragraph":
            return (
              <p key={index} className="mi-md-p">
                <Inline source={block.source} />
              </p>
            );
          case "heading":
            return (
              <p key={index} className="mi-md-h">
                <Inline source={block.source} />
              </p>
            );
          case "code":
            return (
              <pre key={index} className="mi-md-pre">
                {block.code}
              </pre>
            );
        }
      })}
    </div>
  );
});
