// A conversation's messages (the Mac's `ChatThread`): the user's on the right on `fill`, with the
// images they joined as chips above their text; Claude's as plain text; the tools in between as
// quiet mono rows that open into a card (the full command, the diff with its line numbers, the
// output). Stays at the bottom as messages arrive, unless the user scrolled up to read; then a
// round arrow at the bottom brings the end back. Reaching the top asks for the previous page and
// keeps the message that was on top in place.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import type { ChatMessageView, DiffLineView } from "../types";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { t, tn } from "../i18n";
import { ChatWorkingLine, turnStart } from "./ChatWorkingLine";
import { ImageChip } from "./ChatImages";
import { Markdown } from "./markdown";

/** A message, or tools used in a row (folded together). */
type ThreadItem =
  { kind: "message"; id: string; message: ChatMessageView } | { kind: "tools"; id: string; tools: ChatMessageView[] };

function threadItems(messages: ChatMessageView[]): ThreadItem[] {
  const items: ThreadItem[] = [];
  for (const message of messages) {
    const last = items[items.length - 1];
    if (message.role === "tool") {
      if (last?.kind === "tools") last.tools.push(message);
      else items.push({ kind: "tools", id: `tools-${message.id}`, tools: [message] });
    } else {
      items.push({ kind: "message", id: message.id, message });
    }
  }
  return items;
}

function reducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function ChatThread(props: {
  sessionId: string;
  messages: ChatMessageView[];
  /** Older messages may be left: reaching the top asks for them. */
  canLoadOlder?: boolean;
  onLoadOlder?: () => void;
  /** How many messages are older than those shown, when the core knows. */
  olderCount?: number | null;
  /** « Claude travaille… », under the last message while the session runs. */
  runningLine?: string | null;
}) {
  const { messages, canLoadOlder = false, onLoadOlder } = props;
  const items = useMemo(() => threadItems(messages), [messages]);
  const frame = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const nearBottom = useRef(true);
  /** The user scrolled away from the end: the arrow that brings it back shows. */
  const [awayFromEnd, setAwayFromEnd] = useState(false);
  /** A smooth scroll to the end is under way: the places it goes through are not the user's. */
  const followingToEnd = useRef(false);
  /** The item on top before older messages were asked for, and where it was. */
  const anchor = useRef<{ id: string; top: number } | null>(null);
  const [loadingOlder, setLoadingOlder] = useState(false);

  const itemElement = (id: string): HTMLElement | null =>
    scroller.current?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id)}"]`) ?? null;

  const scrollToBottom = useCallback((smooth: boolean) => {
    const box = scroller.current;
    if (!box) return;
    followingToEnd.current = smooth;
    box.scrollTo({ top: box.scrollHeight, behavior: smooth ? "smooth" : "auto" });
  }, []);

  // A new conversation starts at its bottom, and fades in rising a little (the thread stays in
  // the page from one conversation to another: a CSS animation would only play the first time).
  useLayoutEffect(() => {
    anchor.current = null;
    setLoadingOlder(false);
    nearBottom.current = true;
    setAwayFromEnd(false);
    scrollToBottom(false);
    if (!reducedMotion()) {
      frame.current?.animate(
        [
          { opacity: 0, transform: "translateY(4px)" },
          { opacity: 1, transform: "none" },
        ],
        {
          duration: 180,
          easing: "ease-out",
        },
      );
    }
  }, [props.sessionId, scrollToBottom]);

  // The older page arrived: the message that was on top stays where it was.
  const firstId = messages[0]?.id;
  useLayoutEffect(() => {
    const kept = anchor.current;
    if (!kept) return;
    anchor.current = null;
    setLoadingOlder(false);
    const box = scroller.current;
    const element = itemElement(kept.id);
    if (!box || !element) return;
    const top = element.getBoundingClientRect().top - box.getBoundingClientRect().top;
    box.scrollTop += top - kept.top;
  }, [firstId]);

  // A new message at the bottom: followed when the user was there.
  const lastId = messages[messages.length - 1]?.id;
  useLayoutEffect(() => {
    if (nearBottom.current) scrollToBottom(!reducedMotion());
  }, [lastId, props.runningLine]);

  // The thread grows or shrinks under the user (a tool opens, « + N actions »): where it stands
  // is measured again, without scrolling. A tool opened at the bottom leaves the end below; the
  // next message is then not followed (it was, the scroll event never coming).
  useEffect(() => {
    const box = scroller.current;
    const column = box?.firstElementChild;
    if (!box || !column) return;
    const observer = new ResizeObserver(() => {
      const atEnd = box.scrollTop + box.clientHeight >= box.scrollHeight - 48;
      nearBottom.current = atEnd || followingToEnd.current;
      setAwayFromEnd(!nearBottom.current);
    });
    observer.observe(column);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!canLoadOlder) {
      anchor.current = null;
      setLoadingOlder(false);
    }
  }, [canLoadOlder]);

  const onScroll = () => {
    const box = scroller.current;
    if (!box) return;
    const atEnd = box.scrollTop + box.clientHeight >= box.scrollHeight - 48;
    if (atEnd) followingToEnd.current = false;
    nearBottom.current = atEnd || followingToEnd.current;
    setAwayFromEnd(!nearBottom.current);
    // At the top: the previous page, once at a time.
    if (box.scrollTop < 160 && canLoadOlder && !anchor.current && onLoadOlder) {
      const first = items[0];
      const element = first ? itemElement(first.id) : null;
      if (!first || !element) return;
      anchor.current = { id: first.id, top: element.getBoundingClientRect().top - box.getBoundingClientRect().top };
      setLoadingOlder(true);
      onLoadOlder();
    }
  };

  /** The arrow: to the end, smoothly; what arrives meanwhile is followed. */
  const toEnd = () => {
    nearBottom.current = true;
    setAwayFromEnd(false);
    scrollToBottom(!reducedMotion());
  };
  /** The user scrolls (wheel, touch, keys, the scroll bar): a smooth scroll under way stops counting. */
  const takeOver = () => {
    followingToEnd.current = false;
  };

  return (
    <div className="mi-chat-thread-frame" ref={frame}>
      <div
        className="mi-chat-thread"
        ref={scroller}
        onScroll={onScroll}
        onWheel={takeOver}
        onTouchStart={takeOver}
        onKeyDown={takeOver}
        onMouseDown={(event) => {
          if (event.target === event.currentTarget) takeOver();
        }}
      >
        <div className="mi-chat-column">
          {loadingOlder ? (
            <div className="mi-chat-older is-loading">
              <Busy />
              {t("Messages précédents…")}
            </div>
          ) : canLoadOlder ? (
            <OlderDivider count={props.olderCount ?? null} />
          ) : null}
          {items.map((item) =>
            item.kind === "tools" ? (
              <ToolRun key={item.id} id={item.id} tools={item.tools} />
            ) : item.message.role === "user" ? (
              <UserMessage key={item.id} id={item.id} message={item.message} />
            ) : (
              <div key={item.id} data-item={item.id} className="mi-chat-assistant">
                <Markdown text={item.message.text} />
              </div>
            ),
          )}
          {props.runningLine ? <ChatWorkingLine text={props.runningLine} since={turnStart(messages)} /> : null}
        </div>
      </div>
      {awayFromEnd ? (
        <button
          type="button"
          className="mi-chat-to-end"
          title={t("Aller à la fin")}
          aria-label={t("Aller à la fin de la conversation")}
          onClick={toEnd}
        >
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path
              d="M8 3v10M3.5 8.5 8 13l4.5-4.5"
              stroke="currentColor"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </button>
      ) : null}
    </div>
  );
}

/**
 * A message of the user, on the right on `fill`: the images joined to it as chips above its
 * text (an image alone has no text).
 */
function UserMessage(props: { id: string; message: ChatMessageView }) {
  const { message } = props;
  const images = message.images ?? [];
  const label = message.text !== "" ? t("Demande : {0}", message.text) : t("Demande");
  if (images.length === 0) {
    return (
      <div data-item={props.id} className="mi-chat-user" aria-label={label}>
        <Markdown text={message.text} className="mi-md mi-chat-bubble" />
      </div>
    );
  }
  return (
    <div data-item={props.id} className="mi-chat-user">
      <div className="mi-chat-bubble mi-chat-bubble--images" aria-label={label}>
        <div className="mi-chat-bubble-images">
          {images.map((image, index) => (
            <ImageChip key={`${image.path}-${index}`} image={image} />
          ))}
        </div>
        {message.text !== "" ? <Markdown text={message.text} /> : null}
      </div>
    </div>
  );
}

/** « 12 messages plus anciens, chargés en remontant », between two rules. */
function OlderDivider(props: { count: number | null }) {
  const label =
    props.count === null || props.count <= 0
      ? t("Messages plus anciens, chargés en remontant")
      : tn(
          props.count,
          "{0} message plus ancien, chargé en remontant",
          "{0} messages plus anciens, chargés en remontant",
        );
  return <div className="mi-chat-older">{label}</div>;
}

/** Above this many tools, a run is folded to its last rows. */
const FOLD_ABOVE = 4;
const SHOWN_WHEN_FOLDED = 3;

/** Tools used in a row: one quiet row each, opened into a card on click; « + N actions » for a long run. */
function ToolRun(props: { id: string; tools: ChatMessageView[] }) {
  const { tools } = props;
  const [unfolded, setUnfolded] = useState(false);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const foldable = tools.length > FOLD_ABOVE;
  const folded = !unfolded && foldable;
  // The earlier tools, once unfolded, grow in above the last ones (which keep their place in the list).
  const earlier = foldable ? tools.slice(0, -SHOWN_WHEN_FOLDED) : [];
  const last = foldable ? tools.slice(-SHOWN_WHEN_FOLDED) : tools;
  const hidden = tools.length - SHOWN_WHEN_FOLDED;
  const line = (tool: ChatMessageView) => (
    <ToolLine
      key={tool.id}
      tool={tool}
      expanded={expanded.has(tool.id)}
      onToggle={() =>
        setExpanded((current) => {
          const next = new Set(current);
          if (next.has(tool.id)) next.delete(tool.id);
          else next.add(tool.id);
          return next;
        })
      }
    />
  );

  return (
    <div className="mi-chat-tools" data-item={props.id}>
      {folded ? (
        <button
          type="button"
          className="mi-chat-folded"
          title={t("Afficher toutes les actions")}
          aria-label={t("Afficher toutes les actions")}
          onClick={() => setUnfolded(true)}
        >
          <span className="mi-chat-tool-chevron" aria-hidden="true">
            ⋯
          </span>
          {tn(hidden, "+ {0} action", "+ {0} actions")}
        </button>
      ) : null}
      {foldable && unfolded ? (
        <div className="mi-chat-tools-earlier">
          <div className="mi-chat-tools-earlier-inner">{earlier.map(line)}</div>
        </div>
      ) : null}
      {last.map(line)}
    </div>
  );
}

/** The whole command or path, when the row cuts it. */
function fullCommand(tool: ChatMessageView): string | null {
  const detail = tool.detail;
  if (!detail || detail === tool.text || detail === tool.toolTarget) return null;
  // A path the row already names in short.
  if (tool.toolTarget && detail.endsWith(`/${tool.toolTarget}`)) return null;
  return detail;
}

function hasDetail(tool: ChatMessageView): boolean {
  return fullCommand(tool) !== null || (tool.output ?? "") !== "" || tool.diff.length > 0;
}

/**
 * Opening a tool: its detail is put in folded (height 0), laid out, then opened, so the height grows
 * from the row's to the card's; kept once opened, so that closing folds it back the same way.
 */
function useUnfold(open: boolean, body: RefObject<HTMLDivElement | null>) {
  const [mounted, setMounted] = useState(open);
  const [shown, setShown] = useState(open);
  useLayoutEffect(() => {
    if (!open) {
      setShown(false);
      return;
    }
    if (!mounted) {
      setMounted(true);
      return;
    }
    // The folded detail is laid out first: the opening starts from it.
    body.current?.getBoundingClientRect();
    setShown(true);
  }, [open, mounted, body]);
  return { mounted, shown };
}

/**
 * A tool: its row, opened into a card (the row as header, the command, the diff or the output). One
 * element for both: the row grows into the card, what is under it sliding down.
 */
function ToolLine(props: { tool: ChatMessageView; expanded: boolean; onToggle: () => void }) {
  const { tool } = props;
  const detail = hasDetail(tool);
  const command = fullCommand(tool);
  const body = useRef<HTMLDivElement>(null);
  const { mounted, shown } = useUnfold(props.expanded && detail, body);
  return (
    <div className={cx("mi-chat-tool", shown && "is-open")}>
      <button
        type="button"
        className="mi-chat-tool-head"
        disabled={!detail}
        title={tool.detail ?? tool.text}
        aria-expanded={detail ? shown : undefined}
        aria-label={shown ? t("Outil : {0}. Masquer le détail", tool.text) : t("Outil : {0}", tool.text)}
        onClick={props.onToggle}
      >
        <ToolHeader tool={tool} expanded={shown} chevron={detail} />
      </button>
      {detail && mounted ? (
        <div className="mi-chat-tool-body" ref={body} inert={!shown}>
          <div className="mi-chat-tool-body-inner">
            {command !== null ? (
              <pre className="mi-chat-tool-command">{tool.toolName === "Bash" ? `$ ${command}` : command}</pre>
            ) : null}
            {tool.diff.length > 0 ? (
              <DiffBlock lines={tool.diff} />
            ) : tool.output ? (
              <OutputBlock text={tool.output} error={tool.outputIsError} />
            ) : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}

/** Chevron, name (`ink`), target (`ink-2`), and at the right the diff's counts, the exit code or « 182 lignes ». */
function ToolHeader(props: { tool: ChatMessageView; expanded: boolean; chevron: boolean }) {
  const { tool } = props;
  return (
    <>
      <span className={cx("mi-chat-tool-chevron", props.expanded && "is-open")} aria-hidden="true">
        {props.chevron ? (
          <svg width="9" height="9" viewBox="0 0 16 16" fill="none">
            <path
              d="M6 3.5 10.5 8 6 12.5"
              stroke="currentColor"
              strokeWidth="2.2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        ) : null}
      </span>
      {tool.toolName ? (
        <>
          <span className="mi-chat-tool-name">{tool.toolName}</span>
          {tool.toolTarget ? <span className="mi-chat-tool-target">{tool.toolTarget}</span> : null}
        </>
      ) : (
        <span className="mi-chat-tool-target">{tool.text}</span>
      )}
      <span className="mi-chat-tool-meta">
        <ToolMeta tool={tool} />
      </span>
    </>
  );
}

function ToolMeta(props: { tool: ChatMessageView }) {
  const { tool } = props;
  if (tool.added > 0 || tool.removed > 0) {
    return (
      <span
        className="mi-chat-diff-counts"
        aria-label={t("{0} lignes ajoutées, {1} supprimées", tool.added, tool.removed)}
      >
        {tool.added > 0 ? <span className="is-added">+{tool.added}</span> : null}
        {tool.removed > 0 ? <span className="is-removed">−{tool.removed}</span> : null}
      </span>
    );
  }
  // A command that succeeded: the green check alone, never « code 0 ». A failure: its code in red.
  if (tool.toolName === "Bash" && !tool.outputIsError && (tool.toolMeta !== null || tool.output !== null)) {
    return (
      <span className="mi-chat-exit is-ok" aria-label={t("Réussie")}>
        ✓
      </span>
    );
  }
  if (tool.toolMeta) {
    if (tool.outputIsError) {
      return <span className="mi-chat-exit is-error">✕ {tool.toolMeta}</span>;
    }
    return <span className="mi-chat-tool-count">{tool.toolMeta}</span>;
  }
  if (tool.outputIsError) {
    return (
      <span className="mi-chat-exit is-error" aria-label={t("Erreur")}>
        !
      </span>
    );
  }
  return null;
}

/** « 31 lignes de plus dans la modification », at the foot of a card: shows them. */
function CardFooter(props: { text: string; onClick: () => void }) {
  return (
    <button type="button" className="mi-chat-card-foot" title={t("Afficher les lignes")} onClick={props.onClick}>
      {props.text}
    </button>
  );
}

const OUTPUT_LINES = 24;

/** What a tool printed, on `sunken`: its first lines, the rest at the foot. In red when it failed. */
function OutputBlock(props: { text: string; error: boolean }) {
  const [all, setAll] = useState(false);
  const lines = props.text.split("\n");
  const more = lines.length - OUTPUT_LINES;
  return (
    <>
      <pre
        className={cx("mi-chat-output", props.error && "is-error")}
        aria-label={props.error ? t("Erreur de l’outil") : t("Sortie de l’outil")}
      >
        {all ? props.text : lines.slice(0, OUTPUT_LINES).join("\n")}
      </pre>
      {!all && more > 0 ? (
        <CardFooter text={tn(more, "{0} ligne de plus", "{0} lignes de plus")} onClick={() => setAll(true)} />
      ) : null}
    </>
  );
}

const DIFF_LINES = 40;

/** An edit: each line with its number, removed in red, added in green, the lines around in grey. */
function DiffBlock(props: { lines: DiffLineView[] }) {
  const [all, setAll] = useState(false);
  const shown = all ? props.lines : props.lines.slice(0, DIFF_LINES);
  const more = props.lines.length - DIFF_LINES;
  return (
    <>
      <div className="mi-chat-diff">
        {shown.map((line, index) => (
          <div key={index} className={cx("mi-chat-diff-line", `is-${line.kind}`)}>
            <span className="mi-chat-diff-number" aria-hidden="true">
              {line.number ?? ""}
            </span>
            <span className="mi-chat-diff-mark">
              {line.kind === "added" ? "+" : line.kind === "removed" ? "−" : ""}
            </span>
            <span className="mi-chat-diff-text">{line.text === "" ? " " : line.text}</span>
          </div>
        ))}
      </div>
      {!all && more > 0 ? (
        <CardFooter
          text={tn(more, "{0} ligne de plus dans la modification", "{0} lignes de plus dans la modification")}
          onClick={() => setAll(true)}
        />
      ) : null}
    </>
  );
}
