// The chat (the Mac's `ChatPanel`, mockup `Chat.tpl`): the conversations on the left (those
// waiting first, in the core's order), the selected one on the right with its header, its thread,
// what it waits for (answered there) and the composer, and « Images et liens » beside the thread
// when open. Every conversation is a Claude Code session: Mirador shows it and hands a new
// request to the editor; with « Sessions sans éditeur » on, Mirador may also run it itself.
import type { ReactNode } from "react";
import { api } from "../api";
import type {
  ChatMessageView,
  ConversationLinksView,
  ConversationView,
  LinkFilter,
  RequestAction,
  RequestView,
  SessionTokensView,
  UsageView,
} from "../types";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { Mark } from "../components/Mark";
import { SessionTokens } from "../components/SessionTokens";
import { StateGlyph } from "../components/StatusBadge";
import { CallsignChip, KeyCap } from "../components/Tower";
import { ChatLinksPanel } from "./ChatLinksPanel";
import { ConversationRequests } from "./ChatRequests";
import { ChatThread } from "./ChatThread";
import type { ChatSelection, LaunchedRequest } from "./model";
import { sessionOf } from "./model";

/** What the bottom of the chat offers for the selection. */
export type ComposerMode =
  /**
   * A request for a new session: the composer, the project, ↩ opens the editor pre-filled; or,
   * `inMirador`, starts Claude Code in Mirador (Sessions sans éditeur).
   */
  | { kind: "new"; composer: ReactNode; inMirador?: boolean }
  /**
   * A session open in an editor. On the Mac, Mirador pastes a follow-up into it; on Windows and
   * Linux it cannot, so this says where to write it instead.
   */
  | { kind: "followUpOff" }
  /** A session run in a terminal: read only. */
  | { kind: "terminal" }
  /** A launched request waits in the editor: nothing to type here. */
  | { kind: "launched" }
  /**
   * A session Mirador runs (Sessions sans éditeur): the composer writes into its terminal, with
   * « Interrompre » and « Arrêter » under it; once stopped, « Reprendre dans Cursor ». `dialog`: a
   * screen of Claude Code's, with the requests; `headerAction`: « Reprendre dans Cursor » while it runs.
   */
  | { kind: "hosted"; composer: ReactNode; dialog: ReactNode | null; headerAction: ReactNode | null };

export function ChatPanel(props: {
  conversations: ConversationView[];
  hasLoadedConversations: boolean;
  selection: ChatSelection;
  /** The selected conversation, when `selection` is one. */
  selected: ConversationView | null;
  launched: LaunchedRequest | null;
  messages: ChatMessageView[];
  isLoadingMessages: boolean;
  usage: UsageView | null;
  usageMissing: string | null;
  /** « Opus 5.5 · effort très élevé », for the selected conversation. */
  modelLabel: string | null;
  tokens: SessionTokensView | null;
  /** The app the selected conversation runs in (« Cursor »). */
  opensIn: string;
  /** The editor a new request opens in: the chosen workspace's. */
  launchEditor: string;
  canLoadOlder: boolean;
  onLoadOlder: () => void;
  composer: ComposerMode;
  links: ConversationLinksView | null;
  linksOpen: boolean;
  linkFilter: LinkFilter;
  /** What the selected conversation waits for (a permission, a question): answered here, by a click. */
  requests: RequestView[];
  onRequest: (request: RequestView, action: RequestAction) => void;
  /** « Ctrl N ». */
  newShortcut: string;
  onSelect: (selection: ChatSelection) => void;
  onOpenInEditor: (sessionId: string) => void;
  onOpenIntegrations: () => void;
  onClose: () => void;
  onToggleLinks: () => void;
  onFilterLinks: (filter: LinkFilter) => void;
  onError: (message: string) => void;
}) {
  const { selection, selected } = props;
  const sessionId = sessionOf(selection);
  const showsLinks = props.linksOpen && sessionId !== null;
  const inMirador = props.composer.kind === "new" && props.composer.inMirador === true;
  const hostedDialog = props.composer.kind === "hosted" ? props.composer.dialog : null;
  // Messages above those read, from the count « Images et liens » keeps.
  const older =
    props.links?.complete === true ? Math.max(0, props.links.messageCount - props.messages.length) || null : null;

  return (
    <div className="mi-chat-panel" role="dialog" aria-modal="true" aria-label="Conversations avec Claude">
      <ConversationList {...props} />
      <div className="mi-chat-main">
        <header className="mi-chat-head">
          <div className="mi-chat-head-title">
            {selection.kind === "session" ? (
              selected ? (
                <>
                  {selected.callsign ? (
                    <CallsignChip text={selected.callsign} waiting={selected.state === "waiting"} />
                  ) : null}
                  <h2 className="mi-chat-title">{selected.title}</h2>
                  <span className="mi-chat-state">
                    <StateGlyph state={selected.state} />
                    <span className="mi-chat-state-text">{selected.stateLabel}</span>
                    {props.modelLabel ? (
                      <span className="mi-chat-state-text mi-chat-state-model">· {props.modelLabel}</span>
                    ) : null}
                  </span>
                </>
              ) : (
                <h2 className="mi-chat-title">Conversation</h2>
              )
            ) : selection.kind === "new" ? (
              <>
                <h2 className="mi-chat-title">Nouvelle conversation</h2>
                <span className="mi-chat-subtitle">
                  {inMirador
                    ? "Session Claude Code dans Mirador, sans éditeur"
                    : `Session Claude Code dans ${props.launchEditor}, demande pré-remplie`}
                </span>
              </>
            ) : (
              <>
                <h2 className="mi-chat-title">{props.launched?.text ?? "Nouvelle conversation"}</h2>
                {props.launched ? (
                  <span className="mi-chat-subtitle">
                    {props.launched.workspaceName} · pré-remplie dans {props.launched.editorName}
                  </span>
                ) : null}
              </>
            )}
          </div>
          {selected && sessionId !== null ? (
            <div className="mi-chat-head-actions">
              {props.tokens ? (
                <span className="mi-chat-tokens">
                  <SessionTokens tokens={props.tokens} label={props.tokens.totalLabel} />
                </span>
              ) : null}
              <button
                type="button"
                className={cx("mi-chat-links-toggle", props.linksOpen && "is-on")}
                aria-pressed={props.linksOpen}
                aria-label="Images et liens"
                title={
                  props.linksOpen
                    ? "Replier « Images et liens »"
                    : "Afficher les images et les liens que Claude a montrés"
                }
                onClick={props.onToggleLinks}
              >
                <svg
                  width="13"
                  height="13"
                  viewBox="0 0 16 16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.4"
                  strokeLinecap="round"
                  aria-hidden="true"
                >
                  <path d="M6.8 9.2a2.6 2.6 0 0 0 3.7 0l2-2a2.6 2.6 0 0 0-3.7-3.7l-.6.6" />
                  <path d="M9.2 6.8a2.6 2.6 0 0 0-3.7 0l-2 2a2.6 2.6 0 0 0 3.7 3.7l.6-.6" />
                </svg>
                <span className="mi-chat-links-toggle-word">Images et liens</span>
                {props.links ? <span className="mi-chat-links-count">{props.links.total}</span> : null}
              </button>
              {props.composer.kind === "hosted" && props.composer.headerAction ? (
                props.composer.headerAction
              ) : selected.inEditor ? (
                <button
                  type="button"
                  className="mi-chat-fill-btn"
                  onClick={() => props.onOpenInEditor(selected.sessionId)}
                >
                  Ouvrir dans {props.opensIn}
                </button>
              ) : null}
            </div>
          ) : null}
          <button
            type="button"
            className="mi-chat-icon-btn mi-chat-close"
            title="Fermer (Échap)"
            aria-label="Fermer (Échap)"
            onClick={props.onClose}
          >
            <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M3.5 3.5l9 9M12.5 3.5l-9 9" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
            </svg>
          </button>
        </header>
        <div className="mi-chat-body">
          <div className="mi-chat-center">
            <div className="mi-chat-scroll-area">
              <Main {...props} older={older} />
            </div>
            {sessionId !== null ? (
              <ConversationRequests requests={props.requests} onRequest={props.onRequest}>
                {hostedDialog}
              </ConversationRequests>
            ) : null}
            <div className="mi-chat-bottom">
              <ComposerArea
                mode={props.composer}
                launched={props.launched}
                opensIn={props.opensIn}
                onOpenInEditor={() => selected && props.onOpenInEditor(selected.sessionId)}
              />
            </div>
          </div>
          {showsLinks ? (
            <ChatLinksPanel
              links={props.links}
              filter={props.linkFilter}
              onFilter={props.onFilterLinks}
              onClose={props.onToggleLinks}
              onError={props.onError}
            />
          ) : null}
        </div>
      </div>
    </div>
  );
}

// MARK: - Main

function Main(props: Parameters<typeof ChatPanel>[0] & { older: number | null }) {
  const { selection } = props;
  if (selection.kind === "new") {
    return (
      <EmptyState
        title="Que doit faire Claude ?"
        message={
          props.composer.kind === "new" && props.composer.inMirador
            ? "Claude Code démarre dans Mirador, dans le projet choisi, avec la demande pour premier message ; la conversation se suit ici. La session s’arrête quand Mirador quitte."
            : `La demande s’ouvre dans ${props.launchEditor}, pré-remplie dans le projet choisi ; l’envoi se fait depuis ${props.launchEditor}.`
        }
        mark
      />
    );
  }
  if (selection.kind === "launched") {
    if (!props.launched) return null;
    return (
      <ChatThread
        sessionId="launched"
        messages={[
          {
            id: "launched",
            role: "user",
            text: props.launched.text,
            detail: null,
            at: props.launched.at,
            output: null,
            outputIsError: false,
            diff: [],
            added: 0,
            removed: 0,
            toolName: null,
            toolTarget: null,
            toolMeta: null,
            images: [],
          },
        ]}
      />
    );
  }
  if (props.messages.length > 0) {
    return (
      <ChatThread
        sessionId={selection.sessionId}
        messages={props.messages}
        canLoadOlder={props.canLoadOlder}
        onLoadOlder={props.onLoadOlder}
        olderCount={props.older}
        runningLine={props.selected?.state === "running" ? "Claude travaille…" : null}
      />
    );
  }
  if (props.isLoadingMessages) {
    return (
      <div className="mi-chat-empty">
        <Busy />
        <p className="mi-chat-empty-text">Lecture de la conversation…</p>
      </div>
    );
  }
  return (
    <EmptyState
      title="Aucun message pour l’instant"
      message="Les messages s’affichent ici dès que Claude Code les écrit."
    />
  );
}

function EmptyState(props: { title: string; message: string; mark?: boolean }) {
  return (
    <div className="mi-chat-empty">
      {props.mark ? <Mark size={36} tone="mono" label="Mirador" /> : null}
      <p className="mi-chat-empty-title">{props.title}</p>
      <p className="mi-chat-empty-text">{props.message}</p>
    </div>
  );
}

// MARK: - Composer area

function ComposerArea(props: {
  mode: ComposerMode;
  launched: LaunchedRequest | null;
  opensIn: string;
  onOpenInEditor: () => void;
}) {
  switch (props.mode.kind) {
    case "new":
    case "hosted":
      return <>{props.mode.composer}</>;
    case "followUpOff":
      return (
        <div className="mi-chat-info">
          <InfoIcon />
          <p>
            L’envoi dans une session ouverte se fait depuis {props.opensIn} : sous Windows et Linux, Mirador ne colle
            pas de message dans l’éditeur.
          </p>
          <button type="button" className="mi-chat-fill-btn" onClick={props.onOpenInEditor}>
            Ouvrir dans {props.opensIn}
          </button>
        </div>
      );
    case "terminal":
      return (
        <div className="mi-chat-info">
          <svg
            width="14"
            height="14"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M4 3h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z" />
            <path d="M5 6.5l2 1.5-2 1.5M8.5 10H11" />
          </svg>
          <p>Session lancée dans un terminal : lecture seule depuis Mirador.</p>
        </div>
      );
    case "launched":
      return (
        <div className="mi-chat-info">
          <Busy />
          <p>
            La conversation s’affiche ici dès l’envoi de la demande depuis {props.launched?.editorName ?? "l’éditeur"}.
          </p>
        </div>
      );
  }
}

function InfoIcon() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      aria-hidden="true"
    >
      <circle cx="8" cy="8" r="6" />
      <path d="M8 7.2v3.6M8 5.1v.01" />
    </svg>
  );
}

// MARK: - Conversation list

/** « Nouvelle conversation », those waiting for the user, the recent ones, and Claude's usage. */
function ConversationList(props: Parameters<typeof ChatPanel>[0]) {
  const { conversations, selection, launched } = props;
  const waiting = conversations.filter((c) => c.state === "waiting");
  const recent = conversations.filter((c) => c.state !== "waiting");
  const row = (conversation: ConversationView) => {
    const isSelected = selection.kind === "session" && selection.sessionId === conversation.sessionId;
    return (
      <button
        key={conversation.sessionId}
        type="button"
        className={cx("mi-chat-row", isSelected && "is-selected")}
        aria-current={isSelected || undefined}
        title={conversation.lastMessage ?? conversation.title}
        aria-label={[
          conversation.title,
          conversation.workspaceName,
          ...(conversation.hosted ? ["dans Mirador"] : []),
          conversation.stateLabel,
          conversation.timeLabel,
        ].join(", ")}
        onClick={() => props.onSelect({ kind: "session", sessionId: conversation.sessionId })}
      >
        <span className="mi-chat-row-glyph">
          <StateGlyph state={conversation.state} />
        </span>
        <span className="mi-chat-row-text">
          <span className="mi-chat-row-title">{conversation.title}</span>
          <span className="mi-chat-row-meta">
            <span className="mi-chat-row-callsign">{conversation.callsign || conversation.workspaceName}</span>
            {conversation.hosted ? (
              // Runs in Mirador (Sessions sans éditeur): the chat is its window.
              <span className="mi-chat-row-host">Mirador</span>
            ) : null}
            <span className="mi-chat-row-time">{conversation.timeLabel}</span>
          </span>
        </span>
      </button>
    );
  };

  return (
    <nav className="mi-chat-list" aria-label="Conversations">
      <button
        type="button"
        className={cx("mi-chat-new", selection.kind === "new" && "is-selected")}
        aria-current={selection.kind === "new" || undefined}
        onClick={() => props.onSelect({ kind: "new" })}
      >
        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
        <span>Nouvelle conversation</span>
        <KeyCap text={props.newShortcut} />
      </button>
      {conversations.length === 0 && !launched ? (
        <div className="mi-chat-list-empty">
          {props.hasLoadedConversations ? (
            <>
              <p className="mi-chat-list-empty-title">Aucune conversation</p>
              <p>Les sessions Claude Code des éditeurs et des terminaux s’affichent ici.</p>
            </>
          ) : (
            <Busy />
          )}
        </div>
      ) : (
        <div className="mi-chat-list-scroll">
          {waiting.length > 0 ? (
            <>
              <h3 className="mi-chat-section is-signal">En attente</h3>
              {waiting.map(row)}
            </>
          ) : null}
          <h3 className="mi-chat-section">Récentes</h3>
          {launched ? (
            <button
              type="button"
              className={cx("mi-chat-row", selection.kind === "launched" && "is-selected")}
              aria-current={selection.kind === "launched" || undefined}
              onClick={() => props.onSelect({ kind: "launched" })}
            >
              <span className="mi-chat-row-glyph" aria-hidden="true">
                <svg width="10" height="10" viewBox="0 0 16 16" fill="none">
                  <path
                    d="M4.5 11.5l7-7M6 4.5h5.5V10"
                    stroke="currentColor"
                    strokeWidth="2"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </span>
              <span className="mi-chat-row-text">
                <span className="mi-chat-row-title">{launched.text}</span>
                <span className="mi-chat-row-meta">pré-remplie dans {launched.editorName}</span>
              </span>
            </button>
          ) : null}
          {recent.map(row)}
        </div>
      )}
      {props.usage && props.usage.windows.length > 0 ? (
        <button
          type="button"
          className="mi-chat-usage"
          aria-label="Usage de Claude, ouvrir l’usage sur claude.ai"
          title="Ouvrir l’usage sur claude.ai"
          onClick={() => void api.openLink(props.usage!.pageUrl)}
        >
          {props.usage.windows.map((window) => (
            <div
              key={window.name}
              className="mi-chat-usage-item"
              title={window.detail}
              aria-label={`${window.name} : ${window.detail}`}
            >
              <div className="mi-chat-usage-line">
                <span>{window.name}</span>
                <span className="mi-chat-usage-value">
                  {window.percentLabel ??
                    (window.usedPercent !== null ? `${Math.round(window.usedPercent)}\u00a0%` : window.detail)}
                </span>
              </div>
              {window.usedPercent !== null ? (
                <div className="mi-plan-track" aria-hidden="true">
                  <div
                    className="mi-plan-fill"
                    style={{ width: `${Math.min(Math.max(window.usedPercent, 0), 100)}%` }}
                  />
                </div>
              ) : null}
            </div>
          ))}
        </button>
      ) : props.usageMissing ? (
        <div className="mi-chat-usage is-missing">
          <p>{props.usageMissing}</p>
          <button type="button" className="mi-chat-usage-link" onClick={props.onOpenIntegrations}>
            Réglages › Intégrations
          </button>
        </div>
      ) : null}
    </nav>
  );
}
