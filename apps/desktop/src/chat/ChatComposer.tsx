// The composer (the Mac's `ChatComposerCard`, mockup `chat_composer`): the chips of the files
// going with the message, the field, then the toolbar (paperclip, `@`, `/`, the model, the
// effort, the send button). The lists open above it, over the thread. ↩ sends, ⇧↩ adds a line,
// Échap closes the open list, then the chat. Files dropped on it, pasted or picked are joined
// (a pasted screenshot too: « image.png 1462×682 », shown large at a click); pasted text stays
// text. The word under the caret (`@…`, `/…`) is the core's reading (`composer_token`).
// « Réponse proposée » : while the field is empty, the reply the core proposes shows in italics,
// and Tab writes it in the field (to edit, then send by hand).
// « Dictée » : the microphone after `/` (or Ctrl+Maj+D) writes what was said at the caret; the field
// waits while it records, ↩ or Échap stop the recording, and nothing is sent (ChatDictation).
import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "../api";
import type { ComposerInfoView, ComposerToken } from "../types";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { MenuButton } from "../components/Menu";
import { DictationButton, DictationStatus, type DictationControl } from "./ChatDictation";
import { ImageChip } from "./ChatImages";
import { KeyCap } from "../components/Tower";
import { t } from "../i18n";
import type { ChatAttachment, ChatPopup, PopupKind } from "./model";
import type { ProjectPick } from "./useProjectSuggestion";

export interface ComposerTools {
  info: ComposerInfoView | null;
  attachments: ChatAttachment[];
  popup: ChatPopup | null;
  /** `@`, `/` and joined files are possible (a project is known). */
  canAttach: boolean;
}

/** What the composer's tools do (all after a key or a click). */
export interface ComposerActions {
  /** The word under the caret changed (`fromEdit`: by typing, not by moving the caret). */
  token: (token: ComposerToken | null, fromEdit: boolean) => void;
  openPopup: (kind: PopupKind) => void;
  closePopup: () => void;
  /** ↑ (−1) or ↓ (+1) in the open list. */
  movePopup: (delta: number) => void;
  /** ↩, Tab or a click on a row (null: the selected one). */
  choose: (index: number | null) => void;
  /** Pasted or picked: the web view gives their bytes only. */
  attachFiles: (files: File[]) => void;
  /** Dropped: the system gives their paths. */
  attachPaths: (paths: string[]) => void;
  removeAttachment: (id: string) => void;
}

const LINE_HEIGHT = 20;
const MIN_LINES = 2;
const MAX_LINES = 8;

export function ChatComposerCard(props: {
  text: string;
  onText: (text: string) => void;
  placeholder: string;
  /** « Réponse proposée » : shown while the field is empty; Tab writes it. */
  suggestion?: string | null;
  focusRequest: number;
  editable: boolean;
  tools: ComposerTools;
  actions: ComposerActions;
  onSubmit: () => void;
  onEscape: () => void;
  send: ReactNode;
  /** « Dictée » : the microphone in the toolbar; absent where nothing can be dictated. */
  dictation?: DictationControl | null;
}) {
  const { tools, actions } = props;
  const dictation = props.dictation ?? null;
  /** The dictation holds the field until its text is in. */
  const dictating = dictation?.holdsField ?? false;
  const field = useRef<HTMLTextAreaElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const picker = useRef<HTMLInputElement>(null);
  const [focused, setFocused] = useState(false);
  const [dropTarget, setDropTarget] = useState(false);
  const tokenSerial = useRef(0);
  const popupOpen = tools.popup !== null;
  const suggestionId = useId();
  const suggestion = props.editable && !dictating && props.text === "" ? (props.suggestion ?? null) : null;

  // The chat asks for the focus (opened, a conversation chosen, a row chosen in a list).
  useEffect(() => {
    const element = field.current;
    if (!element) return;
    element.focus();
    const end = element.value.length;
    element.setSelectionRange(end, end);
  }, [props.focusRequest]);

  // A dictated text is in: the caret after it.
  const caretSerial = dictation?.caret?.serial ?? null;
  useLayoutEffect(() => {
    const element = field.current;
    const at = dictation?.caret?.at;
    if (!element || at === undefined || caretSerial === null) return;
    element.focus();
    element.setSelectionRange(at, at);
    // Once per text written.
  }, [caretSerial]);

  /** The microphone or the shortcut: the dictation starts with the field's selection, or stops. */
  const toggleDictation = () => {
    const element = field.current;
    const end = element?.value.length ?? props.text.length;
    dictation?.toggle(element?.selectionStart ?? end, element?.selectionEnd ?? end);
  };
  const dictationKeys = useRef({ dictation, toggle: toggleDictation, editable: props.editable });
  dictationKeys.current = { dictation, toggle: toggleDictation, editable: props.editable };
  const hasDictation = dictation !== null;
  // Ctrl+Maj+D wherever the focus is in the chat.
  useEffect(() => {
    if (!hasDictation) return undefined;
    const onKey = (event: globalThis.KeyboardEvent) => {
      const keys = dictationKeys.current;
      if (!keys.dictation || event.defaultPrevented || event.isComposing || !keys.dictation.isShortcut(event)) return;
      event.preventDefault();
      if (keys.editable) keys.toggle();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [hasDictation]);

  // Two to eight lines high, then the text scrolls.
  useLayoutEffect(() => {
    const element = field.current;
    if (!element) return;
    element.style.height = "auto";
    const height = Math.min(Math.max(element.scrollHeight, LINE_HEIGHT * MIN_LINES), LINE_HEIGHT * MAX_LINES);
    element.style.height = `${height}px`;
  }, [props.text]);

  // Files dropped on the card: the system gives their paths (the web view's own drop does not).
  const canAttach = tools.canAttach && props.editable;
  const attachPaths = useRef(actions.attachPaths);
  attachPaths.current = actions.attachPaths;
  useEffect(() => {
    if (!canAttach) {
      setDropTarget(false);
      return undefined;
    }
    let stop: (() => void) | null = null;
    let alive = true;
    const inside = (position: { x: number; y: number }) => {
      const rect = card.current?.getBoundingClientRect();
      if (!rect) return false;
      const x = position.x / window.devicePixelRatio;
      const y = position.y / window.devicePixelRatio;
      return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
    };
    try {
      void getCurrentWebview()
        .onDragDropEvent((event) => {
          const payload = event.payload;
          if (payload.type === "leave") {
            setDropTarget(false);
          } else if (payload.type === "drop") {
            setDropTarget(false);
            if (inside(payload.position) && payload.paths.length > 0) attachPaths.current(payload.paths);
          } else {
            setDropTarget(inside(payload.position));
          }
        })
        .then((unlisten) => {
          if (alive) stop = unlisten;
          else unlisten();
        })
        .catch(() => undefined);
    } catch {
      // Outside Tauri (the design preview): no drop.
    }
    return () => {
      alive = false;
      stop?.();
    };
  }, [canAttach]);

  /** The `@…` or `/…` word under the caret, as the core reads it; only the latest answer counts. */
  const reportToken = (fromEdit: boolean) => {
    const element = field.current;
    if (!element) return;
    tokenSerial.current += 1;
    const serial = tokenSerial.current;
    if (element.selectionStart !== element.selectionEnd) {
      actions.token(null, fromEdit);
      return;
    }
    api
      .composerToken(element.value, element.selectionStart)
      .catch(() => null)
      .then((token) => {
        if (serial === tokenSerial.current) actions.token(token, fromEdit);
      });
  };

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    // An input method's ↩ only confirms its text; its Échap is its own.
    if (event.nativeEvent.isComposing) return;
    if (dictation && dictating) {
      // ↩ and Échap stop the recording; the rest waits for the text.
      if (event.key === "Enter" || event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        dictation.interrupt();
      }
      return;
    }
    // Ctrl+Z just after « Relecture par Haiku » : back to the raw text.
    if (
      dictation &&
      (event.ctrlKey || event.metaKey) &&
      !event.shiftKey &&
      event.key.toLowerCase() === "z" &&
      dictation.undoReview()
    ) {
      event.preventDefault();
      return;
    }
    switch (event.key) {
      case "Enter":
        if (event.shiftKey) return;
        event.preventDefault();
        if (event.altKey) {
          event.currentTarget.setRangeText(
            "\n",
            event.currentTarget.selectionStart,
            event.currentTarget.selectionEnd,
            "end",
          );
          props.onText(event.currentTarget.value);
          return;
        }
        if (popupOpen) actions.choose(null);
        else props.onSubmit();
        return;
      case "Tab":
        if (popupOpen) {
          event.preventDefault();
          actions.choose(null);
        } else if (suggestion && !event.shiftKey) {
          // The proposed reply, written in the field, the caret at its end: nothing is sent.
          event.preventDefault();
          event.currentTarget.setRangeText(suggestion, 0, event.currentTarget.value.length, "end");
          props.onText(event.currentTarget.value);
        }
        return;
      case "ArrowUp":
      case "ArrowDown":
        if (!popupOpen) return;
        event.preventDefault();
        actions.movePopup(event.key === "ArrowUp" ? -1 : 1);
        return;
      case "Escape":
        event.preventDefault();
        event.stopPropagation();
        if (popupOpen) actions.closePopup();
        else props.onEscape();
        return;
    }
  };

  const toggle = (kind: PopupKind) => {
    if (tools.popup?.kind === kind) actions.closePopup();
    else actions.openPopup(kind);
  };

  const rightAligned = tools.popup?.kind === "model" || tools.popup?.kind === "effort";

  return (
    <div className="mi-chat-composer">
      {tools.popup ? (
        <div className={cx("mi-chat-popup-anchor", rightAligned && "is-end")}>
          <ChatPopupList popup={tools.popup} info={tools.info} onChoose={(index) => actions.choose(index)} />
        </div>
      ) : null}
      <div
        ref={card}
        className={cx("mi-chat-card", focused && "is-focused", dropTarget && "is-drop")}
        onMouseDown={(event) => {
          // A click on the card's empty parts puts the caret in the field.
          if (event.target === event.currentTarget) {
            event.preventDefault();
            field.current?.focus();
          }
        }}
      >
        {tools.attachments.length > 0 ? (
          <div className="mi-chat-chips">
            {tools.attachments.map((attachment) => (
              <AttachmentChip
                key={attachment.id}
                attachment={attachment}
                onRemove={() => actions.removeAttachment(attachment.id)}
              />
            ))}
          </div>
        ) : null}
        <div className="mi-chat-field-box">
          {suggestion ? <ReplySuggestion id={suggestionId} text={suggestion} /> : null}
          <textarea
            ref={field}
            className="mi-chat-field"
            value={props.text}
            rows={MIN_LINES}
            readOnly={!props.editable || dictating}
            placeholder={suggestion ? undefined : props.placeholder}
            aria-label={props.placeholder}
            aria-describedby={suggestion ? suggestionId : undefined}
            spellCheck={false}
            autoCorrect="off"
            autoCapitalize="off"
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
            onChange={(event) => {
              props.onText(event.target.value);
              reportToken(true);
            }}
            onSelect={() => {
              if (document.activeElement === field.current) reportToken(false);
            }}
            onKeyDown={onKeyDown}
            onPaste={(event) => {
              const files = pastedFiles(event.clipboardData);
              if (files.length === 0 || !canAttach) return;
              event.preventDefault();
              actions.attachFiles(files);
            }}
          />
        </div>
        <div className="mi-chat-toolbar">
          <ToolbarIcon
            label={tools.canAttach ? t("Joindre un fichier ou une image") : t("Joindre : projet à choisir d’abord")}
            enabled={canAttach}
            onClick={() => picker.current?.click()}
          >
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M13 7.6 8.1 12.5a3.2 3.2 0 0 1-4.6-4.6l5-5a2.1 2.1 0 0 1 3 3L6.6 10.8a1 1 0 0 1-1.5-1.5L9.6 4.8"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </ToolbarIcon>
          <ToolbarIcon
            label={
              tools.canAttach ? t("Mentionner un fichier du projet (@)") : t("Mentionner : projet à choisir d’abord")
            }
            enabled={canAttach}
            on={tools.popup?.kind === "files"}
            onClick={() => toggle("files")}
          >
            @
          </ToolbarIcon>
          <ToolbarIcon
            label={t("Commandes (/)")}
            enabled={props.editable}
            on={tools.popup?.kind === "commands"}
            className="is-mono"
            onClick={() => toggle("commands")}
          >
            /
          </ToolbarIcon>
          {dictation ? (
            <>
              <DictationButton dictation={dictation} enabled={props.editable} onClick={toggleDictation} />
              <DictationStatus dictation={dictation} />
            </>
          ) : null}
          <input
            ref={picker}
            type="file"
            multiple
            hidden
            tabIndex={-1}
            onChange={(event) => {
              const files = Array.from(event.target.files ?? []);
              event.target.value = "";
              if (files.length > 0) actions.attachFiles(files);
            }}
          />
          <span className="mi-chat-toolbar-gap" />
          {tools.info ? (
            <>
              <ToolbarMenu
                title={tools.info.currentModel ?? t("Modèle")}
                help={tools.info.modelAndEffortHelp}
                on={tools.popup?.kind === "model"}
                onClick={() => toggle("model")}
              />
              <ToolbarMenu
                title={effortTitle(tools.info)}
                help={tools.info.modelAndEffortHelp}
                on={tools.popup?.kind === "effort"}
                onClick={() => toggle("effort")}
              />
            </>
          ) : null}
          <span className="mi-chat-send-slot">{props.send}</span>
        </div>
      </div>
    </div>
  );
}

/**
 * The files a paste joins: the files copied, or a screenshot. An image that comes with text is
 * that text drawn (cells of a spreadsheet, a page): the text is pasted instead, as on the Mac.
 */
function pastedFiles(clipboard: DataTransfer): File[] {
  const files = Array.from(clipboard.files);
  if (files.length === 0) return [];
  const imagesOnly = files.every((file) => file.type.startsWith("image/"));
  if (imagesOnly && clipboard.getData("text/plain").trim() !== "") return [];
  return files;
}

/** « Effort élevé », or « Effort ». */
function effortTitle(info: ComposerInfoView): string {
  const effort = info.efforts.find((e) => e.level === info.currentEffort);
  return effort ? t("Effort {0}", effort.label.toLowerCase()) : t("Effort");
}

/** A square button of the toolbar: transparent, `fill` when hovered or when its list is open. */
function ToolbarIcon(props: {
  label: string;
  enabled?: boolean;
  on?: boolean;
  className?: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      className={cx("mi-chat-tool-btn", props.on && "is-on", props.className)}
      disabled={props.enabled === false}
      title={props.label}
      aria-label={props.label}
      aria-pressed={props.on ?? undefined}
      // The field keeps the keyboard focus.
      onMouseDown={(event) => event.preventDefault()}
      onClick={props.onClick}
    >
      {props.children}
    </button>
  );
}

/** « Opus 5.5 ⌄ », « Effort élevé ⌄ »: what the session uses, its list on a click. */
function ToolbarMenu(props: { title: string; help: string; on: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      className={cx("mi-chat-menu-btn", props.on && "is-on")}
      title={props.help}
      aria-expanded={props.on}
      onMouseDown={(event) => event.preventDefault()}
      onClick={props.onClick}
    >
      {props.title}
      <svg width="8" height="8" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path
          d="M3.5 6 8 10.5 12.5 6"
          stroke="currentColor"
          strokeWidth="2.6"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </button>
  );
}

/** The send button (`mi-go`): 30 px on `ink`, an arrow; or « Lancer dans Cursor ». Busy while it goes. */
/** « Réponse proposée » over the empty field: the reply in italics, then its key. */
function ReplySuggestion(props: { id: string; text: string }) {
  return (
    <div className="mi-chat-suggestion" id={props.id}>
      <span className="mi-chat-suggestion-text">{props.text}</span>
      <KeyCap text="Tab" label={t("Tab l’écrit dans le champ")} />
    </div>
  );
}

export function ChatSendButton(props: {
  title?: string;
  /** The message leaves Mirador (the editor opens): ↗ beside the title; ↑ when it stays here. */
  opensElsewhere?: boolean;
  help: string;
  enabled: boolean;
  sending: boolean;
  onClick: () => void;
}) {
  const live = props.enabled || props.sending;
  return (
    <button
      type="button"
      className={cx("mi-chat-send", live && "is-live", props.title && "has-title")}
      disabled={!props.enabled || props.sending}
      title={props.help}
      aria-label={props.sending ? t("Envoi en cours") : (props.title ?? t("Envoyer"))}
      onMouseDown={(event) => event.preventDefault()}
      onClick={props.onClick}
    >
      {props.sending ? (
        <Busy />
      ) : (
        <>
          {props.title ? <span>{props.title}</span> : null}
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path
              d={props.title && props.opensElsewhere !== false ? "M5 11 11 5M6 5h5v5" : "M8 13V3M3.5 7.5 8 3l4.5 4.5"}
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </>
      )}
    </button>
  );
}

// MARK: - Chips

/**
 * A file going with the message: an image's thumbnail, name and size (shown large at a click), or
 * a file's icon and name; ✕ to take it back.
 */
function AttachmentChip(props: { attachment: ChatAttachment; onRemove: () => void }) {
  const { attachment } = props;
  return (
    <span
      className="mi-chat-chip"
      title={attachment.kind === "image" ? undefined : attachment.path}
      aria-label={
        attachment.kind === "mention"
          ? t("Fichier mentionné : {0}", attachment.name)
          : t("Fichier joint : {0}", attachment.name)
      }
    >
      {attachment.kind === "image" ? (
        <ImageChip
          className="mi-chat-chip-open"
          image={{ path: attachment.path, name: attachment.name, sizeLabel: attachment.sizeLabel }}
        />
      ) : (
        <span className="mi-chat-chip-icon" aria-hidden="true">
          <svg
            width="12"
            height="12"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinejoin="round"
          >
            <path d="M4 2.5h5l3 3v8H4Z" />
            <path d="M9 2.5v3h3" />
          </svg>
        </span>
      )}
      {attachment.kind === "image" ? null : <span className="mi-chat-chip-name">{attachment.name}</span>}
      <button
        type="button"
        className="mi-chat-chip-remove"
        title={t("Retirer {0}", attachment.name)}
        aria-label={t("Retirer {0}", attachment.name)}
        onMouseDown={(event) => event.preventDefault()}
        onClick={props.onRemove}
      >
        <svg width="8" height="8" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M3 3l10 10M13 3 3 13" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" />
        </svg>
      </button>
    </span>
  );
}

// MARK: - Lists

/** The list above the composer: files for `@`, commands for `/`, the model or the effort. */
function ChatPopupList(props: { popup: ChatPopup; info: ComposerInfoView | null; onChoose: (index: number) => void }) {
  const { popup, info } = props;
  const title =
    popup.kind === "files"
      ? t("Fichiers du projet")
      : popup.kind === "commands"
        ? t("Commandes")
        : popup.kind === "model"
          ? t("Modèle")
          : t("Effort");
  return (
    <div className={cx("mi-chat-popup", `is-${popup.kind}`)} role="listbox" aria-label={title}>
      {popup.kind === "files" ? (
        popup.files.length === 0 ? (
          <EmptyRow
            text={
              popup.hasLoaded
                ? popup.query === ""
                  ? t("Aucun fichier dans le projet")
                  : t("Aucun fichier pour « {0} »", popup.query)
                : null
            }
          />
        ) : (
          visible(popup.files, popup.selected).map(([index, file]) => (
            <PopupRow
              key={file.path}
              selected={index === popup.selected}
              enabled={true}
              title={file.path}
              onChoose={() => props.onChoose(index)}
            >
              <span className="mi-chat-popup-icon" aria-hidden="true">
                <svg
                  width="12"
                  height="12"
                  viewBox="0 0 16 16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.4"
                  strokeLinejoin="round"
                >
                  <path d="M4 2.5h5l3 3v8H4Z" />
                  <path d="M9 2.5v3h3" />
                </svg>
              </span>
              <span className="mi-chat-popup-name">{file.name}</span>
              <span className="mi-chat-popup-dir">{file.dir}</span>
            </PopupRow>
          ))
        )
      ) : popup.kind === "commands" ? (
        popup.commands.length === 0 ? (
          <EmptyRow text={popup.hasLoaded ? t("Aucune commande pour « /{0} »", popup.query) : null} />
        ) : (
          visible(popup.commands, popup.selected).map(([index, command]) => {
            const available = command.unavailable === null;
            return (
              <PopupRow
                key={command.name}
                selected={index === popup.selected && available}
                enabled={available}
                title={command.unavailable ?? command.detail}
                onChoose={() => props.onChoose(index)}
              >
                <span className="mi-chat-popup-command">{command.name}</span>
                <span className="mi-chat-popup-detail">{command.detail}</span>
                {available ? null : <span className="mi-chat-popup-aside">{t("dans l’éditeur")}</span>}
              </PopupRow>
            );
          })
        )
      ) : popup.kind === "model" ? (
        <>
          {(info?.models ?? []).map((model) => {
            const current = model.alias === info?.currentModelAlias;
            return (
              <PopupRow
                key={model.alias}
                selected={current}
                enabled={info?.modelAndEffort ?? false}
                onChoose={() => undefined}
              >
                <span className="mi-chat-popup-label">{model.label}</span>
                <span className="mi-chat-popup-aside">{model.detail}</span>
                <CurrentMark current={current} />
              </PopupRow>
            );
          })}
          <PopupNote text={info?.modelAndEffortHelp ?? ""} />
        </>
      ) : (
        <>
          {(info?.efforts ?? []).map((effort) => {
            const current = effort.level === info?.currentEffort;
            const ranks = Math.max(1, info?.efforts.length ?? 5);
            return (
              <PopupRow
                key={effort.level}
                selected={current}
                enabled={info?.modelAndEffort ?? false}
                onChoose={() => undefined}
              >
                <span className="mi-chat-popup-label">{effort.label}</span>
                <span className="mi-chat-effort-bars" aria-hidden="true">
                  {Array.from({ length: ranks }, (_, bar) => (
                    <span key={bar} className={cx(bar < effort.rank && "is-on")} />
                  ))}
                </span>
                <CurrentMark current={current} />
              </PopupRow>
            );
          })}
          <PopupNote text={info?.modelAndEffortHelp ?? ""} />
        </>
      )}
    </div>
  );
}

/** Eight rows at most, the selected one among them. */
function visible<Row>(rows: Row[], selected: number): Array<[number, Row]> {
  const first = Math.min(Math.max(0, selected - 5), Math.max(0, rows.length - 8));
  return rows.slice(first, first + 8).map((row, offset) => [first + offset, row]);
}

/** A row of a list: `sel` when chosen by the keyboard, `hover` under the pointer; inert when it cannot be chosen. */
function PopupRow(props: {
  selected: boolean;
  enabled: boolean;
  title?: string;
  onChoose: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      role="option"
      aria-selected={props.selected}
      aria-disabled={!props.enabled || undefined}
      tabIndex={-1}
      className={cx("mi-chat-popup-row", props.selected && "is-selected", !props.enabled && "is-inert")}
      title={props.title}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => {
        if (props.enabled) props.onChoose();
      }}
    >
      {props.children}
    </button>
  );
}

function CurrentMark(props: { current: boolean }) {
  return (
    <svg
      className={cx("mi-chat-current", props.current && "is-on")}
      width="10"
      height="10"
      viewBox="0 0 16 16"
      fill="none"
      aria-hidden="true"
    >
      <path
        d="M3 8.5 6.5 12 13 4.5"
        stroke="currentColor"
        strokeWidth="2.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Why a list cannot be chosen from here, under it. No break inside « /model ». */
function PopupNote(props: { text: string }) {
  if (!props.text) return null;
  return <p className="mi-chat-popup-note">{props.text.replace(/\//g, "/⁠")}</p>;
}

function EmptyRow(props: { text: string | null }) {
  return (
    <div className="mi-chat-popup-empty">
      {props.text ?? (
        <>
          <Busy />
          {t("Lecture…")}
        </>
      )}
    </div>
  );
}

// MARK: - Project of a new conversation

/**
 * The suggestion's chips (the chosen one in accent), « Autre projet » for any workspace,
 * « Sans workspace » for the scratch folder, and the status.
 */
export function ChatProjectRow(props: {
  pick: ProjectPick;
  onPick: (id: number) => void;
  /** « Sans workspace » is chosen. */
  noWorkspace: boolean;
  /** Its folder (`~/Mirador`), once read. */
  noWorkspaceFolder: string | null;
  onPickNoWorkspace: () => void;
}) {
  const { pick } = props;
  const others = pick.all.filter((choice) => !pick.choices.some((c) => c.id === choice.id));
  const current = pick.choices.find((c) => c.id === pick.selected) ?? null;
  const status = props.noWorkspace
    ? props.noWorkspaceFolder
      ? t("dans {0}", props.noWorkspaceFolder)
      : t("choisi")
    : current
      ? pick.isPicked
        ? t("choisi")
        : t("détecté")
      : pick.isSearching
        ? t("Recherche du projet…")
        : !pick.hasQuery
          ? t("Détecté à la saisie")
          : pick.choices.length === 0
            ? t("Aucun projet trouvé")
            : t("Projet à choisir");
  // Orange when the user has to choose: it is their turn.
  const turn = !props.noWorkspace && current === null && pick.hasQuery && !pick.isSearching && pick.choices.length > 0;
  return (
    <div className="mi-chat-project" role="group" aria-label={t("Projet de la demande")}>
      <span className="mi-chat-project-label">
        {t("Projet")}
        {pick.isSearching ? <Busy /> : null}
      </span>
      <span className="mi-chat-project-choices">
        {pick.choices.map((choice) => (
          <button
            key={choice.id}
            type="button"
            className={cx("mi-chat-project-chip", choice.id === pick.selected && "is-on")}
            aria-pressed={choice.id === pick.selected}
            title={choice.client ?? choice.name}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => props.onPick(choice.id)}
          >
            {choice.name}
          </button>
        ))}
        {others.length > 0 ? (
          <MenuButton
            items={others.map((choice) => ({ label: choice.name, onSelect: () => props.onPick(choice.id) }))}
            trigger={(open, toggle) => (
              <button
                type="button"
                className={cx("mi-chat-project-other", open && "is-open")}
                aria-expanded={open}
                onClick={toggle}
              >
                {t("Autre projet")}
                <svg width="8" height="8" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path
                    d="M3.5 6 8 10.5 12.5 6"
                    stroke="currentColor"
                    strokeWidth="2.6"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </button>
            )}
          />
        ) : null}
        <button
          type="button"
          className={cx("mi-chat-project-chip", props.noWorkspace && "is-on")}
          aria-pressed={props.noWorkspace}
          title={t(
            "Une session ponctuelle, dans {0}, hors de tout workspace",
            props.noWorkspaceFolder ?? t("le dossier de Réglages › Workspaces"),
          )}
          onMouseDown={(event) => event.preventDefault()}
          onClick={props.onPickNoWorkspace}
        >
          {t("Sans workspace")}
        </button>
      </span>
      <span className={cx("mi-chat-project-status", turn && "is-turn")}>{status}</span>
    </div>
  );
}

/** The message could not be put together: why, in red, under the composer. */
export function ComposeErrorLine(props: { text: string }) {
  return (
    <div className="mi-chat-compose-error" role="alert">
      <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path d="M8 2.5 14 13H2Z" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
        <path d="M8 6.5v3M8 11.3v.01" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
      {props.text}
    </div>
  );
}
