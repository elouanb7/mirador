// « Rechercher dans la conversation » (Ctrl F, the Mac's `ChatFind`): the bar over the thread, the
// words marked in the messages, and the small buttons the chat's reading tools share. The core
// looks through the whole transcript; the thread reads the pages up to a match as it is shown.
import { createContext, Fragment, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import type { ConversationHit } from "../types";
import { cx } from "../components/cx";
import { t } from "../i18n";

/** What is searched and where it stands. */
export interface ChatFind {
  query: string;
  /** The messages holding the words, oldest first. */
  hits: ConversationHit[];
  /** The match shown (its message). */
  current: string | null;
  /** The words `hits` are of (a search under way keeps the last ones). */
  searched: string;
  /** Bumped by Ctrl F with the bar already open: its field takes the keyboard again. */
  focusRequest: number;
}

export function newFind(): ChatFind {
  return { query: "", hits: [], current: null, searched: "", focusRequest: 0 };
}

/** The match `delta` further down (negative: up), around the ends; the latest when none is shown. */
export function findStep(find: ChatFind, delta: number): ConversationHit | null {
  const count = find.hits.length;
  if (count === 0) return null;
  const index = find.hits.findIndex((hit) => hit.messageId === find.current);
  if (index < 0) return find.hits[count - 1];
  return find.hits[(((index + delta) % count) + count) % count];
}

/** The results of a search: the match shown stays when it is still one, else the latest. */
export function withHits(find: ChatFind, hits: ConversationHit[], words: string): ChatFind {
  const kept = hits.some((hit) => hit.messageId === find.current);
  return { ...find, hits, searched: words, current: kept ? find.current : (hits.at(-1)?.messageId ?? null) };
}

/**
 * The search bar, over the top right of the thread: the field, « 3 sur 12 », the arrows, ✕. ↩ goes
 * up, to the older match (the search starts at the latest); ⇧↩ goes down.
 */
export function ChatFindBar(props: {
  find: ChatFind;
  onQuery: (query: string) => void;
  onStep: (delta: number) => void;
  onClose: () => void;
}) {
  const { find } = props;
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    field.current?.focus();
    field.current?.select();
  }, [find.focusRequest]);
  const words = find.query.trim();
  const place = find.hits.findIndex((hit) => hit.messageId === find.current) + 1;
  const count =
    words === "" || find.searched !== words
      ? ""
      : find.hits.length === 0
        ? t("Aucun résultat")
        : t("{0} sur {1}", place, find.hits.length);
  const label = t("Rechercher dans la conversation");
  return (
    <div className="mi-chat-find" role="search" aria-label={label}>
      <SearchIcon />
      <input
        ref={field}
        type="text"
        value={find.query}
        placeholder={label}
        aria-label={label}
        spellCheck={false}
        onChange={(event) => props.onQuery(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
          event.preventDefault();
          props.onStep(event.shiftKey ? 1 : -1);
        }}
      />
      <span className="mi-chat-find-count" aria-live="polite">
        {count}
      </span>
      <ChatIconButton
        label={t("Résultat précédent, plus ancien (↩)")}
        disabled={find.hits.length === 0}
        onClick={() => props.onStep(-1)}
      >
        <ChevronIcon up />
      </ChatIconButton>
      <ChatIconButton
        label={t("Résultat suivant, plus récent (⇧↩)")}
        disabled={find.hits.length === 0}
        onClick={() => props.onStep(1)}
      >
        <ChevronIcon />
      </ChatIconButton>
      <ChatIconButton label={t("Fermer la recherche (Échap)")} onClick={props.onClose}>
        <CloseIcon />
      </ChatIconButton>
    </div>
  );
}

// MARK: - The words in the messages

/** The words searched, for the messages drawn under it; empty without a search. */
export const FindWords = createContext("");

/** Without its accents, in lower case. */
function folded(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** `text`, the words searched in `<mark>`, whatever their case and accents. */
export function markWords(text: string, words: string): ReactNode {
  const needle = [...words.trim()].map(folded).join("");
  // Most texts do not hold the words: told at once, without going through their characters.
  if (needle === "" || !folded(text).includes(needle)) return text;
  // The folded text, and for each of its units the place of the character it comes from.
  let hay = "";
  const from: number[] = [];
  let at = 0;
  for (const character of text) {
    const plain = folded(character);
    hay += plain;
    for (let unit = 0; unit < plain.length; unit += 1) from.push(at);
    at += character.length;
  }
  from.push(at);
  const nodes: ReactNode[] = [];
  let done = 0;
  for (let found = hay.indexOf(needle); found >= 0; found = hay.indexOf(needle, found + needle.length)) {
    const [start, end] = [from[found], from[found + needle.length]];
    if (end <= done) continue;
    if (start > done) nodes.push(text.slice(done, start));
    nodes.push(<mark className="mi-chat-mark">{text.slice(Math.max(start, done), end)}</mark>);
    done = end;
  }
  if (nodes.length === 0) return text;
  if (done < text.length) nodes.push(text.slice(done));
  return nodes.map((node, index) => <Fragment key={index}>{node}</Fragment>);
}

/** A text of the thread, with the words searched marked. */
export function Marked(props: { text: string }) {
  return <>{markWords(props.text, useContext(FindWords))}</>;
}

// MARK: - Buttons

/** A small button with only a symbol: the chat's header, the search, the pinned request, a message's actions. */
export function ChatIconButton(props: {
  label: string;
  onClick: () => void;
  children: ReactNode;
  on?: boolean;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <button
      type="button"
      className={cx("mi-chat-icon-btn", props.on && "is-on", props.className)}
      title={props.label}
      aria-label={props.label}
      aria-pressed={props.on}
      disabled={props.disabled}
      onClick={props.onClick}
    >
      {props.children}
    </button>
  );
}

/** Copies a text and says so: the symbol turns into a check for a moment. */
export function ChatCopyButton(props: { label: string; text: string; className?: string }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return undefined;
    const timer = window.setTimeout(() => setCopied(false), 1400);
    return () => window.clearTimeout(timer);
  }, [copied]);
  return (
    <ChatIconButton
      label={copied ? t("Copié") : props.label}
      className={props.className}
      onClick={() => {
        navigator.clipboard.writeText(props.text).then(
          () => setCopied(true),
          () => undefined,
        );
      }}
    >
      <Icon>{copied ? <path d="M3.5 8.5 6.5 11.5 12.5 4.5" /> : <path d="M6 5.5h7v8H6Z M3.5 10.5v-8h7" />}</Icon>
    </ChatIconButton>
  );
}

function Icon(props: { children: ReactNode; size?: number }) {
  return (
    <svg
      width={props.size ?? 13}
      height={props.size ?? 13}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {props.children}
    </svg>
  );
}

export function SearchIcon() {
  return (
    <Icon>
      <path d="M11 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0Z M10 10l3.5 3.5" />
    </Icon>
  );
}

/** Lines of text: « Vue concentrée ». */
export function FocusIcon() {
  return (
    <Icon>
      <path d="M2.5 3.5h11M2.5 6.5h7M2.5 9.5h11M2.5 12.5h7" />
    </Icon>
  );
}

export function ChevronIcon(props: { up?: boolean }) {
  return (
    <Icon size={12}>
      <path d={props.up ? "M3.5 10 8 5.5l4.5 4.5" : "M3.5 6 8 10.5 12.5 6"} />
    </Icon>
  );
}

export function CloseIcon() {
  return (
    <Icon size={12}>
      <path d="M3.5 3.5l9 9M12.5 3.5l-9 9" />
    </Icon>
  );
}
