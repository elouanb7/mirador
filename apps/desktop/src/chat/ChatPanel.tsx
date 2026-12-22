// The chat (the Mac's `ChatPanel`, mockup `Chat.tpl`): the conversations on the left (those
// waiting first, in the core's order), the selected one on the right with its header, its thread,
// what it waits for (answered there) and the composer, and « Images et liens », « Modifications » or
// « Agents et tâches » beside the thread when open. Every conversation is a Claude Code session:
// Mirador shows it and hands a new request to the editor, or runs it itself.
import { useRef, type ReactNode } from "react";
import { api } from "../api";
import type {
  ChangedFileView,
  ChatMessageView,
  ConversationChangesView,
  ConversationLinksView,
  ConversationView,
  LinkFilter,
  RequestAction,
  RequestView,
  SessionTokensView,
  TaskProgressView,
  TasksAtWorkView,
  UsageView,
} from "../types";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { Mark } from "../components/Mark";
import { SessionMarks, useSessionNaming, type SessionNaming } from "../components/SessionNaming";
import { SessionTokens } from "../components/SessionTokens";
import { StateGlyph } from "../components/StatusBadge";
import { TaskProgressButton } from "../components/TaskProgress";
import { CallsignChip, KeyCap } from "../components/Tower";
import { ChangeCounts, ChatChangesPanel } from "./ChatChangesPanel";
import { ChatFindBar, ChatIconButton, FindWords, FocusIcon, SearchIcon, type ChatFind } from "./ChatFind";
import { ChatLinksPanel } from "./ChatLinksPanel";
import { PanelToggle } from "./ChatPanelToggle";
import { ConversationRequests } from "./ChatRequests";
import { ChatTasksPanel, TasksToggle } from "./ChatTasksPanel";
import { ChatThread } from "./ChatThread";
import { launchedPlaceLabel } from "./launch/CopyLaunchLine";
import type { ChatSelection, LaunchedRequest, PromptStep, ReadingShortcuts, ScrollRequest } from "./model";
import { sessionOf } from "./model";
import { t, tn } from "../i18n";

/** What the bottom of the chat offers for the selection. */
export type ComposerMode =
  /**
   * A request for a new session: ↩ starts Claude Code in Mirador (`inMirador`), or opens the editor
   * with the request pre-filled.
   */
  | { kind: "new"; composer: ReactNode; inMirador?: boolean }
  /**
   * A session open in an editor. On the Mac, Mirador pastes a follow-up into it; on Windows and
   * Linux it cannot, so this says where to write it instead.
   */
  | { kind: "followUpOff" }
  /** A session run in a terminal: read only. */
  | { kind: "terminal" }
  /** A launched request waits in the editor, or for its `copy`: nothing to type here. */
  | { kind: "launched"; copy: ReactNode | null }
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
  /** « En cours » of the STATUS.md sections this session writes: the compact gauge, the steps on a click. */
  tasks?: TaskProgressView[];
  /** The app the selected conversation runs in (« Cursor »). */
  opensIn: string;
  /** The editor a new request opens in: the chosen workspace's. */
  launchEditor: string;
  /** A session launched in Mirador goes on when Mirador quits (`sessionsOutliveMirador`). */
  sessionsOutlive: boolean;
  canLoadOlder: boolean;
  onLoadOlder: () => void;
  composer: ComposerMode;
  links: ConversationLinksView | null;
  linksOpen: boolean;
  linkFilter: LinkFilter;
  /** The files Claude changed in the selected conversation, once read. */
  changes: ConversationChangesView | null;
  /** « Modifications » is open, in the place of « Images et liens ». */
  changesOpen: boolean;
  /** « Agents et tâches » has something to list: its button shows. */
  hasTasks: boolean;
  /** What the selected conversation has at work; null when nothing is. */
  tasksAtWork: TasksAtWorkView | null;
  /** « Agents et tâches » is open, in the place of the two others, on its list or on one of them. */
  tasksPanel: { open: boolean; taskId: string | null };
  /** « Rechercher dans la conversation », while its bar is open. */
  find: ChatFind | null;
  /** « Vue concentrée »: the messages alone, the tools of a turn in one line. */
  focusView: boolean;
  scrollRequest: ScrollRequest | null;
  promptStep: PromptStep | null;
  /** « Ctrl F », « Alt ↑ »… */
  shortcuts: ReadingShortcuts;
  /** What the selected conversation waits for (a permission, a question): answered here, by a click. */
  requests: RequestView[];
  onRequest: (request: RequestView, action: RequestAction) => void;
  /** « Ctrl N ». */
  newShortcut: string;
  onSelect: (selection: ChatSelection) => void;
  onOpenInEditor: (sessionId: string) => void;
  /** « Continuer dans Mirador », for the editor's conversations. */
  onContinueInMirador: (sessionId: string) => void;
  /** « Continuer dans Mirador » is under way for the selected conversation. */
  continuing?: boolean;
  onOpenIntegrations: () => void;
  onClose: () => void;
  onToggleLinks: () => void;
  onFilterLinks: (filter: LinkFilter) => void;
  onToggleChanges: () => void;
  /** Goes to a file's latest change in the thread. */
  onShowChange: (file: ChangedFileView) => void;
  onToggleTasks: () => void;
  /** One of « Agents et tâches »; null: back to the list. */
  onOpenTask: (taskId: string | null) => void;
  onToggleFocusView: () => void;
  onOpenFind: () => void;
  onCloseFind: () => void;
  onFindQuery: (query: string) => void;
  onFindStep: (delta: number) => void;
  onError: (message: string) => void;
  /** Between the header and the thread: the conversation's alerts. */
  notes?: ReactNode;
}) {
  const { selection, selected, find, shortcuts } = props;
  const sessionId = sessionOf(selection);
  const changes = props.changes !== null && props.changes.files.length > 0 ? props.changes : null;
  const showsTasks = props.tasksPanel.open && sessionId !== null;
  const showsChanges = props.changesOpen && sessionId !== null && changes !== null && !showsTasks;
  const showsLinks = props.linksOpen && sessionId !== null && !showsChanges && !showsTasks;
  // What slides out stays what was there until it is gone.
  const beside = useRef<"tasks" | "changes" | "links">("links");
  if (showsTasks) beside.current = "tasks";
  else if (showsChanges) beside.current = "changes";
  else if (showsLinks) beside.current = "links";
  const inMirador = props.composer.kind === "new" && props.composer.inMirador === true;
  const hostedDialog = props.composer.kind === "hosted" ? props.composer.dialog : null;
  // Messages above those read, from the count « Images et liens » keeps.
  const older =
    props.links?.complete === true ? Math.max(0, props.links.messageCount - props.messages.length) || null : null;
  // « Renommer… » and « Épingler » from a row's right-click (core `session_names`, `pins`).
  const naming = useSessionNaming(props.onError);

  return (
    <div className="mi-chat-panel" role="dialog" aria-modal="true" aria-label={t("Conversations avec Claude")}>
      <ConversationList {...props} naming={naming} />
      <div className="mi-chat-main">
        <header className={cx("mi-chat-head", props.hasTasks && "has-tasks")}>
          <div className="mi-chat-head-title" key={sessionId ?? selection.kind}>
            {selection.kind === "session" ? (
              selected ? (
                <>
                  {selected.callsign ? (
                    <CallsignChip text={selected.callsign} waiting={selected.state === "waiting"} />
                  ) : null}
                  <h2 className="mi-chat-title">{naming.title(selected.sessionId, selected.title)}</h2>
                  <span className="mi-chat-state">
                    <StateGlyph state={selected.state} />
                    <span className="mi-chat-state-text">{selected.stateLabel}</span>
                    {props.modelLabel ? (
                      <span className="mi-chat-state-text mi-chat-state-model">· {props.modelLabel}</span>
                    ) : null}
                  </span>
                  {props.tasks && props.tasks.length > 0 ? <TaskProgressButton tasks={props.tasks} /> : null}
                </>
              ) : (
                <h2 className="mi-chat-title">{t("Conversation")}</h2>
              )
            ) : selection.kind === "new" ? (
              <>
                <h2 className="mi-chat-title">{t("Nouvelle conversation")}</h2>
                <span className="mi-chat-subtitle">
                  {inMirador
                    ? t("Session Claude Code dans Mirador, sans éditeur")
                    : t("Session Claude Code dans {0}, demande pré-remplie", props.launchEditor)}
                </span>
              </>
            ) : (
              <>
                <h2 className="mi-chat-title">{props.launched?.text ?? t("Nouvelle conversation")}</h2>
                {props.launched ? (
                  <span className="mi-chat-subtitle">
                    {props.launched.copy === null
                      ? t("{0} · pré-remplie dans {1}", props.launched.workspaceName, props.launched.editorName)
                      : `${props.launched.workspaceName} · ${launchedPlaceLabel(props.launched)}`}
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
              {changes ? <ChangesToggle changes={changes} on={showsChanges} onClick={props.onToggleChanges} /> : null}
              <PanelToggle
                name={t("Images et liens")}
                icon={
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
                }
                on={showsLinks}
                label={t("Images et liens")}
                title={
                  showsLinks
                    ? t("Replier « Images et liens »")
                    : t("Afficher les images et les liens que Claude a montrés")
                }
                onClick={props.onToggleLinks}
              >
                {props.links ? <span className="mi-chat-links-count">{props.links.total}</span> : null}
              </PanelToggle>
              {props.hasTasks ? (
                <TasksToggle atWork={props.tasksAtWork} on={showsTasks} onClick={props.onToggleTasks} />
              ) : null}
              <span className="mi-chat-head-icons">
                <ChatIconButton
                  className="is-large"
                  label={t("Rechercher dans la conversation ({0})", shortcuts.find)}
                  on={find !== null}
                  onClick={find ? props.onCloseFind : props.onOpenFind}
                >
                  <SearchIcon />
                </ChatIconButton>
                <ChatIconButton
                  className="is-large"
                  label={
                    props.focusView
                      ? t("Afficher aussi les outils ({0})", shortcuts.focusView)
                      : t("Vue concentrée : les messages, les outils repliés ({0})", shortcuts.focusView)
                  }
                  on={props.focusView}
                  onClick={props.onToggleFocusView}
                >
                  <FocusIcon />
                </ChatIconButton>
              </span>
              {props.composer.kind === "hosted" && props.composer.headerAction ? (
                props.composer.headerAction
              ) : selected.inEditor ? (
                <>
                  <button
                    type="button"
                    className="mi-chat-fill-btn"
                    disabled={props.continuing}
                    title={t("Poursuivre cette conversation dans Mirador, sans la fenêtre de {0}", props.opensIn)}
                    onClick={() => props.onContinueInMirador(selected.sessionId)}
                  >
                    {props.continuing ? t("Passage dans Mirador…") : t("Continuer dans Mirador")}
                  </button>
                  <button
                    type="button"
                    className="mi-chat-fill-btn mi-chat-head-editor"
                    onClick={() => props.onOpenInEditor(selected.sessionId)}
                  >
                    {t("Ouvrir dans {0}", props.opensIn)}
                  </button>
                </>
              ) : null}
            </div>
          ) : null}
          <button
            type="button"
            className="mi-chat-icon-btn mi-chat-close"
            title={t("Fermer (Échap)")}
            aria-label={t("Fermer (Échap)")}
            onClick={props.onClose}
          >
            <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M3.5 3.5l9 9M12.5 3.5l-9 9" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
            </svg>
          </button>
        </header>
        <div className="mi-chat-body">
          <div className="mi-chat-center">
            {props.notes}
            <div className="mi-chat-scroll-area">
              <FindWords.Provider value={find?.query.trim() ?? ""}>
                <Main {...props} older={older} />
              </FindWords.Provider>
              {find && sessionId !== null ? (
                <ChatFindBar
                  find={find}
                  onQuery={props.onFindQuery}
                  onStep={props.onFindStep}
                  onClose={props.onCloseFind}
                />
              ) : null}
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
          {/* Slides in from the right edge as the thread narrows, and out the same way: kept in
              the page, folded to nothing and inert while closed. « Modifications » and « Agents et
              tâches » take the place of « Images et liens »; an agent or a task opened is wider. */}
          <div
            className={cx(
              "mi-chat-links-slot",
              (showsLinks || showsChanges || showsTasks) && "is-open",
              beside.current === "tasks" && "is-tasks",
              beside.current === "tasks" && props.tasksPanel.taskId !== null && "is-wide",
            )}
            inert={!showsLinks && !showsChanges && !showsTasks}
          >
            {beside.current === "tasks" && sessionId !== null ? (
              <ChatTasksPanel
                sessionId={sessionId}
                open={showsTasks}
                taskId={props.tasksPanel.taskId}
                atWorkLabel={props.tasksAtWork?.label ?? ""}
                focusView={props.focusView}
                onOpenTask={props.onOpenTask}
                onClose={props.onToggleTasks}
              />
            ) : beside.current === "changes" && changes ? (
              <ChatChangesPanel
                changes={changes}
                onSelect={props.onShowChange}
                onClose={props.onToggleChanges}
                onError={props.onError}
              />
            ) : (
              <ChatLinksPanel
                links={props.links}
                filter={props.linkFilter}
                onFilter={props.onFilterLinks}
                onClose={props.onToggleLinks}
                onError={props.onError}
                open={showsLinks}
              />
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

/** « +2,8 k −217 »: the lines Claude added and removed; a click lists the files. */
function ChangesToggle(props: { changes: ConversationChangesView; on: boolean; onClick: () => void }) {
  const { files, addedLabel, removedLabel } = props.changes;
  const count = tn(files.length, "{0} fichier", "{0} fichiers");
  return (
    <button
      type="button"
      className={cx("mi-chat-links-toggle", props.on && "is-on")}
      aria-pressed={props.on}
      aria-label={[t("Modifications"), count, `${addedLabel} ${removedLabel}`.trim()].filter(Boolean).join(", ")}
      title={props.on ? t("Fermer les modifications") : t("Fichiers modifiés par Claude dans cette conversation")}
      onClick={props.onClick}
    >
      {addedLabel === "" && removedLabel === "" ? count : <ChangeCounts added={addedLabel} removed={removedLabel} />}
    </button>
  );
}

// MARK: - Main

function Main(props: Parameters<typeof ChatPanel>[0] & { older: number | null }) {
  const { selection } = props;
  if (selection.kind === "new") {
    return (
      <EmptyState
        title={t("Que doit faire Claude ?")}
        message={
          props.composer.kind === "new" && props.composer.inMirador
            ? props.sessionsOutlive
              ? t(
                  "Claude Code démarre dans Mirador, dans le projet choisi, avec la demande pour premier message ; la conversation se suit ici. La session continue quand Mirador quitte ou se met à jour.",
                )
              : t(
                  "Claude Code démarre dans Mirador, dans le projet choisi, avec la demande pour premier message ; la conversation se suit ici. La session s’arrête quand Mirador quitte.",
                )
            : t(
                "La demande s’ouvre dans {0}, pré-remplie dans le projet choisi ; l’envoi se fait depuis {0}.",
                props.launchEditor,
              )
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
            toolDescription: null,
            toolMeta: null,
            time: "",
            day: "",
            images: [],
            files: [],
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
        runningLine={props.selected?.state === "running" ? t("Claude travaille…") : null}
        focusView={props.focusView}
        scrollRequest={props.scrollRequest}
        promptStep={props.promptStep}
        isFinding={props.find !== null}
        promptShortcuts={props.shortcuts}
      />
    );
  }
  if (props.isLoadingMessages) {
    return (
      <div className="mi-chat-empty is-reading">
        <Busy />
        <p className="mi-chat-empty-text">{t("Lecture de la conversation…")}</p>
      </div>
    );
  }
  return (
    <EmptyState
      title={t("Aucun message pour l’instant")}
      message={t("Les messages s’affichent ici dès que Claude Code les écrit.")}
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
            {t(
              "L’envoi dans une session ouverte se fait depuis {0} : sous Windows et Linux, Mirador ne colle pas de message dans l’éditeur.",
              props.opensIn,
            )}
          </p>
          <button type="button" className="mi-chat-fill-btn" onClick={props.onOpenInEditor}>
            {t("Ouvrir dans {0}", props.opensIn)}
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
          <p>{t("Session lancée dans un terminal : lecture seule depuis Mirador.")}</p>
        </div>
      );
    case "launched":
      if (props.mode.copy !== null) return <>{props.mode.copy}</>;
      return (
        <div className="mi-chat-info">
          <Busy />
          <p>
            {t(
              "La conversation s’affiche ici dès l’envoi de la demande depuis {0}.",
              props.launched?.editorName ?? t("l’éditeur"),
            )}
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

/**
 * « Nouvelle conversation », the pinned ones (whatever their state: a waiting one shows it by its
 * shape), those waiting for the user, the recent ones, and Claude's usage. A row's right-click:
 * « Renommer… », « Épingler ».
 */
function ConversationList(props: Parameters<typeof ChatPanel>[0] & { naming: SessionNaming }) {
  const { conversations, selection, launched, naming } = props;
  const pinned = conversations.filter((c) => c.pinned);
  const waiting = conversations.filter((c) => c.state === "waiting" && !c.pinned);
  const recent = conversations.filter((c) => c.state !== "waiting" && !c.pinned);
  const row = (conversation: ConversationView) => {
    const isSelected = selection.kind === "session" && selection.sessionId === conversation.sessionId;
    const title = naming.title(conversation.sessionId, conversation.title);
    if (naming.renaming === conversation.sessionId) {
      // A field cannot sit in a button: the row is a plain box while it is renamed.
      return (
        <div key={conversation.sessionId} className={cx("mi-chat-row is-renaming", isSelected && "is-selected")}>
          <span className="mi-chat-row-glyph">
            <StateGlyph state={conversation.state} />
          </span>
          <span className="mi-chat-row-text">
            {naming.field(conversation.sessionId, conversation.title)}
            <span className="mi-chat-row-meta">
              <span className="mi-chat-row-callsign">{conversation.callsign || conversation.workspaceName}</span>
              {conversation.hosted ? <span className="mi-chat-row-host">Mirador</span> : null}
              <span className="mi-chat-row-time">{conversation.timeLabel}</span>
            </span>
          </span>
        </div>
      );
    }
    return (
      <button
        key={conversation.sessionId}
        type="button"
        className={cx("mi-chat-row", isSelected && "is-selected")}
        aria-current={isSelected || undefined}
        title={conversation.lastMessage ?? title}
        aria-label={[
          title,
          ...(conversation.pinned ? [t("épinglée")] : []),
          conversation.workspaceName,
          ...(conversation.hosted ? [t("dans Mirador")] : []),
          conversation.stateLabel,
          conversation.timeLabel,
        ].join(", ")}
        onClick={() => props.onSelect({ kind: "session", sessionId: conversation.sessionId })}
        onContextMenu={(event) => naming.openMenu(event, conversation)}
      >
        <span className="mi-chat-row-glyph">
          <StateGlyph state={conversation.state} />
        </span>
        <span className="mi-chat-row-text">
          <span className="mi-chat-row-head">
            <span className="mi-chat-row-title">{title}</span>
            <SessionMarks pinned={conversation.pinned} bookmarked={conversation.bookmarked} />
          </span>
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
    <nav className="mi-chat-list" aria-label={t("Conversations")}>
      <button
        type="button"
        className={cx("mi-chat-new", selection.kind === "new" && "is-selected")}
        aria-current={selection.kind === "new" || undefined}
        onClick={() => props.onSelect({ kind: "new" })}
      >
        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
        <span>{t("Nouvelle conversation")}</span>
        <KeyCap text={props.newShortcut} />
      </button>
      {conversations.length === 0 && !launched ? (
        <div className="mi-chat-list-empty">
          {props.hasLoadedConversations ? (
            <>
              <p className="mi-chat-list-empty-title">{t("Aucune conversation")}</p>
              <p>{t("Les sessions Claude Code des éditeurs et des terminaux s’affichent ici.")}</p>
            </>
          ) : (
            <Busy />
          )}
        </div>
      ) : (
        <div className="mi-chat-list-scroll">
          {pinned.length > 0 ? (
            <>
              <h3 className="mi-chat-section is-pinned">{t("Épinglées")}</h3>
              {pinned.map(row)}
            </>
          ) : null}
          {waiting.length > 0 ? (
            <>
              <h3 className="mi-chat-section is-signal">{t("En attente")}</h3>
              {waiting.map(row)}
            </>
          ) : null}
          <h3 className="mi-chat-section">{t("Récentes")}</h3>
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
                <span className="mi-chat-row-meta">{launchedPlaceLabel(launched)}</span>
              </span>
            </button>
          ) : null}
          {recent.map(row)}
        </div>
      )}
      {naming.menu}
      {props.usage && props.usage.windows.length > 0 ? (
        <button
          type="button"
          className="mi-chat-usage"
          aria-label={t("Usage de Claude, ouvrir l’usage sur claude.ai")}
          title={t("Ouvrir l’usage sur claude.ai")}
          onClick={() => void api.openLink(props.usage!.pageUrl)}
        >
          {props.usage.windows.map((window) => (
            <div
              key={window.name}
              className="mi-chat-usage-item"
              title={window.detail}
              aria-label={t("{0} : {1}", window.name, window.detail)}
            >
              <div className="mi-chat-usage-line">
                <span>{window.name}</span>
                <span className="mi-chat-usage-value">
                  {window.percentLabel ??
                    (window.usedPercent !== null ? t("{0}\u00a0%", Math.round(window.usedPercent)) : window.detail)}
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
            {t("Réglages › Outils d’IA")}
          </button>
        </div>
      ) : null}
    </nav>
  );
}
