// A conversation's messages (the Mac's `ChatThread`): the user's on the right on `fill`, with the
// images they joined as chips above their text; Claude's as plain text; the tools in between as
// quiet mono rows that open into a card (the full command, the diff with its line numbers, the
// output). Stays at the bottom as messages arrive, unless the user scrolled up to read; then a
// round arrow at the bottom brings the end back. Near the top, asks for the previous page and
// keeps what is read in place. While an answer is read, the request it is for stays at the top.
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type RefObject,
} from "react";
import type { ChatMessageView, DiffLineView } from "../types";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { t, tn } from "../i18n";
import { ChatWorkingLine, turnStart } from "./ChatWorkingLine";
import { ChatCopyButton, Marked } from "./ChatFind";
import { FileChip, ImageChip } from "./ChatImages";
import { ChatPinnedPrompt } from "./ChatPinnedPrompt";
import { ContextMenu, type ContextMenuItem, type MenuPlace } from "./ContextMenu";
import { Markdown } from "./markdown";
import type { PromptStep, ScrollRequest } from "./model";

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

/** The user's message, when the row is one. */
function promptOf(item: ThreadItem | undefined): ChatMessageView | null {
  return item?.kind === "message" && item.message.role === "user" ? item.message : null;
}

function holds(item: ThreadItem, messageId: string): boolean {
  return item.kind === "message" ? item.id === messageId : item.tools.some((tool) => tool.id === messageId);
}

/**
 * The rows that start another day, with its words (the core's). The first row only when its day is
 * not today: a conversation of the day has no line.
 */
function daysOf(items: ThreadItem[]): Map<string, string> {
  const days = new Map<string, string>();
  let current: string | null = null;
  for (const item of items) {
    const { at, day } = item.kind === "message" ? item.message : item.tools[0];
    if (day === "") continue;
    const isToday = () => new Date(at).toDateString() === new Date().toDateString();
    if (current === null ? !isToday() : day !== current) days.set(item.id, day);
    current = day;
  }
  return days;
}

/**
 * Claude's answers: the last message of each turn (the one the user's next message follows), the
 * latest only once the turn is over. Those between two tools are not.
 */
function answersOf(items: ThreadItem[], running: boolean): { latest: string | null; all: Set<string> } {
  const all = new Set<string>();
  let latest: string | null = null;
  items.forEach((item, index) => {
    if (item.kind !== "message" || item.message.role === "user") return;
    const isLast = index === items.length - 1;
    if (isLast ? running : promptOf(items[index + 1]) === null) return;
    all.add(item.id);
    if (isLast) latest = item.id;
  });
  return { latest, all };
}

/** The message scrolled to: its run of tools unfolds; its card opens too (« Modifications »). */
interface ThreadTarget {
  messageId: string;
  opensTool: boolean;
}

type OpenMenu = (event: ReactMouseEvent, items: ContextMenuItem[]) => void;

function reducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** A thread just opened stays at its end while it settles (a font, an image that comes late). */
const SETTLE_TIME = 800;
/** Between the top of the view and the request gone back to. */
const PROMPT_MARGIN = 12;
/** The search bar is over the top of the thread: the words found stay clear of it. */
const FIND_MARGIN = 64;

export function ChatThread(props: {
  sessionId: string;
  messages: ChatMessageView[];
  /** Older messages may be left: getting near the top asks for them. */
  canLoadOlder?: boolean;
  onLoadOlder?: () => void;
  /** How many messages are older than those shown, when the core knows. */
  olderCount?: number | null;
  /** « Claude travaille… », under the last message while the session runs. */
  runningLine?: string | null;
  /** « Vue concentrée »: the messages alone, the tools of a turn in one line. */
  focusView?: boolean;
  /** Scroll to this message once it is read (a search's, a change's). */
  scrollRequest?: ScrollRequest | null;
  /** Go to the user's message above or below. */
  promptStep?: PromptStep | null;
  /** The search bar is over the top of the thread: the request is not pinned under it. */
  isFinding?: boolean;
  /** « Alt ↑ », « Alt ↓ »; without them, the request is not kept at the top (an agent's thread). */
  promptShortcuts?: { previous: string; next: string };
}) {
  const { messages, canLoadOlder = false, onLoadOlder, focusView = false, isFinding = false } = props;
  const items = useMemo(() => threadItems(messages), [messages]);
  const days = useMemo(() => daysOf(items), [items]);
  const isRunning = props.runningLine != null;
  const answers = useMemo(() => answersOf(items, isRunning), [items, isRunning]);
  const frame = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const nearBottom = useRef(true);
  /** The user scrolled away from the end: the arrow that brings it back shows. */
  const [awayFromEnd, setAwayFromEnd] = useState(false);
  /** A smooth scroll to the end is under way: the places it goes through are not the user's. */
  const followingToEnd = useRef(false);
  /** When the conversation was shown; null once the user, or a message asked for, moved the thread. */
  const openedAt = useRef<number | null>(null);
  /** A smooth scroll to a message is under way (its timer): no older page meanwhile, it would stop it. */
  const jumping = useRef<number | null>(null);
  /** What keeps its place as older messages come in above, and where it is, until they arrive. */
  const anchor = useRef<{ messageId: string; edge: "top" | "bottom"; at: number } | null>(null);
  const [loadingOlder, setLoadingOlder] = useState(false);
  /** A message asked for, waiting for its page to be read. */
  const pending = useRef<ThreadTarget | null>(null);
  const [target, setTarget] = useState<ThreadTarget | null>(null);
  /** The message scrolled to, tinted a moment. */
  const [highlighted, setHighlighted] = useState<string | null>(null);
  const [pinned, setPinned] = useState<ChatMessageView | null>(null);
  const [menu, setMenu] = useState<({ items: ContextMenuItem[] } & MenuPlace) | null>(null);

  const itemElement = (id: string): HTMLElement | null =>
    scroller.current?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id)}"]`) ?? null;

  const scrollToBottom = useCallback((smooth: boolean) => {
    const box = scroller.current;
    if (!box) return;
    followingToEnd.current = smooth;
    box.scrollTo({ top: box.scrollHeight, behavior: smooth ? "smooth" : "auto" });
  }, []);

  // MARK: Older messages

  /** The anchor's edge, from the top of the view. */
  const anchorPlace = (messageId: string, edge: "top" | "bottom"): number | null => {
    const box = scroller.current;
    const item = items.find((candidate) => holds(candidate, messageId));
    const element = item ? itemElement(item.id) : null;
    if (!box || !element) return null;
    return element.getBoundingClientRect()[edge] - box.getBoundingClientRect().top;
  };

  /**
   * Less than a screen from the top: the previous page, once at a time. A thread left at its end is
   * only there when it is short (its tools folded): it fills as it opens.
   */
  const askForOlder = () => {
    const box = scroller.current;
    if (!box || !canLoadOlder || !onLoadOlder) return;
    if (anchor.current || pending.current || jumping.current !== null) return;
    if (box.scrollTop >= Math.max(160, box.clientHeight)) return;
    // Not a run of tools: at the top, it becomes one with those of the older page.
    const steady = items.find((item) => item.kind === "message");
    const messageId = steady?.id ?? messages[messages.length - 1]?.id;
    const edge = steady ? "top" : "bottom";
    const at = messageId === undefined ? null : anchorPlace(messageId, edge);
    if (messageId === undefined || at === null) return;
    anchor.current = { messageId, edge, at };
    setLoadingOlder(true);
    onLoadOlder();
  };

  // MARK: The request the answer is for

  /** The first row in view, by its place in `items`. */
  const firstInView = (): number => {
    const box = scroller.current;
    const rows = box?.querySelectorAll<HTMLElement>("[data-item]");
    if (!box || !rows) return 0;
    const top = box.getBoundingClientRect().top + 1;
    let low = 0;
    let high = rows.length - 1;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (rows[middle].getBoundingClientRect().bottom > top) high = middle;
      else low = middle + 1;
    }
    return low;
  };

  const updatePinned = () => {
    const first = firstInView();
    let found: ChatMessageView | null = null;
    if (promptOf(items[first]) === null) {
      for (let index = first - 1; index >= 0 && found === null; index -= 1) found = promptOf(items[index]);
    }
    setPinned((current) => (current?.id === found?.id ? current : found));
  };
  const latestUpdatePinned = useRef(updatePinned);
  latestUpdatePinned.current = updatePinned;
  /** Once per frame at most, however many scroll events. */
  const pinnedFrame = useRef<number | null>(null);
  const schedulePinned = useCallback(() => {
    if (pinnedFrame.current !== null) return;
    pinnedFrame.current = window.requestAnimationFrame(() => {
      pinnedFrame.current = null;
      latestUpdatePinned.current();
    });
  }, []);
  useEffect(
    () => () => {
      if (pinnedFrame.current !== null) window.cancelAnimationFrame(pinnedFrame.current);
      pinnedFrame.current = null;
    },
    [],
  );

  // MARK: Going to a message

  const latestAskForOlder = useRef(askForOlder);
  latestAskForOlder.current = askForOlder;
  const endJump = useCallback(() => {
    if (jumping.current === null) return;
    window.clearTimeout(jumping.current);
    jumping.current = null;
    latestAskForOlder.current();
  }, []);
  useEffect(
    () => () => {
      if (jumping.current !== null) window.clearTimeout(jumping.current);
      jumping.current = null;
    },
    [],
  );

  /** Smooth when it is near; from far up, at once. */
  const scrollTo = (top: number) => {
    const box = scroller.current;
    if (!box) return;
    const to = Math.min(Math.max(0, top), box.scrollHeight - box.clientHeight);
    followingToEnd.current = false;
    openedAt.current = null;
    const smooth = !reducedMotion() && Math.abs(to - box.scrollTop) <= 4 * box.clientHeight;
    if (jumping.current !== null) window.clearTimeout(jumping.current);
    // `scrollend` tells its end where the web view knows it.
    jumping.current = window.setTimeout(endJump, smooth ? 800 : 0);
    box.scrollTo({ top: to, behavior: smooth ? "smooth" : "auto" });
  };

  /**
   * The user's message above or below what is in view, at the top; past the last one, the end;
   * before the first one read, the top, where the older messages load.
   */
  const goToPrompt = (delta: number) => {
    const box = scroller.current;
    if (!box) return;
    let at = firstInView() + (delta < 0 ? -1 : 1);
    while (at >= 0 && at < items.length && promptOf(items[at]) === null) at += delta < 0 ? -1 : 1;
    const element = items[at] ? itemElement(items[at].id) : null;
    if (!element) {
      if (delta > 0) toEnd();
      else scrollTo(0);
      return;
    }
    scrollTo(box.scrollTop + element.getBoundingClientRect().top - box.getBoundingClientRect().top - PROMPT_MARGIN);
  };

  // MARK: As the thread changes

  // A new conversation starts at its bottom, and fades in rising a little (the thread stays in
  // the page from one conversation to another: a CSS animation would only play the first time).
  useLayoutEffect(() => {
    anchor.current = null;
    pending.current = null;
    setLoadingOlder(false);
    setTarget(null);
    setHighlighted(null);
    setMenu(null);
    nearBottom.current = true;
    openedAt.current = performance.now();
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

  // A message asked for (a search, « Modifications »): gone to once it is read. The requests made
  // before this thread was on screen are not for it.
  const { scrollRequest = null, promptStep = null } = props;
  const handledScroll = useRef(scrollRequest?.serial);
  useLayoutEffect(() => {
    if (scrollRequest && handledScroll.current !== scrollRequest.serial) {
      handledScroll.current = scrollRequest.serial;
      pending.current = { messageId: scrollRequest.messageId, opensTool: scrollRequest.opensTool };
    }
    const asked = pending.current;
    if (!asked || !items.some((item) => holds(item, asked.messageId))) return;
    pending.current = null;
    anchor.current = null;
    setLoadingOlder(false);
    // Its run of tools unfolds first: the scroll follows (below).
    setTarget(asked);
  }, [scrollRequest, items]);

  useLayoutEffect(() => {
    const box = scroller.current;
    if (!target || !box) return undefined;
    const element = box.querySelector<HTMLElement>(`[data-message="${CSS.escape(target.messageId)}"]`);
    if (!element) return undefined;
    const view = box.getBoundingClientRect();
    const words = isFinding ? element.querySelector("mark") : null;
    const rect = (words ?? element).getBoundingClientRect();
    // In the middle of the view; a card that opens, or what is taller than the view, from its top.
    const above =
      target.opensTool || rect.height > view.height - 2 * FIND_MARGIN ? FIND_MARGIN : (view.height - rect.height) / 2;
    scrollTo(box.scrollTop + rect.top - view.top - above);
    setHighlighted(target.messageId);
    const timer = window.setTimeout(() => setHighlighted(null), 2000);
    return () => window.clearTimeout(timer);
    // Once per message asked for.
  }, [target]);

  const handledStep = useRef(promptStep?.serial);
  useLayoutEffect(() => {
    if (!promptStep || handledStep.current === promptStep.serial) return;
    handledStep.current = promptStep.serial;
    goToPrompt(promptStep.delta);
    // Once per step asked for.
  }, [promptStep]);

  // The older page arrived: what was read stays where it was; a thread left at its end (a short one,
  // filled as it opens) keeps its end in view.
  const firstId = messages[0]?.id;
  useLayoutEffect(() => {
    const kept = anchor.current;
    if (!kept) return;
    anchor.current = null;
    setLoadingOlder(false);
    if (nearBottom.current) {
      scrollToBottom(false);
      return;
    }
    const at = anchorPlace(kept.messageId, kept.edge);
    if (at !== null && scroller.current) scroller.current.scrollTop += at - kept.at;
    // Only when the first message changes: an older page came.
  }, [firstId, scrollToBottom]);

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
      if (openedAt.current !== null && performance.now() - openedAt.current < SETTLE_TIME) scrollToBottom(false);
      const atEnd = box.scrollTop + box.clientHeight >= box.scrollHeight - 48;
      nearBottom.current = atEnd || followingToEnd.current;
      setAwayFromEnd(!nearBottom.current);
      schedulePinned();
    });
    observer.observe(column);
    observer.observe(box);
    return () => observer.disconnect();
  }, [schedulePinned, scrollToBottom]);

  useEffect(() => {
    if (!canLoadOlder) {
      anchor.current = null;
      setLoadingOlder(false);
    }
  }, [canLoadOlder]);

  // « Vue concentrée » on or off: the end stays in view for who was there.
  const wasFocused = useRef(focusView);
  useLayoutEffect(() => {
    if (wasFocused.current === focusView) return;
    wasFocused.current = focusView;
    if (nearBottom.current) scrollToBottom(false);
  }, [focusView, scrollToBottom]);

  // A thread of less than two screens (a page of tools folded into one row) has nothing to scroll to
  // ask for the rest: the pages come until it is filled.
  useEffect(() => {
    const box = scroller.current;
    if (box && box.clientHeight > 0 && box.scrollHeight < 2 * box.clientHeight) askForOlder();
    schedulePinned();
    // As the messages read and the way they show change.
  }, [items, canLoadOlder, focusView]);

  const onScroll = () => {
    const box = scroller.current;
    if (!box) return;
    const atEnd = box.scrollTop + box.clientHeight >= box.scrollHeight - 48;
    if (atEnd) followingToEnd.current = false;
    nearBottom.current = atEnd || followingToEnd.current;
    setAwayFromEnd(!nearBottom.current);
    schedulePinned();
    const kept = anchor.current;
    if (kept) {
      // Scrolled on while the page is read: the place to keep is the latest one.
      const at = anchorPlace(kept.messageId, kept.edge);
      if (at !== null) kept.at = at;
    } else {
      askForOlder();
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
    openedAt.current = null;
    endJump();
  };

  const openMenu = useCallback<OpenMenu>((event, menuItems) => {
    // A text selected, a link: the web view's own menu copies them.
    const selection = window.getSelection();
    if (menuItems.length === 0 || (selection && !selection.isCollapsed)) return;
    if (event.target instanceof Element && event.target.closest("a")) return;
    event.preventDefault();
    setMenu({ items: menuItems, x: event.clientX, y: event.clientY });
  }, []);
  const closeMenu = useCallback(() => setMenu(null), []);

  return (
    <div className="mi-chat-thread-frame" ref={frame}>
      <div
        className="mi-chat-thread"
        ref={scroller}
        onScroll={onScroll}
        onScrollEnd={endJump}
        onWheel={takeOver}
        onTouchStart={takeOver}
        onKeyDown={takeOver}
        onMouseDown={(event) => {
          openedAt.current = null;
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
          {items.map((item) => {
            const day = days.get(item.id);
            // One box per row, the day's line with the message that starts the day: a row scrolled
            // to comes with it.
            return (
              <div key={item.id} data-item={item.id} className="mi-chat-item">
                {day !== undefined ? (
                  <div className="mi-chat-older mi-chat-day" role="heading" aria-level={3}>
                    {day}
                  </div>
                ) : null}
                {item.kind === "tools" ? (
                  <ToolRun
                    tools={item.tools}
                    focusView={focusView}
                    target={target && holds(item, target.messageId) ? target : null}
                    highlighted={highlighted !== null && holds(item, highlighted) ? highlighted : null}
                    onMenu={openMenu}
                  />
                ) : item.message.role === "user" ? (
                  <UserMessage message={item.message} highlighted={highlighted === item.id} />
                ) : (
                  <AssistantMessage
                    message={item.message}
                    highlighted={highlighted === item.id}
                    foot={answers.latest === item.id ? "shown" : answers.all.has(item.id) ? "hover" : "none"}
                    onMenu={openMenu}
                  />
                )}
              </div>
            );
          })}
          {props.runningLine ? <ChatWorkingLine text={props.runningLine} since={turnStart(messages)} /> : null}
        </div>
      </div>
      {pinned && !isFinding && props.promptShortcuts ? (
        <div className="mi-chat-pinned-slot">
          <ChatPinnedPrompt message={pinned} shortcuts={props.promptShortcuts} onStep={goToPrompt} />
        </div>
      ) : null}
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
      {menu ? <ContextMenu x={menu.x} y={menu.y} items={menu.items} onClose={closeMenu} /> : null}
    </div>
  );
}

/** « 17:52 », when a message was written; its day in the help. */
function MessageTime(props: { message: ChatMessageView }) {
  const { time, day } = props.message;
  if (time === "") return null;
  return (
    <span className="mi-chat-time" title={`${day}, ${time}`}>
      {time}
    </span>
  );
}

/**
 * A message of the user, on the right on `fill`: the images and the files joined to it as chips
 * above its text (an image alone has no text). Its time and « Copier » at its left while the pointer is on
 * the row.
 */
const UserMessage = memo(function UserMessage(props: { message: ChatMessageView; highlighted: boolean }) {
  const { message } = props;
  const images = message.images ?? [];
  const files = message.files ?? [];
  const label = message.text !== "" ? t("Demande : {0}", message.text) : t("Demande");
  return (
    <div className={cx("mi-chat-user", props.highlighted && "is-highlighted")} data-message={message.id}>
      <div className="mi-chat-user-aside">
        <MessageTime message={message} />
        {message.text !== "" ? <ChatCopyButton label={t("Copier le message")} text={message.text} /> : null}
      </div>
      {images.length === 0 && files.length === 0 ? (
        <div className="mi-chat-bubble" aria-label={label}>
          <Markdown text={message.text} />
        </div>
      ) : (
        <div className="mi-chat-bubble mi-chat-bubble--images" aria-label={label}>
          <div className="mi-chat-bubble-images">
            {images.map((image, index) => (
              <ImageChip key={`${image.path}-${index}`} image={image} />
            ))}
            {files.map((file, index) => (
              <FileChip key={`${file.path}-${index}`} file={file} />
            ))}
          </div>
          {message.text !== "" ? <Markdown text={message.text} /> : null}
        </div>
      )}
    </div>
  );
});

/**
 * Claude's message: plain text, the width of the thread. The one that ends a turn has a foot
 * (« Copier », its time): the latest one's shows, the others' when the pointer is on them. The
 * others have « Copier » in their menu.
 */
const AssistantMessage = memo(function AssistantMessage(props: {
  message: ChatMessageView;
  highlighted: boolean;
  foot: "none" | "hover" | "shown";
  onMenu: OpenMenu;
}) {
  const { message, foot } = props;
  return (
    <div
      className={cx("mi-chat-assistant", props.highlighted && "is-highlighted")}
      data-message={message.id}
      onContextMenu={(event) =>
        props.onMenu(event, [{ label: t("Copier le message"), run: () => navigator.clipboard.writeText(message.text) }])
      }
    >
      <Markdown text={message.text} />
      {foot !== "none" ? (
        // Its room is kept: showing it moves nothing.
        <div className={cx("mi-chat-foot", foot === "shown" && "is-shown")}>
          <ChatCopyButton label={t("Copier la réponse")} text={message.text} />
          <MessageTime message={message} />
        </div>
      ) : null}
    </div>
  );
});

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

/**
 * Tools used in a row: one quiet row each, opened into a card on click; « + N actions » for a long
 * run; with « Vue concentrée », one line for the run, its rows on a click.
 */
const ToolRun = memo(function ToolRun(props: {
  tools: ChatMessageView[];
  focusView: boolean;
  /** A message of the run scrolled to: the run unfolds, the card opens for a change. */
  target: ThreadTarget | null;
  highlighted: string | null;
  onMenu: OpenMenu;
}) {
  const { tools, focusView, target } = props;
  const [unfolded, setUnfolded] = useState(false);
  /** Unfolded for a message scrolled to: at once, its place is measured there and then. */
  const [atOnce, setAtOnce] = useState(false);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  // Followed while drawing, not after: the rows are in the page when the thread scrolls to one.
  const [seenTarget, setSeenTarget] = useState<ThreadTarget | null>(null);
  const [seenFocus, setSeenFocus] = useState(focusView);
  if (seenFocus !== focusView) {
    setSeenFocus(focusView);
    setUnfolded(false);
  }
  if (target !== seenTarget) {
    setSeenTarget(target);
    if (target) {
      setUnfolded(true);
      setAtOnce(true);
      if (target.opensTool) setExpanded((current) => new Set(current).add(target.messageId));
    }
  }
  const foldable = tools.length > FOLD_ABOVE;
  const folded = !unfolded && foldable;
  // The earlier tools, once unfolded, grow in above the last ones (which keep their place in the list).
  const earlier = focusView ? tools : foldable ? tools.slice(0, -SHOWN_WHEN_FOLDED) : [];
  const last = focusView ? [] : foldable ? tools.slice(-SHOWN_WHEN_FOLDED) : tools;
  const hidden = tools.length - SHOWN_WHEN_FOLDED;
  const toggle = useCallback((id: string) => {
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);
  const line = (tool: ChatMessageView) => (
    <ToolLine
      key={tool.id}
      tool={tool}
      expanded={expanded.has(tool.id)}
      highlighted={props.highlighted === tool.id}
      onToggle={toggle}
      onMenu={props.onMenu}
    />
  );

  return (
    <div className="mi-chat-tools">
      {focusView ? (
        <ToolSummary
          tools={tools}
          open={unfolded}
          onClick={() => {
            setAtOnce(false);
            setUnfolded(!unfolded);
          }}
        />
      ) : folded ? (
        <button
          type="button"
          className="mi-chat-folded"
          title={t("Afficher toutes les actions")}
          aria-label={t("Afficher toutes les actions")}
          onClick={() => {
            setAtOnce(false);
            setUnfolded(true);
          }}
        >
          <span className="mi-chat-tool-chevron" aria-hidden="true">
            ⋯
          </span>
          {tn(hidden, "+ {0} action", "+ {0} actions")}
        </button>
      ) : null}
      {earlier.length > 0 && unfolded ? (
        <div className={cx("mi-chat-tools-earlier", atOnce && "is-at-once")}>
          <div className="mi-chat-tools-earlier-inner">{earlier.map(line)}</div>
        </div>
      ) : null}
      {last.map(line)}
    </div>
  );
});

/** « Vue concentrée »: a run of tools in a line, « 12 actions · 3 fichiers modifiés +42 −9 ». */
function ToolSummary(props: { tools: ChatMessageView[]; open: boolean; onClick: () => void }) {
  const { tools } = props;
  const added = tools.reduce((sum, tool) => sum + tool.added, 0);
  const removed = tools.reduce((sum, tool) => sum + tool.removed, 0);
  const failures = tools.filter((tool) => tool.outputIsError).length;
  const files = new Set(tools.filter((tool) => tool.diff.length > 0 && tool.detail).map((tool) => tool.detail)).size;
  const actions = tn(tools.length, "{0} action", "{0} actions");
  return (
    <button type="button" className="mi-chat-folded" aria-expanded={props.open} onClick={props.onClick}>
      <Chevron open={props.open} />
      {files > 0 ? `${actions} · ${tn(files, "{0} fichier modifié", "{0} fichiers modifiés")}` : actions}
      {added > 0 || removed > 0 ? <DiffCounts added={added} removed={removed} /> : null}
      {failures > 0 ? <span className="mi-chat-exit is-error">{tn(failures, "{0} échec", "{0} échecs")}</span> : null}
    </button>
  );
}

/** The whole command or path, when the row cuts it. */
function fullCommand(tool: ChatMessageView): string | null {
  const detail = tool.detail;
  if (!detail) return null;
  // The row says what the command does: the command itself is in the card.
  if (tool.toolDescription !== null) return detail;
  if (detail === tool.text || detail === tool.toolTarget) return null;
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
const ToolLine = memo(function ToolLine(props: {
  tool: ChatMessageView;
  expanded: boolean;
  highlighted: boolean;
  onToggle: (id: string) => void;
  onMenu: OpenMenu;
}) {
  const { tool } = props;
  const detail = hasDetail(tool);
  const command = fullCommand(tool);
  const body = useRef<HTMLDivElement>(null);
  const { mounted, shown } = useUnfold(props.expanded && detail, body);
  return (
    <div
      className={cx("mi-chat-tool", shown && "is-open", props.highlighted && "is-highlighted")}
      data-message={tool.id}
      onContextMenu={(event) => {
        const menu: ContextMenuItem[] = [];
        const { detail: whole, output } = tool;
        if (whole)
          menu.push({
            label: tool.toolName === "Bash" ? t("Copier la commande") : t("Copier"),
            run: () => navigator.clipboard.writeText(whole),
          });
        if (output) menu.push({ label: t("Copier la sortie"), run: () => navigator.clipboard.writeText(output) });
        props.onMenu(event, menu);
      }}
    >
      <button
        type="button"
        className="mi-chat-tool-head"
        disabled={!detail}
        title={tool.detail ?? tool.text}
        aria-expanded={detail ? shown : undefined}
        aria-label={shown ? t("Outil : {0}. Masquer le détail", tool.text) : t("Outil : {0}", tool.text)}
        onClick={() => props.onToggle(tool.id)}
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
});

/** Turns as what it opens opens. */
function Chevron(props: { open: boolean; hidden?: boolean }) {
  return (
    <span className={cx("mi-chat-tool-chevron", props.open && "is-open")} aria-hidden="true">
      {props.hidden ? null : (
        <svg width="9" height="9" viewBox="0 0 16 16" fill="none">
          <path
            d="M6 3.5 10.5 8 6 12.5"
            stroke="currentColor"
            strokeWidth="2.2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      )}
    </span>
  );
}

/** Chevron, name (`ink`), target or what the command does (`ink-2`), and at the right the diff's counts, the exit code or « 182 lignes ». */
function ToolHeader(props: { tool: ChatMessageView; expanded: boolean; chevron: boolean }) {
  const { tool } = props;
  return (
    <>
      <Chevron open={props.expanded} hidden={!props.chevron} />
      {tool.toolName ? (
        <>
          <span className="mi-chat-tool-name">{tool.toolName}</span>
          {tool.toolDescription !== null ? (
            <span className="mi-chat-tool-description">
              <Marked text={tool.toolDescription} />
            </span>
          ) : tool.toolTarget ? (
            <span className="mi-chat-tool-target">
              <Marked text={tool.toolTarget} />
            </span>
          ) : null}
        </>
      ) : (
        <span className="mi-chat-tool-target">
          <Marked text={tool.text} />
        </span>
      )}
      <span className="mi-chat-tool-meta">
        <ToolMeta tool={tool} />
      </span>
    </>
  );
}

/** « +42 −9 »: the lines an edit adds and removes. */
function DiffCounts(props: { added: number; removed: number }) {
  return (
    <span
      className="mi-chat-diff-counts"
      aria-label={t("{0} lignes ajoutées, {1} supprimées", props.added, props.removed)}
    >
      {props.added > 0 ? <span className="is-added">+{props.added}</span> : null}
      {props.removed > 0 ? <span className="is-removed">−{props.removed}</span> : null}
    </span>
  );
}

function ToolMeta(props: { tool: ChatMessageView }) {
  const { tool } = props;
  if (tool.added > 0 || tool.removed > 0) {
    return <DiffCounts added={tool.added} removed={tool.removed} />;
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
