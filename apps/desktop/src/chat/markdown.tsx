// A message's Markdown, drawn (the Mac's `ChatMarkdown`): paragraphs and lists with their inline
// styles (bold, italic, links, `code` in mono on `sunken`), headings in semibold, code blocks in mono
// with « Copier », tables in columns. Cutting the text in blocks is drawing, not a decision
// (docs/decisions.md, « Chat ⌘K »): it stays here, as it stays in Swift on the Mac.
import { Fragment, memo, useContext, type ReactNode } from "react";
import { api } from "../api";
import { t } from "../i18n";
import { ChatCopyButton, FindWords, Marked, markWords } from "./ChatFind";

export type MarkdownBlock =
  | { kind: "paragraph"; source: string }
  | { kind: "heading"; source: string }
  /** A fenced code block. */
  | { kind: "code"; code: string }
  /** A table: its header, then its rows, inline Markdown kept. */
  | { kind: "table"; header: string[]; rows: string[][] };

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
    if (table.length > 0) blocks.push(tableBlock(table));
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

/**
 * A Markdown table's cells. Without the separator row under its first line, it is no table: its
 * lines as they are.
 */
function tableBlock(lines: string[]): MarkdownBlock {
  const rows = lines.map(tableCells);
  if (rows.length < 2 || !isSeparator(rows[1])) return { kind: "code", code: lines.join("\n") };
  return { kind: "table", header: rows[0], rows: rows.slice(2).filter((cells) => !isSeparator(cells)) };
}

function isSeparator(cells: string[]): boolean {
  return cells.length > 0 && cells.every((cell) => /^[-:]+$/.test(cell));
}

/** « | a | b \| c | » → « a », « b | c »: a bar written `\|` is text. */
function tableCells(line: string): string[] {
  const cells = line.split(/(?<!\\)\|/).map((cell) => cell.replace(/\\\|/g, "|").trim());
  if (cells[0] === "") cells.shift();
  if (cells[cells.length - 1] === "") cells.pop();
  return cells;
}

// MARK: - Inline

/**
 * `code` first (nothing inside it is read), then links, bold, italic. Whitespace and line breaks
 * are kept by the stylesheet (`pre-wrap`).
 */
const INLINE =
  /(`+)([^`][\s\S]*?)\1|\[([^\]\n]+)\]\(([^)\s]+)\)|\*\*([^*\n][\s\S]*?)\*\*|__([^_\n][\s\S]*?)__|\*([^*\s][^*\n]*?)\*|(?<![\p{L}\p{N}])_([^_\s][^_\n]*?)_(?![\p{L}\p{N}])/gu;

export function Inline(props: { source: string }) {
  return <>{inline(props.source, useContext(FindWords))}</>;
}

/** A line without its Markdown's marks: « **Corrige** `a.ts` » → « Corrige a.ts ». */
export function inlineText(source: string): string {
  return source.replace(
    INLINE,
    (
      _whole: string,
      _ticks: string | undefined,
      code: string | undefined,
      ...rest: [string?, string?, string?, string?, string?, string?]
    ) => {
      const [linkText, , bold, boldUnderscore, italic, italicUnderscore] = rest;
      return code ?? inlineText(linkText ?? bold ?? boldUnderscore ?? italic ?? italicUnderscore ?? "");
    },
  );
}

/** `words`: those of « Rechercher dans la conversation », marked. */
function inline(source: string, words: string): ReactNode[] {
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
          {markWords(code, words)}
        </code>,
      );
    } else if (linkText !== undefined && href !== undefined) {
      nodes.push(<MarkdownLink key={key} href={href} text={linkText} />);
    } else if (bold !== undefined || boldUnderscore !== undefined) {
      nodes.push(<strong key={key}>{inline(bold ?? boldUnderscore ?? "", words)}</strong>);
    } else {
      nodes.push(<em key={key}>{inline(italic ?? italicUnderscore ?? "", words)}</em>);
    }
    at = index + match[0].length;
  }
  if (at < source.length) nodes.push(source.slice(at));
  return nodes.map((node, index) =>
    typeof node === "string" ? <Fragment key={`t${index}`}>{markWords(node, words)}</Fragment> : node,
  );
}

/** A link of a message: a web page opens in the browser, never in Mirador's window. */
function MarkdownLink(props: { href: string; text: string }) {
  const text = inline(props.text, useContext(FindWords));
  const web = /^https?:\/\//i.test(props.href);
  if (!web) return <>{text}</>;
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
      {text}
    </a>
  );
}

/** A fenced block of code, « Copier » at its top right while the pointer is on it. */
function CodeBlock(props: { code: string }) {
  return (
    <div className="mi-md-code-block">
      <pre className="mi-md-pre">
        <Marked text={props.code} />
      </pre>
      <ChatCopyButton className="mi-md-copy" label={t("Copier le code")} text={props.code} />
    </div>
  );
}

/** A column of short words keeps them on one line: the long ones give it their room. */
const SHORT_CELL = 16;

/** Its header in semibold, a rule under each row; scrolled sideways when a word is wider than its column. */
function Table(props: { header: string[]; rows: string[][] }) {
  const columns = Math.max(props.header.length, ...props.rows.map((row) => row.length));
  const places = Array.from({ length: columns }, (_, column) => column);
  const short = places.map((column) =>
    [props.header, ...props.rows].every((row) => inlineText(row[column] ?? "").length <= SHORT_CELL),
  );
  return (
    <div className="mi-md-table-box">
      <table className="mi-md-table">
        <thead>
          <tr>
            {places.map((column) => (
              <th key={column} scope="col" className={short[column] ? "is-short" : undefined}>
                <Inline source={props.header[column] ?? ""} />
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {props.rows.map((row, index) => (
            <tr key={index}>
              {places.map((column) => (
                <td key={column} className={short[column] ? "is-short" : undefined}>
                  <Inline source={row[column] ?? ""} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/**
 * Blocks of Markdown: paragraphs, headings, code, tables. Read again only when its text changes: the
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
            return <CodeBlock key={index} code={block.code} />;
          case "table":
            return <Table key={index} header={block.header} rows={block.rows} />;
        }
      })}
    </div>
  );
});
