// The Ctrl K chat over the main window (the Mac's `ChatLayer`): a veil over the window (dimmed and
// lightly blurred, only dimmed when the system asks for less transparency), the panel in front,
// sized with the window. Échap, ✕ or a click on the veil closes it; the drafts stay. Ctrl F searches
// the conversation, Alt ↑ and ↓ go from request to request, Ctrl Alt F folds the tools. While open,
// it reads the conversations every 2 s and when the core announces a change, and does what the
// panel asks: launch a new conversation, list files and commands, join files, answer what the
// conversation on screen waits for. A new conversation starts in Mirador, or in an editor with its
// request pre-filled (launch/). Every action follows a click or a key: a session Mirador runs gets
// the message the user typed and sent (↩), and no screen of it is answered without a click. The
// microphone only writes in the field (ChatDictation).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, errorText, performRequest } from "../api";
import type { Confirmation } from "../components/Dialog";
import type {
  AppState,
  ChangedFileView,
  ChatMessageView,
  ChatTarget,
  ComposerInfoView,
  ComposerToken,
  ConversationChangesView,
  ConversationHit,
  ConversationLinksView,
  ConversationView,
  DictationFix,
  HostedSessionView,
  LinkFilter,
  OneOffSettingsView,
  PermissionMode,
  RequestAction,
  RequestView,
  Platform,
  TerminalDialogView,
  WorkspaceChoice,
} from "../types";
import type { LinearIssueTask } from "../linear/types";
import { isCommandKey, shortcutText } from "../state";
import { canChoose, ChatComposerCard, ChatSendButton, ComposeErrorLine } from "./ChatComposer";
import type { ChoiceRoute, ComposerActions, ComposerTools } from "./ChatComposer";
import { findStep, newFind, withHits, type ChatFind } from "./ChatFind";
import { ImagePreviewLayer } from "./ChatImages";
import { ChatPanel, type ComposerMode } from "./ChatPanel";
import { useFocusedConversation } from "./ChatRequests";
import { DictationIssueLine, useDictation } from "./ChatDictation";
import {
  ChatHostedControls,
  ChatHostedStopped,
  ChatTerminalDialogCard,
  HostedModeMenu,
  HostedResumeButton,
  hostedState,
  sessionsOutliveMirador,
  stoppedHostedState,
  type HostedState,
} from "./ChatHosted";
import { launchApi } from "./launch/api";
import { CopyLaunchLine } from "./launch/CopyLaunchLine";
import { LaunchButton } from "./launch/LaunchButton";
import { ProjectChip } from "./launch/ProjectChip";
import { CopyLine, IssueChip, IssueToolsLine, ModeLine } from "./launch/TaskLines";
import { UNCHANGED, type SessionChoice, type TaskDraft } from "./launch/types";
import { useLaunch } from "./launch/useLaunch";
import { useNewTask } from "./launch/useNewTask";
import {
  attachmentId,
  currentModel,
  isChoosable,
  MESSAGE_PAGE,
  moved,
  NEW_DRAFT,
  NEW_SELECTION,
  newPopup,
  offeredModels,
  pagesHolding,
  panelSize,
  rowCount,
  sameModel,
  sameSelection,
  sessionOf,
  storedFocusView,
  storedLinksPanelOpen,
  storeFocusView,
  storeLinksPanelOpen,
  targetKey,
  ULTRACODE,
  type ChatAttachment,
  type ChatOpenRequest,
  type ChatPopup,
  type ChatSelection,
  type LaunchedRequest,
  type PopupKind,
  type PromptStep,
  type ReadingShortcuts,
  type ScrollRequest,
  type TokenRange,
} from "./model";
import { pickerKey, useProjectSuggestion } from "./useProjectSuggestion";
import { useHasTasks, useTasksAtWork } from "./tasks";
import { useSessionTasks } from "../components/TaskProgress";
import { currentLanguage, t } from "../i18n";
import type { Shell } from "../shell";
import { ConversationAlerts } from "../wrapup/SessionNotes";

/** Between two reads while the chat is open. */
const READ_INTERVAL = 2000;
/** Between two reads of why the usage is missing. */
const USAGE_INTERVAL = 30_000;
/** The pause in the typing before a conversation is searched. */
const FIND_DELAY = 150;
const TASKS_CLOSED = { open: false, taskId: null };

/** « Ctrl F », « Alt ↑ »: the keys of the conversation shown. */
function readingShortcuts(platform: Platform | undefined): ReadingShortcuts {
  const alt = platform === "macos" ? "⌥" : "Alt\u2009";
  return {
    find: shortcutText(platform, "F"),
    focusView: platform === "macos" ? "⌃⌥F" : "Ctrl\u2009Alt\u2009F",
    previous: `${alt}↑`,
    next: `${alt}↓`,
  };
}

/** Two reads of the same thing give the same JSON: the view keeps its state (no new render). */
function same(a: unknown, b: unknown): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b);
}

function replaceRange(text: string, range: TokenRange, replacement: string): string {
  if (range.start < 0 || range.end > text.length || range.start > range.end) return text;
  return text.slice(0, range.start) + replacement + text.slice(range.end);
}

export function ChatLayer(props: {
  shell: Shell;
  state: AppState;
  open: boolean;
  /** What opened it (a conversation, a new one in a project), with a counter so the same one re-triggers. */
  request: { value: ChatOpenRequest; count: number } | null;
  onClose: () => void;
  onOpenIntegrations: () => void;
  /** « Clés API » or « Réglages › Dictée », from a dictation that could not start. */
  onOpenSettings?: (fix: DictationFix) => void;
  onToast: (message: string, tone?: "info" | "error") => void;
  /** « Continuer dans Mirador », « Accès complet », a project's commands: asked first. */
  onConfirm: (confirmation: Confirmation) => void;
}) {
  const { state, open, onClose, onToast } = props;
  const [selection, setSelection] = useState<ChatSelection>(NEW_SELECTION);
  const [conversations, setConversations] = useState<ConversationView[]>([]);
  const [hasLoaded, setHasLoaded] = useState(false);
  /** The selected conversation, from the last list; kept when it leaves the list. */
  const [selected, setSelected] = useState<ConversationView | null>(null);
  /** The selected conversation's last messages, oldest first, with how many were asked for. */
  const [messages, setMessages] = useState<{ sessionId: string; list: ChatMessageView[]; limit: number } | null>(null);
  const [messageLimit, setMessageLimit] = useState(MESSAGE_PAGE);
  const [models, setModels] = useState<Record<string, string | null>>({});
  const [links, setLinks] = useState<Record<string, ConversationLinksView>>({});
  const [linksOpen, setLinksOpen] = useState(storedLinksPanelOpen);
  const [linkFilter, setLinkFilter] = useState<LinkFilter>("all");
  /** « Modifications », by session, as last read. */
  const [changes, setChanges] = useState<Record<string, ConversationChangesView>>({});
  /** « Modifications » is open, in the place of « Images et liens »; closed with the conversation. */
  const [changesOpen, setChangesOpen] = useState(false);
  /**
   * « Agents et tâches » is open, in the place of the two others, on its list (`taskId` null) or on
   * one of them. Another conversation shows its list.
   */
  const [tasksPanel, setTasksPanel] = useState<{ open: boolean; taskId: string | null }>(TASKS_CLOSED);
  /** « Rechercher dans la conversation », while its bar is open. */
  const [find, setFind] = useState<ChatFind | null>(null);
  const [focusView, setFocusView] = useState(storedFocusView);
  const [scrollRequest, setScrollRequest] = useState<ScrollRequest | null>(null);
  const [promptStep, setPromptStep] = useState<PromptStep | null>(null);
  const [launched, setLaunched] = useState<LaunchedRequest | null>(null);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  /** The texts pasted in each draft: Claude is told a long one comes from elsewhere, not from the user. */
  const pastedTexts = useRef<Record<string, string[]>>({});
  const [attachments, setAttachments] = useState<Record<string, ChatAttachment[]>>({});
  const [popup, setPopup] = useState<ChatPopup | null>(null);
  const [composeErrors, setComposeErrors] = useState<Record<string, string>>({});
  const [composerInfo, setComposerInfo] = useState<Record<string, ComposerInfoView>>({});
  const [usageMissing, setUsageMissing] = useState<string | null>(null);
  const [focusRequest, setFocusRequest] = useState(0);
  const [picked, setPicked] = useState<number | null>(null);
  /** « Sans workspace » : the new conversation starts in the scratch folder, whatever the suggestion. */
  const [noWorkspace, setNoWorkspace] = useState(false);
  /** The folder and the editor of « Sans workspace », read when it is picked. */
  const [scratch, setScratch] = useState<OneOffSettingsView | null>(null);
  /** Sessions sans éditeur: the sessions Mirador runs or ran in this run, by session. */
  const [hosted, setHosted] = useState<Record<string, HostedSessionView | null>>({});
  /** « API · DeepSeek » for those a previous run of Mirador started, when a key paid. */
  const [accounts, setAccounts] = useState<Record<string, string | null>>({});
  /** A message on its way into a hosted session's terminal. */
  const [hostedSending, setHostedSending] = useState<Record<string, boolean>>({});
  /** « Interrompre », « Arrêter », « Reprendre… » or a screen's button under way. */
  const [hostedBusy, setHostedBusy] = useState<Record<string, boolean>>({});
  /** « Réponse proposée » for a hosted session, by session (null: none). */
  const [replySuggestions, setReplySuggestions] = useState<Record<string, string | null>>({});
  const [viewport, setViewport] = useState(() => ({ width: window.innerWidth, height: window.innerHeight }));

  // What the reads started earlier need now (they outlive the render that started them).
  const latest = useRef({
    selection,
    messageLimit,
    launched,
    conversations,
    messagesSession: null as string | null,
    popup,
    hosted,
    find,
  });
  latest.current.selection = selection;
  latest.current.messageLimit = messageLimit;
  latest.current.launched = launched;
  latest.current.conversations = conversations;
  latest.current.messagesSession = messages?.sessionId ?? null;
  latest.current.popup = popup;
  latest.current.hosted = hosted;
  latest.current.find = find;
  /** Started hosted sends and actions, so that a second click does not start them again. */
  const hostedRunning = useRef({ sending: new Set<string>(), busy: new Set<string>() });
  const reading = useRef(false);
  const readAgain = useRef(false);
  const usageReadAt = useRef(0);
  const usageKnown = useRef(state.usage !== null);
  usageKnown.current = state.usage !== null;

  const sessionId = sessionOf(selection);
  const draftKey = sessionId ?? NEW_DRAFT;
  const focusComposer = useCallback(() => setFocusRequest((n) => n + 1), []);
  const showError = useCallback((key: string, message: string | null) => {
    setComposeErrors((previous) => {
      if (message === null && !(key in previous)) return previous;
      const next = { ...previous };
      if (message === null) delete next[key];
      else next[key] = message;
      return next;
    });
  }, []);
  /** The request waiting for its session or its copy; the reads under way see it at once. */
  const waitFor = useCallback((next: LaunchedRequest | null) => {
    latest.current.launched = next;
    setLaunched(next);
  }, []);

  const select = useCallback(
    (next: ChatSelection) => {
      if (!sameSelection(latest.current.selection, next)) {
        setMessageLimit(MESSAGE_PAGE);
        latest.current.messageLimit = MESSAGE_PAGE;
        setPopup(null);
        setFind(null);
        setChangesOpen(false);
        setTasksPanel((panel) => (panel.taskId === null ? panel : { ...panel, taskId: null }));
      }
      latest.current.selection = next;
      setSelection(next);
      const id = sessionOf(next);
      setSelected(id === null ? null : (latest.current.conversations.find((c) => c.sessionId === id) ?? null));
      // « Nouvelle conversation » again: the launched request is left to the editor. One waiting for
      // its copy stays listed until it goes.
      if (next.kind === "new" && latest.current.launched?.copy === null) waitFor(null);
      setFocusRequest((n) => n + 1);
    },
    [waitFor],
  );

  /**
   * The conversations, the selected one's messages, model and links; read by the core off the main
   * thread. Reads are not stacked: one asked for during another (`again`, after a click) follows it.
   */
  const read = useCallback(
    async (again = true) => {
      if (reading.current) {
        if (again) readAgain.current = true;
        return;
      }
      reading.current = true;
      try {
        do {
          readAgain.current = false;
          // Not gone yet while its copy is prepared: no session to look for.
          const launch = latest.current.launched?.copy === null ? latest.current.launched : null;
          const list = await api
            .conversations(
              launch
                ? {
                    text: launch.text,
                    workspaceId: launch.workspaceId,
                    folder: launch.folder,
                    at: launch.at,
                    known: launch.known,
                  }
                : null,
            )
            .catch(() => null);
          if (list) {
            setConversations((previous) => (same(previous, list.items) ? previous : list.items));
            setHasLoaded(true);
            const current = sessionOf(latest.current.selection);
            const found = current === null ? undefined : list.items.find((c) => c.sessionId === current);
            if (found) setSelected((previous) => (same(previous, found) ? previous : found));
            // The core followed the launch: its session appeared, or it was left unsent.
            if (launch && latest.current.launched === launch && list.launched && list.launched.status !== "waiting") {
              waitFor(null);
              if (latest.current.selection.kind === "launched") {
                select(
                  list.launched.status === "found"
                    ? { kind: "session", sessionId: list.launched.sessionId }
                    : NEW_SELECTION,
                );
              }
            }
          }
          const id = sessionOf(latest.current.selection);
          if (id !== null) {
            // Where the session Mirador runs (or ran) stands: its screen, whether it still runs.
            const conversation = (list?.items ?? latest.current.conversations).find((c) => c.sessionId === id);
            if (latest.current.hosted[id] || conversation?.hosted || conversation?.launchedInMirador) {
              const view = await api.hostedSession(id).catch(() => undefined);
              if (view !== undefined) {
                setHosted((previous) => (same(previous[id], view) ? previous : { ...previous, [id]: view }));
              }
              // One of a previous run: only who pays is known.
              if (view === null) {
                const account = await api.sessionAccountLabel(id).catch(() => null);
                setAccounts((previous) => (previous[id] === account ? previous : { ...previous, [id]: account }));
              }
            }
            const limit = latest.current.messageLimit;
            const fetched = await api.messages(id, limit).catch(() => null);
            if (sessionOf(latest.current.selection) === id) {
              if (fetched) {
                setMessages((previous) =>
                  previous && previous.sessionId === id && previous.limit === limit && same(previous.list, fetched)
                    ? previous
                    : { sessionId: id, list: fetched, limit },
                );
              } else if (latest.current.messagesSession !== id) {
                // Unreadable transcript: the empty state rather than a reading forever.
                setMessages({ sessionId: id, list: [], limit });
              }
            }
            const label = await api.conversationModel(id).catch(() => null);
            setModels((previous) => (previous[id] === label ? previous : { ...previous, [id]: label }));
            const items = await api.links(id).catch(() => null);
            if (items) setLinks((previous) => (same(previous[id], items) ? previous : { ...previous, [id]: items }));
            const edits = await api.changes(id).catch(() => null);
            if (edits) setChanges((previous) => (same(previous[id], edits) ? previous : { ...previous, [id]: edits }));
          }
          const now = Date.now();
          if (!usageKnown.current && now - usageReadAt.current >= USAGE_INTERVAL) {
            usageReadAt.current = now;
            const missing = await api.usageMissingLabel().catch(() => null);
            setUsageMissing(missing);
          }
        } while (readAgain.current);
      } finally {
        reading.current = false;
      }
    },
    [select, waitFor],
  );

  // Every 2 s while open, at once when the selection changes.
  const selectionKey = `${selection.kind}:${sessionId ?? ""}`;
  useEffect(() => {
    if (!open) return undefined;
    void read();
    const timer = window.setInterval(() => void read(false), READ_INTERVAL);
    return () => window.clearInterval(timer);
  }, [open, selectionKey, read]);

  // The core announced a change.
  useEffect(() => {
    if (open) void read(false);
  }, [state.snapshot, open, read]);

  // A conversation shown in the open chat counts as read.
  const shownSessionId = open ? sessionId : null;
  useEffect(() => {
    if (shownSessionId !== null) api.markSessionRead(shownSessionId).catch(() => undefined);
  }, [shownSessionId]);
  // Its requests are answered here while the window is in front: the floating window leaves them out.
  useFocusedConversation(shownSessionId);

  const attachIssue = useRef<(issue: LinearIssueTask) => void>(() => undefined);
  // Opened from elsewhere: a conversation, a new one in a project, or as it was left. A draft goes
  // after what its field holds; the user reads it and sends it.
  useEffect(() => {
    const request = props.request?.value;
    if (!request) return;
    const write = (key: string, draft: string | undefined) => {
      if (!draft) return;
      setDrafts((previous) => {
        const written = (previous[key] ?? "").trimEnd();
        return { ...previous, [key]: written === "" ? draft : `${written}\n\n${draft}` };
      });
    };
    if (request.kind === "conversation") {
      select({ kind: "session", sessionId: request.sessionId });
      write(request.sessionId, request.draft);
    } else if (request.kind === "new") {
      select(NEW_SELECTION);
      write(NEW_DRAFT, request.draft);
      if (request.workspaceId !== null) {
        setPicked(request.workspaceId);
        setNoWorkspace(false);
      }
      if (request.issue) attachIssue.current(request.issue);
    } else {
      setFocusRequest((n) => n + 1);
    }
  }, [props.request, select]);

  // Closed: opened again, the conversation shows without its search, its changes nor its tasks.
  useEffect(() => {
    if (open) return;
    setFind(null);
    setChangesOpen(false);
    setTasksPanel(TASKS_CLOSED);
  }, [open]);

  // « Agents et tâches »: what is at work in the conversation on screen, and whether it has any.
  const tasksAtWork = useTasksAtWork(state, open);
  const sessionAtWork = sessionId === null ? null : (tasksAtWork[sessionId] ?? null);
  const hasTasks = useHasTasks(sessionId, open, sessionAtWork !== null, selected?.state ?? "");
  const openTask = useCallback((taskId: string | null) => setTasksPanel({ open: true, taskId }), []);

  // MARK: Reading the conversation

  /** Scrolls the thread to a message, reading older pages first when it is further up than those read. */
  const jump = useCallback(
    (messageId: string, fromEnd: number, opensTool: boolean) => {
      if (fromEnd > latest.current.messageLimit) {
        const limit = pagesHolding(fromEnd);
        latest.current.messageLimit = limit;
        setMessageLimit(limit);
      }
      setScrollRequest((previous) => ({ messageId, opensTool, serial: (previous?.serial ?? 0) + 1 }));
      void read();
    },
    [read],
  );
  const showHit = useCallback((hit: ConversationHit) => jump(hit.messageId, hit.messagesFromEnd, false), [jump]);

  /** Ctrl F: opens the bar; already open, its field takes the keyboard again. */
  const openFind = useCallback(
    () => setFind((current) => (current ? { ...current, focusRequest: current.focusRequest + 1 } : newFind())),
    [],
  );
  const closeFind = useCallback(() => {
    setFind(null);
    setFocusRequest((n) => n + 1);
  }, []);
  const stepFind = (delta: number) => {
    const hit = find ? findStep(find, delta) : null;
    if (!find || !hit) return;
    setFind({ ...find, current: hit.messageId });
    showHit(hit);
  };
  /** Échap: the search, then the chat. */
  const escape = useCallback(() => {
    if (latest.current.find) closeFind();
    else onClose();
  }, [closeFind, onClose]);

  const goToPrompt = useCallback(
    (delta: number) => setPromptStep((previous) => ({ delta, serial: (previous?.serial ?? 0) + 1 })),
    [],
  );
  const toggleFocusView = useCallback(() => {
    setFocusView((on) => {
      storeFocusView(!on);
      return !on;
    });
  }, []);

  // Searched by the core off the main thread, after a pause in the typing; new words go to their
  // latest match, a message that came meanwhile moves nothing.
  const findWords = open && find ? find.query.trim() : null;
  const newestMessage = messages?.sessionId === sessionId ? messages?.list.at(-1)?.id : undefined;
  useEffect(() => {
    if (findWords === null || sessionId === null) return undefined;
    if (findWords === "") {
      setFind((current) => (current && current.searched !== "" ? withHits(current, [], "") : current));
      return undefined;
    }
    const id = sessionId;
    let alive = true;
    const timer = window.setTimeout(async () => {
      const hits = await api.searchConversation(id, findWords).catch(() => []);
      const current = latest.current.find;
      if (!alive || !current) return;
      const next = withHits(current, hits, findWords);
      setFind(next);
      const hit = current.searched === findWords ? undefined : hits.find((h) => h.messageId === next.current);
      if (hit) showHit(hit);
    }, FIND_DELAY);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [sessionId, findWords, findWords ? newestMessage : undefined, showHit]);

  useEffect(() => {
    const resize = () => setViewport({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);

  // What the keyboard below acts on, as of the last render.
  const keyTargets = useRef<{
    dictating: boolean;
    interruptDictation: () => void;
    interruptHosted: (() => void) | null;
  }>({ dictating: false, interruptDictation: () => undefined, interruptHosted: null });

  // Échap stops a dictation, then closes the list open above the composer, the search, the chat;
  // Ctrl N starts a new one; Ctrl . interrupts Claude in a session Mirador runs. On a conversation:
  // Ctrl F searches it, Alt ↑ and ↓ go to the request above and below (with Ctrl, they are the
  // system's: workspaces in GNOME, the screen on some PCs), Ctrl Alt F is « Vue concentrée ».
  useEffect(() => {
    if (!open) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing) return;
      if (event.key === "Escape") {
        // A popover or a menu over the chat closes on its own first.
        if (document.querySelector(".mi-tokens-pop, .mi-menu")) return;
        event.preventDefault();
        if (keyTargets.current.dictating) keyTargets.current.interruptDictation();
        else if (latest.current.popup) setPopup(null);
        else escape();
      } else if (isCommandKey(event, state.platform) && event.key.toLowerCase() === "n") {
        event.preventDefault();
        select(NEW_SELECTION);
      } else if (isCommandKey(event, state.platform) && event.key === "." && keyTargets.current.interruptHosted) {
        event.preventDefault();
        keyTargets.current.interruptHosted();
      } else if (sessionOf(latest.current.selection) === null) {
        return;
      } else if (isCommandKey(event, state.platform) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        openFind();
      } else if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
        if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
        event.preventDefault();
        goToPrompt(event.key === "ArrowUp" ? -1 : 1);
      } else if (
        // Not AltGr, which some keyboards send as Ctrl Alt: it types a character.
        event.ctrlKey &&
        event.altKey &&
        !event.getModifierState("AltGraph") &&
        event.key.toLowerCase() === "f"
      ) {
        event.preventDefault();
        toggleFocusView();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, escape, select, openFind, goToPrompt, toggleFocusView, state.platform]);

  // MARK: The new conversation

  const draft = drafts[draftKey] ?? "";
  const newDraft = drafts[NEW_DRAFT] ?? "";
  const suggested = useProjectSuggestion(newDraft, picked, state.workspaces, pickerKey(state.settings));
  // « Sans workspace » chosen: no project selected.
  const pick = noWorkspace ? { ...suggested, selected: null } : suggested;
  const workspaceOf = (id: number | null) => (id === null ? undefined : state.workspaces.find((w) => w.id === id));
  /** What the user picked for it: Mirador or an editor, a copy, a permission mode, a model. */
  const task = useNewTask({ open, active: open && selection.kind === "new", workspaceId: pick.selected });
  const launchEditor =
    task.editor?.name ??
    (noWorkspace ? scratch?.editorName : workspaceOf(pick.selected)?.launchEditorName) ??
    state.editorLabel;

  useEffect(() => {
    if (!noWorkspace) return undefined;
    let alive = true;
    api
      .oneOffSettings()
      .then((settings) => {
        if (alive) setScratch(settings);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [noWorkspace]);

  /** Where the composer's message goes: the session, or the new conversation's project or scratch folder. */
  const composerTarget: ChatTarget | null =
    selection.kind === "session"
      ? { kind: "session", sessionId: selection.sessionId }
      : selection.kind === "new" && noWorkspace
        ? { kind: "scratch" }
        : selection.kind === "new" && pick.selected !== null
          ? { kind: "workspace", workspaceId: pick.selected }
          : null;
  /** A project is known, as of now: a pick in the list counts before the next render. */
  const hasTarget = useRef(false);
  hasTarget.current = composerTarget !== null;
  /** The models and efforts do not depend on the project: a new conversation shows them before one is chosen. */
  const infoTarget: ChatTarget | null =
    selection.kind === "new"
      ? noWorkspace
        ? { kind: "scratch" }
        : { kind: "workspace", workspaceId: pick.selected ?? -1 }
      : composerTarget;
  const infoKey = infoTarget ? targetKey(infoTarget) : null;
  // Its labels and help are the core's words: asked again in a new language, the old ones shown meanwhile.
  const language = currentLanguage();

  // Only the new conversation and a session Mirador runs have a composer here (see `ComposerMode`).
  const runsHere = sessionId !== null && hosted[sessionId]?.running === true;
  useEffect(() => {
    if (!open || (selection.kind !== "new" && !runsHere) || !infoTarget || !infoKey) return undefined;
    let alive = true;
    api
      .composerInfo(infoTarget)
      .then((info) => {
        if (alive)
          setComposerInfo((previous) => (same(previous[infoKey], info) ? previous : { ...previous, [infoKey]: info }));
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
    // `infoTarget` is rebuilt at each render; its key says when it changed.
  }, [open, selection.kind, infoKey, runsHere, language]);

  const info = infoKey ? (composerInfo[infoKey] ?? null) : null;
  /** The models and the efforts picked for sessions Mirador runs, on their way into their terminals. */
  const [livePicks, setLivePicks] = useState<Record<string, SessionChoice>>({});
  const liveChanges = useRef(new Map<string, Promise<string | null>>());
  /** A new conversation in Mirador starts with the model and the effort picked here; a session it runs takes them at once. */
  const choiceRoute = ((): ChoiceRoute => {
    if (selection.kind === "new") return task.place === "mirador" ? "launch" : "unavailable";
    if (sessionId === null || !runsHere || !info?.modelAndEffort) return "unavailable";
    return selected?.state === "waiting" || hosted[sessionId]?.dialog ? "afterAnswer" : "live";
  })();
  const launches = choiceRoute === "launch";
  const choice: SessionChoice =
    selection.kind === "new" ? task.choice : (sessionId !== null && livePicks[sessionId]) || UNCHANGED;

  /** The list a button or a command opens; `@` before a project is chosen: the projects first. */
  const openList = (kind: PopupKind, query = "", token: TokenRange | null = null): ChatPopup => {
    if (kind === "files" && !hasTarget.current) {
      const found = new Set(pick.choices.map((c) => c.id));
      const projects: WorkspaceChoice[] = [...pick.choices, ...pick.all.filter((c) => !found.has(c.id))];
      return { ...newPopup("projects", query, token), projects, hasLoaded: true };
    }
    const next = newPopup(kind, query, token);
    if (!canChoose(choiceRoute) || !info) return next;
    if (kind === "model") {
      const models = offeredModels(info, launches);
      const current = currentModel(info, choice, launches);
      const selected = models.findIndex((model) => sameModel(model, current));
      return { ...next, models, selected: Math.max(0, selected) };
    }
    if (kind === "effort") {
      const options = info.efforts.map((e) => e.level);
      const selected = Math.max(0, options.indexOf(choice.effort ?? info.currentEffort ?? ""));
      return { ...next, options: [...options, ULTRACODE], selected };
    }
    return next;
  };

  // The open list's rows, for what was typed, after a pause in the typing.
  const listTarget = composerTarget ?? infoTarget;
  const popupKey =
    popup && (popup.kind === "files" || popup.kind === "commands") && listTarget
      ? `${popup.kind}|${popup.query}|${targetKey(listTarget)}`
      : null;
  useEffect(() => {
    if (!popupKey || !popup || !listTarget) return undefined;
    const { kind, query } = popup;
    const target = listTarget;
    let alive = true;
    const timer = window.setTimeout(async () => {
      const settle = (next: ChatPopup): ChatPopup => {
        const loaded = { ...next, hasLoaded: true };
        return isChoosable(loaded, loaded.selected) ? loaded : { ...loaded, selected: moved(loaded, 1) };
      };
      if (kind === "files") {
        const files = await api.chatFiles(target, query).catch(() => []);
        if (alive) setPopup((current) => (current?.kind === "files" ? settle({ ...current, files }) : current));
      } else {
        const commands = await api.chatCommands(target, query).catch(() => []);
        if (alive) setPopup((current) => (current?.kind === "commands" ? settle({ ...current, commands }) : current));
      }
    }, 60);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
    // The key holds the kind, the query and the target.
  }, [popupKey]);

  const setDraft = (key: string, text: string) => {
    setDrafts((previous) => ({ ...previous, [key]: text }));
    showError(key, null);
  };

  // « Dictée » : in the composer on screen (the new conversation's, or a session Mirador runs).
  const draftsNow = useRef(drafts);
  draftsNow.current = drafts;
  const dictation = useDictation({
    draftKey,
    shown: open && (selection.kind === "new" || runsHere),
    platform: state.platform,
    getDraft: (key) => draftsNow.current[key] ?? "",
    setDraft: (key, text) => {
      draftsNow.current = { ...draftsNow.current, [key]: text };
      setDraft(key, text);
    },
  });
  /** Typed by the user: the dictation's message under the field goes. */
  const typeDraft = (key: string, text: string) => {
    setDraft(key, text);
    if (dictation.issue) dictation.clearIssue();
  };
  // Another conversation: the dictation's message was for the one left.
  const clearDictationIssue = dictation.clearIssue;
  useEffect(() => {
    clearDictationIssue();
    // Once per selection.
  }, [selectionKey]);
  // The keychain is read once, before the first click on the microphone (`dictation_setup`).
  const warmed = useRef(false);
  useEffect(() => {
    if (!open || warmed.current) return;
    warmed.current = true;
    api.dictationSetup().catch(() => undefined);
  }, [open]);

  const attach = (items: ChatAttachment[], key: string) => {
    if (items.length === 0) return;
    setAttachments((previous) => {
      const list = [...(previous[key] ?? [])];
      for (const item of items) if (!list.some((a) => a.path === item.path)) list.push(item);
      return { ...previous, [key]: list };
    });
    showError(key, null);
  };

  /** The word under the caret: `@…` opens the files, `/…` at the start the commands; elsewhere the typed list closes. */
  const receiveToken = (token: ComposerToken | null, fromEdit: boolean) => {
    if (!token) {
      setPopup((current) => (current && (current.token !== null || fromEdit) ? null : current));
      return;
    }
    const kind: PopupKind = token.kind === "command" ? "commands" : hasTarget.current ? "files" : "projects";
    const range = { start: token.start, end: token.end };
    setPopup((current) => {
      if (current && current.kind === kind) {
        if (current.query !== token.query)
          // The projects stay as they are: what is typed is the file's name.
          return kind === "projects"
            ? { ...current, query: token.query, token: range }
            : { ...current, query: token.query, selected: 0, hasLoaded: false, token: range };
        if (current.token?.start === range.start && current.token?.end === range.end) return current;
        return { ...current, token: range };
      }
      return openList(kind === "commands" ? "commands" : "files", token.query, range);
    });
  };

  /** ↩, Tab or a click in the list: a file becomes a chip (its typed `@…` goes), a command takes the head of the message. */
  const choose = (index: number | null) => {
    if (!popup) return;
    const row = index ?? popup.selected;
    if (!isChoosable(popup, row)) {
      // Nothing to choose (no match, what is only shown): ↩ closes the list; the next one sends.
      if (rowCount(popup) === 0) setPopup(null);
      return;
    }
    if (popup.kind === "projects") {
      setPicked(popup.projects[row].id);
      setNoWorkspace(false);
      hasTarget.current = true;
      setPopup(newPopup("files", popup.query, popup.token));
      return;
    }
    if (popup.kind === "model") {
      const { alias, account } = popup.models[row];
      if (choiceRoute === "live") changeLive({ model: alias, account });
      else task.choose({ model: alias, account });
    } else if (popup.kind === "effort") {
      const level = popup.options[row];
      const ultracode = !(choice.ultracode ?? info?.ultracode ?? false);
      if (choiceRoute === "live") changeLive(level === ULTRACODE ? { ultracode } : { effort: level });
      else if (level === ULTRACODE) task.choose({ ultracode: ultracode || null });
      else task.choose({ effort: level });
    } else if (popup.kind === "files") {
      const file = popup.files[row];
      if (popup.token) setDraft(draftKey, replaceRange(draft, popup.token, ""));
      attach([{ id: attachmentId(), kind: "mention", path: file.path, name: file.path }], draftKey);
    } else if (popup.kind === "commands") {
      const name = popup.commands[row].name;
      if (name === "/model" || name === "/effort") {
        // Mirador's own list, rather than a command that opens one in the editor.
        if (popup.token) setDraft(draftKey, replaceRange(draft, popup.token, ""));
        setPopup(openList(name === "/model" ? "model" : "effort"));
        return;
      }
      if (popup.token) {
        const spaced = draft.charAt(popup.token.end) === " ";
        setDraft(draftKey, replaceRange(draft, popup.token, spaced ? name : `${name} `));
      } else {
        // Opened with its button: the command goes first, replacing one already there.
        const rest = draft.startsWith("/") ? draft.replace(/^\S*/, "").replace(/^ +/, "") : draft;
        setDraft(draftKey, rest === "" ? `${name} ` : `${name} ${rest}`);
      }
    }
    setPopup(null);
    focusComposer();
  };

  const composerActions: ComposerActions = {
    token: receiveToken,
    openPopup: (kind) => {
      setPopup(openList(kind));
      focusComposer();
    },
    closePopup: () => setPopup(null),
    movePopup: (delta) => setPopup((current) => (current ? { ...current, selected: moved(current, delta) } : current)),
    choose,
    attachFiles: (files) => {
      const key = draftKey;
      void Promise.allSettled(files.map((file) => api.saveAttachment(file))).then((results) => {
        const items: ChatAttachment[] = [];
        let failure: string | null = null;
        for (const result of results) {
          if (result.status === "fulfilled") items.push({ id: attachmentId(), ...result.value });
          else failure ??= errorText(result.reason);
        }
        attach(items, key);
        if (failure) showError(key, failure);
      });
    },
    pasted: (text) => {
      // A few words are the user's own, wherever they were copied.
      if (!text.includes("\n") && text.length <= 200) return;
      pastedTexts.current[draftKey] = [...(pastedTexts.current[draftKey] ?? []), text].slice(-20);
    },
    attachPaths: (paths) => {
      const key = draftKey;
      api
        .inspectAttachments(paths)
        .then((items) =>
          attach(
            items.map((item) => ({ id: attachmentId(), ...item })),
            key,
          ),
        )
        .catch((error) => showError(key, errorText(error)));
    },
    removeAttachment: (id) =>
      setAttachments((previous) => ({
        ...previous,
        [draftKey]: (previous[draftKey] ?? []).filter((a) => a.id !== id),
      })),
  };

  const newAttachments = attachments[NEW_DRAFT] ?? [];
  attachIssue.current = task.attachIssue;
  const { launching, canLaunch, launch, copyActions } = useLaunch({
    task,
    draft: { text: newDraft, attachments: newAttachments, workspaceId: pick.selected, picks: task.picks },
    suggestedId: pick.suggested,
    isComplete:
      (noWorkspace || pick.selected !== null) &&
      (newDraft.trim() !== "" || newAttachments.length > 0) &&
      (!task.folder.isolated || task.copy !== null),
    projectName: workspaceOf(pick.selected)?.name ?? (noWorkspace ? t("Sans workspace") : ""),
    scratchFolder: async () => (scratch ?? (await api.oneOffSettings().catch(() => null)))?.scratchFolder ?? null,
    known: () => latest.current.conversations.map((c) => c.sessionId),
    launched: () => latest.current.launched,
    setLaunched: waitFor,
    showLaunched: () => select({ kind: "launched" }),
    showSession: async (id, ifShown = false) => {
      const view = await api.hostedSession(id).catch(() => null);
      setHosted((previous) => ({ ...previous, [id]: view }));
      latest.current.hosted = { ...latest.current.hosted, [id]: view };
      if (ifShown) waitFor(null);
      if (!ifShown || latest.current.selection.kind === "launched") select({ kind: "session", sessionId: id });
      void read();
    },
    clear: () => {
      setAttachments((previous) => ({ ...previous, [NEW_DRAFT]: [] }));
      setDraft(NEW_DRAFT, "");
      setPicked(null);
      setNoWorkspace(false);
      task.reset();
    },
    giveBack: (back: TaskDraft) => {
      select(NEW_SELECTION);
      const written = (draftsNow.current[NEW_DRAFT] ?? "").trimEnd();
      attach(back.attachments, NEW_DRAFT);
      if (written !== "") {
        setDraft(NEW_DRAFT, back.text === "" ? written : `${written}\n\n${back.text}`);
        return;
      }
      setDraft(NEW_DRAFT, back.text);
      setPicked(back.workspaceId);
      setNoWorkspace(back.workspaceId === null);
      task.restore(back.picks);
    },
    setError: (message) => showError(NEW_DRAFT, message),
    confirm: props.onConfirm,
    toast: onToast,
  });
  /** A pick in the field's lists: what was wrong may not be any more, and the keyboard goes back. */
  const pickedForTask = () => {
    showError(NEW_DRAFT, null);
    focusComposer();
  };
  /** « Réglage » of the copies: the file opens in the project's editor, made first when missing. */
  const openCopySettings = (repository: string, personal: boolean) => {
    if (pick.selected === null) return;
    launchApi
      .openCopySettings(pick.selected, repository, personal)
      .then(() => task.readSettings(repository))
      .catch((error) => showError(NEW_DRAFT, errorText(error)));
  };

  // MARK: Sessions sans éditeur

  /**
   * The model, the effort or Ultracode picked for the session Mirador runs, written into its terminal
   * at once, even while Claude works. One at a time; the button shows the pick meanwhile.
   */
  const changeLive = (picked: Partial<SessionChoice>) => {
    if (sessionId === null) return;
    const id = sessionId;
    const target: ChatTarget = { kind: "session", sessionId: id };
    setLivePicks((previous) => ({ ...previous, [id]: { ...(previous[id] ?? UNCHANGED), ...picked } }));
    const change: Promise<string | null> = (liveChanges.current.get(id) ?? Promise.resolve(null)).then(async () => {
      const failure = await launchApi
        .changeHostedChoice(id, { ...UNCHANGED, ...picked })
        .then(() => null)
        .catch(errorText);
      const now = await api.composerInfo(target).catch(() => null);
      if (now) setComposerInfo((previous) => ({ ...previous, [targetKey(target)]: now }));
      if (liveChanges.current.get(id) === change) {
        liveChanges.current.delete(id);
        setLivePicks((previous) => {
          const next = { ...previous };
          delete next[id];
          return next;
        });
      }
      if (failure) onToast(failure, "error");
      return failure;
    });
    liveChanges.current.set(id, change);
  };

  /**
   * ↩ in a session Mirador runs: put together by the core (files as `@path`), then written into
   * its terminal (typed, then Enter). Only what the user typed, and only on ↩ or a click.
   */
  const sendToHosted = async (id: string) => {
    const sending = hostedRunning.current.sending;
    if (sending.has(id) || hosted[id]?.dialog) return;
    const text = (drafts[id] ?? "").trim();
    const files = attachments[id] ?? [];
    if (text === "" && files.length === 0) return;
    const mentions = files.filter((a) => a.kind === "mention").map((a) => a.path);
    const joined = files.filter((a) => a.kind !== "mention").map((a) => a.path);
    sending.add(id);
    setHostedSending((previous) => ({ ...previous, [id]: true }));
    showError(id, null);
    try {
      const message =
        files.length > 0 ? await api.composeMessage({ kind: "session", sessionId: id }, text, mentions, joined) : text;
      // The message goes with the model just picked, or waits for another ↩.
      const failure = await liveChanges.current.get(id);
      if (failure) return showError(id, failure);
      await api.sendToHosted(id, message, pastedTexts.current[id] ?? []);
      delete pastedTexts.current[id];
      setDraft(id, "");
      setAttachments((previous) => ({ ...previous, [id]: [] }));
      setReplySuggestions((previous) => ({ ...previous, [id]: null }));
    } catch (error) {
      showError(id, errorText(error));
    } finally {
      sending.delete(id);
      setHostedSending((previous) => {
        const next = { ...previous };
        delete next[id];
        return next;
      });
      void read();
    }
  };

  /** A hosted session's button, run by the core off the main thread, then a read; its error in a toast. */
  const hostedAction = (id: string, call: () => Promise<unknown>, success?: string) => {
    const busy = hostedRunning.current.busy;
    if (busy.has(id)) return;
    busy.add(id);
    setHostedBusy((previous) => ({ ...previous, [id]: true }));
    call()
      .then(() => {
        if (success) onToast(success);
      })
      .catch((error) => onToast(errorText(error), "error"))
      .finally(() => {
        busy.delete(id);
        setHostedBusy((previous) => {
          const next = { ...previous };
          delete next[id];
          return next;
        });
        void read();
      });
  };
  const interruptHosted = (id: string) => hostedAction(id, () => api.interruptHosted(id));
  const stopHosted = (id: string) => hostedAction(id, () => api.stopHosted(id));
  /** Another permission mode. Its button shows it; « Accès complet » started Claude Code again: that is said. */
  const changeHostedMode = (id: string, mode: PermissionMode) => {
    const label = task.modes.find((m) => m.mode === mode)?.label ?? "";
    const change = () =>
      hostedAction(
        id,
        () => launchApi.changeHostedMode(id, mode),
        mode === "fullAccess" ? t("La session continue : {0}.", label) : undefined,
      );
    if (mode !== "fullAccess") return change();
    launchApi
      .hostedFullAccessNotice(id)
      .then((notice) =>
        props.onConfirm({
          title: t("Passer cette session en accès complet ?"),
          message: notice,
          action: t("Passer en accès complet"),
          destructive: true,
          run: change,
        }),
      )
      .catch((error) => onToast(errorText(error), "error"));
  };
  const answerHosted = (id: string, dialog: TerminalDialogView, index: number) =>
    hostedAction(id, () => api.answerHostedDialog(id, dialog.id, index));

  /**
   * ↩ or the send button. While dictating, the words heard are not in the draft yet: it stops the
   * recording, and the next one sends.
   */
  const submit = () => {
    if (dictation.holdsField) {
      if (dictation.phase.kind === "recording") dictation.interrupt();
      return;
    }
    if (selection.kind === "new") {
      launch();
    } else if (sessionId !== null && runsHere) {
      void sendToHosted(sessionId);
    }
  };

  keyTargets.current = {
    dictating: dictation.phase.kind === "preparing" || dictation.phase.kind === "recording",
    interruptDictation: dictation.interrupt,
    interruptHosted: open && sessionId !== null && runsHere ? () => interruptHosted(sessionId) : null,
  };

  // MARK: What the panel shows

  const tools: ComposerTools = {
    info,
    attachments: attachments[draftKey] ?? [],
    popup,
    // Before a project is chosen, the files wait with the draft and go with the request.
    canAttach: selection.kind === "new" || composerTarget !== null,
    choice,
    choiceRoute,
  };

  const session = sessionId === null ? undefined : state.snapshot.sessions.find((s) => s.sessionId === sessionId);
  const opensIn = session?.opensIn ?? t("l’éditeur");
  // « En cours » of the STATUS.md sections this session writes (the core chooses).
  const taskWorkspace =
    selected?.workspaceId == null ? null : (state.workspaces.find((w) => w.id === selected.workspaceId) ?? null);
  const tasks = useSessionTasks(taskWorkspace, selected?.sessionId ?? null, selected?.folder ?? null);
  /** What the conversation on screen waits for: answered in the chat, as in Claude Code. */
  const requests = useMemo(
    // Its terminal's screen shows on its own card, read with the session (`hosted`), at once.
    () =>
      sessionId === null
        ? []
        : state.snapshot.pending.filter((r) => r.sessionId === sessionId && r.kind !== "terminal"),
    [state.snapshot.pending, sessionId],
  );
  const onRequest = (request: RequestView, action: RequestAction) => {
    performRequest(request, action).catch((error) => onToast(errorText(error), "error"));
  };

  const shownMessages = useMemo(
    () => (sessionId !== null && messages?.sessionId === sessionId ? messages.list : []),
    [messages, sessionId],
  );

  // « Réponse proposée » for a session Mirador runs: asked when its conversation opens and when
  // Claude's turn ends (the Mac's `replySuggestionKey`); shown while the turn is over.
  const lastMessageId = shownMessages.length > 0 ? shownMessages[shownMessages.length - 1].id : "";
  const replyKey =
    open && runsHere && sessionId !== null && messages?.sessionId === sessionId && selected?.sessionId === sessionId
      ? `${sessionId}|${lastMessageId}|${selected.state}|${language}`
      : null;
  useEffect(() => {
    if (!replyKey || sessionId === null) return undefined;
    const id = sessionId;
    let alive = true;
    api
      .replySuggestion(id)
      .then((text) => {
        if (alive) setReplySuggestions((previous) => (previous[id] === text ? previous : { ...previous, [id]: text }));
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
    // The key holds the session, its last message, its state and the language (« Vas-y »).
  }, [replyKey]);
  const replySuggestion =
    sessionId !== null &&
    selected?.sessionId === sessionId &&
    (selected.state === "review" || selected.state === "idle")
      ? (replySuggestions[sessionId] ?? null)
      : null;

  /** A session Mirador runs, or ran and the editor has not taken back since (the Mac's `hostedState`). */
  const hostedNow: HostedState | null = (() => {
    if (sessionId === null) return null;
    const busy = hostedBusy[sessionId] === true;
    const view = hosted[sessionId];
    if (view?.running) return hostedState(view, hostedSending[sessionId] === true, busy);
    if (!selected || selected.sessionId !== sessionId || !selected.launchedInMirador || selected.inEditor) return null;
    return view ? hostedState(view, false, busy) : stoppedHostedState(opensIn, accounts[sessionId] ?? null, busy);
  })();
  const resumeHosted = (id: string) => {
    const editorName = hosted[id]?.editorName ?? session?.opensIn ?? t("L’éditeur");
    const resume = () =>
      hostedAction(id, () => api.resumeHostedInEditor(id), t("{0} s’ouvre sur la conversation.", editorName));
    // Stopping it here ends Claude's turn: asked first while it works (the Mac's alert).
    if (hosted[id]?.running && selected?.sessionId === id && selected.state === "running") {
      props.onConfirm({
        title: t("Reprendre dans {0} maintenant ?", editorName),
        message: t(
          "Claude travaille encore : arrêter la session dans Mirador interrompt son tour. La conversation reprend ensuite dans {0}.",
          editorName,
        ),
        action: t("Interrompre et reprendre"),
        destructive: true,
        run: resume,
      });
    } else {
      resume();
    }
  };
  /** « Continuer dans Mirador » : the editor's tab stops, the conversation goes on here. */
  const continueInMirador = (id: string) => {
    const editorName = session?.opensIn ?? t("l’éditeur");
    props.onConfirm({
      title: t("Continuer dans Mirador ?"),
      message: sessionsOutliveMirador(state.platform)
        ? t(
            "Claude Code s’arrête dans l’onglet de {0} et reprend la même conversation ici, où elle se suit et se poursuit. « Reprendre dans {1} » la lui rend. Elle continue quand Mirador quitte.",
            editorName,
            editorName,
          )
        : t(
            "Claude Code s’arrête dans l’onglet de {0} et reprend la même conversation ici, où elle se suit et se poursuit. « Reprendre dans {1} » la lui rend. Elle s’arrête quand Mirador quitte.",
            editorName,
            editorName,
          ),
      action: t("Continuer dans Mirador"),
      destructive: false,
      run: () => hostedAction(id, () => api.continueInMirador(id), t("La conversation continue dans Mirador.")),
    });
  };

  /** The dictation, for the composer of `key`: the caret only for its own draft. */
  const dictationFor = (key: string) => ({
    ...dictation,
    caret: dictation.caret?.key === key ? dictation.caret : null,
  });
  const dictationIssue = dictation.issue ? (
    <DictationIssueLine
      issue={dictation.issue}
      onFix={(fix) => {
        dictation.clearIssue();
        onClose();
        props.onOpenSettings?.(fix);
      }}
    />
  ) : null;

  /** The composer of a session Mirador runs (it writes into its terminal), or « Reprendre dans ». */
  const hostedComposer = (id: string, now: HostedState): ComposerMode => {
    if (!now.running) {
      return {
        kind: "hosted",
        composer: (
          <ChatHostedStopped
            state={now}
            onContinue={() =>
              hostedAction(id, () => api.continueInMirador(id), t("La conversation continue dans Mirador."))
            }
            onResume={() => resumeHosted(id)}
          />
        ),
        dialog: null,
        headerAction: null,
      };
    }
    const dialog = now.dialog;
    const text = drafts[id] ?? "";
    const hasContent = text.trim() !== "" || (attachments[id] ?? []).length > 0;
    return {
      kind: "hosted",
      composer: (
        <div className="mi-chat-new-composer">
          <ChatComposerCard
            text={text}
            onText={(value) => typeDraft(id, value)}
            placeholder={
              dialog
                ? t("Claude Code attend d’abord un choix, ci-dessus")
                : t("Message à Claude, @ pour un fichier, / pour une commande")
            }
            suggestion={dialog ? null : replySuggestion}
            focusRequest={focusRequest}
            editable={!now.sending}
            tools={tools}
            actions={composerActions}
            onSubmit={submit}
            onEscape={escape}
            dictation={dictationFor(id)}
            send={
              <ChatSendButton
                help={t("Écrire dans la session lancée dans Mirador (↩)")}
                enabled={hasContent && !dialog}
                sending={now.sending}
                onClick={submit}
              />
            }
          />
          <ChatHostedControls
            state={now}
            mode={
              task.modes.length > 0 && session ? (
                <HostedModeMenu
                  mode={session.mode}
                  label={session.modeLabel}
                  options={task.modes}
                  working={selected?.state === "running"}
                  locked={now.busy || dialog !== null || selected?.state === "waiting"}
                  onChoose={(mode) => changeHostedMode(id, mode)}
                />
              ) : null
            }
            interruptShortcut={shortcutText(state.platform, ".")}
            onInterrupt={() => interruptHosted(id)}
            onStop={() => stopHosted(id)}
          />
          {composeErrors[id] ? <ComposeErrorLine text={composeErrors[id]} /> : null}
          {dictationIssue}
        </div>
      ),
      dialog: dialog ? (
        <ChatTerminalDialogCard
          dialog={dialog}
          callsign={selected?.callsign || selected?.workspaceName || "Claude"}
          busy={now.busy}
          onAnswer={(index) => answerHosted(id, dialog, index)}
          onStop={() => stopHosted(id)}
        />
      ) : null,
      headerAction: <HostedResumeButton state={now} onResume={() => resumeHosted(id)} />,
    };
  };

  const launchFolder = noWorkspace
    ? (scratch?.scratchFolder ?? t("le dossier libre"))
    : task.folder.isolated
      ? t("une copie de ce projet")
      : t("ce projet");
  const launchHelp = launches
    ? t("Claude Code démarre dans {0}, sans éditeur, la demande pour premier message (↩)", launchFolder)
    : t("{0} s’ouvre dans {1}, avec la demande pré-remplie (↩)", launchEditor, launchFolder);

  const composer: ComposerMode =
    selection.kind === "new"
      ? {
          kind: "new",
          inMirador: launches,
          composer: (
            <div className="mi-chat-new-composer">
              <ChatComposerCard
                text={newDraft}
                onText={(text) => typeDraft(NEW_DRAFT, text)}
                placeholder={t("Que doit faire Claude ? @ pour un fichier, / pour une commande")}
                focusRequest={focusRequest}
                editable={!launching}
                tools={tools}
                actions={composerActions}
                onSubmit={submit}
                onEscape={escape}
                dictation={dictationFor(NEW_DRAFT)}
                leadingChip={
                  task.issue ? <IssueChip issue={task.issue} onRemove={() => task.attachIssue(null)} /> : null
                }
                accessory={
                  <ProjectChip
                    pick={pick}
                    noWorkspace={noWorkspace}
                    noWorkspaceFolder={scratch?.scratchFolder ?? null}
                    inCopy={task.folder.isolated}
                    disabled={launching}
                    onPick={(id) => {
                      setPicked(id);
                      setNoWorkspace(false);
                      pickedForTask();
                    }}
                    onPickNoWorkspace={() => {
                      setNoWorkspace(true);
                      pickedForTask();
                    }}
                  />
                }
                send={
                  <LaunchButton
                    task={task}
                    editorName={launchEditor}
                    hasProject={pick.selected !== null}
                    help={launchHelp}
                    enabled={canLaunch}
                    sending={launching}
                    onLaunch={submit}
                    onPicked={pickedForTask}
                  />
                }
              />
              {task.folder.isolated ? (
                <CopyLine
                  task={task}
                  projectName={workspaceOf(pick.selected)?.name ?? ""}
                  onOpenSettings={openCopySettings}
                />
              ) : null}
              {task.mode ? (
                <ModeLine option={task.mode} inCopy={task.folder.isolated} onReset={() => task.chooseMode(null)} />
              ) : null}
              {task.missingIssueTools ? <IssueToolsLine tools={task.missingIssueTools} /> : null}
              {composeErrors[NEW_DRAFT] ? <ComposeErrorLine text={composeErrors[NEW_DRAFT]} /> : null}
              {dictationIssue}
            </div>
          ),
        }
      : selection.kind === "launched"
        ? {
            kind: "launched",
            copy: launched?.copy ? <CopyLaunchLine copy={launched.copy} actions={copyActions} /> : null,
          }
        : sessionId !== null && hostedNow
          ? hostedComposer(sessionId, hostedNow)
          : selected?.inEditor
            ? { kind: "followUpOff" }
            : { kind: "terminal" };

  // The core gave as many messages as asked: older ones may be left. Judged on the list read, so
  // it holds while the next page is being read.
  const canLoadOlder = messages !== null && shownMessages.length > 0 && shownMessages.length >= messages.limit;
  const size = panelSize(viewport.width, viewport.height);
  const shortcuts = readingShortcuts(state.platform);

  if (!open) return null;

  return (
    <div className="mi-chat-layer">
      <div className="mi-chat-veil" aria-hidden="true" onMouseDown={onClose} />
      <div className="mi-chat-frame" style={{ width: size.width, height: size.height }}>
        <ChatPanel
          notes={<ConversationAlerts shell={props.shell} sessionId={sessionId} />}
          conversations={conversations}
          hasLoadedConversations={hasLoaded}
          selection={selection}
          selected={selected}
          launched={launched}
          messages={shownMessages}
          isLoadingMessages={sessionId !== null && messages?.sessionId !== sessionId}
          usage={state.usage}
          usageMissing={usageMissing}
          modelLabel={sessionId === null ? null : (models[sessionId] ?? null)}
          tokens={session?.tokens ?? null}
          tasks={tasks}
          opensIn={opensIn}
          launchEditor={launchEditor}
          sessionsOutlive={sessionsOutliveMirador(state.platform)}
          canLoadOlder={canLoadOlder}
          onLoadOlder={() => {
            // One page at a time: the next once this one is read.
            if (!canLoadOlder || messageLimit > (messages?.limit ?? 0)) return;
            const next = messageLimit + MESSAGE_PAGE;
            setMessageLimit(next);
            latest.current.messageLimit = next;
            void read();
          }}
          composer={composer}
          links={sessionId === null ? null : (links[sessionId] ?? null)}
          linksOpen={linksOpen}
          linkFilter={linkFilter}
          changes={sessionId === null ? null : (changes[sessionId] ?? null)}
          changesOpen={changesOpen}
          hasTasks={hasTasks}
          tasksAtWork={sessionAtWork}
          tasksPanel={tasksPanel}
          find={find}
          focusView={focusView}
          scrollRequest={scrollRequest}
          promptStep={promptStep}
          shortcuts={shortcuts}
          requests={requests}
          onRequest={onRequest}
          newShortcut={shortcutText(state.platform, "N")}
          onSelect={select}
          onOpenInEditor={(id) => api.openSession(id).catch((error) => onToast(errorText(error), "error"))}
          onContinueInMirador={continueInMirador}
          continuing={sessionId !== null && hostedBusy[sessionId] === true}
          onOpenIntegrations={() => {
            onClose();
            props.onOpenIntegrations();
          }}
          onClose={onClose}
          onToggleLinks={() => {
            // Behind « Modifications » or « Agents et tâches », it comes back in front rather than closing.
            const opens = changesOpen || tasksPanel.open || !linksOpen;
            setChangesOpen(false);
            setTasksPanel(TASKS_CLOSED);
            storeLinksPanelOpen(opens);
            setLinksOpen(opens);
          }}
          onFilterLinks={setLinkFilter}
          onToggleChanges={() => {
            setTasksPanel(TASKS_CLOSED);
            setChangesOpen(!changesOpen);
          }}
          onShowChange={(file: ChangedFileView) => jump(file.messageId, file.messagesFromEnd, true)}
          onToggleTasks={() => {
            setChangesOpen(false);
            // Closed, it slides out as it was; opened, it starts at its list.
            setTasksPanel(tasksPanel.open ? { ...tasksPanel, open: false } : { open: true, taskId: null });
          }}
          onOpenTask={openTask}
          onToggleFocusView={toggleFocusView}
          onOpenFind={openFind}
          onCloseFind={closeFind}
          onFindQuery={(query) => setFind((current) => (current ? { ...current, query } : current))}
          onFindStep={stepFind}
          onError={(message) => onToast(message, "error")}
        />
        <ImagePreviewLayer />
      </div>
    </div>
  );
}
