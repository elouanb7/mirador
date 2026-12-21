// The Ctrl K chat over the main window (the Mac's `ChatLayer`): a veil over the window (dimmed and
// lightly blurred, only dimmed when the system asks for less transparency), the panel in front,
// sized with the window. Échap, ✕ or a click on the veil closes it; the drafts stay. Ctrl F searches
// the conversation, Alt ↑ and ↓ go from request to request, Ctrl Alt F folds the tools. While open,
// it reads the conversations every 2 s and when the core announces a change, and does what the
// panel asks: launch a new conversation, list files and commands, join files, answer what the
// conversation on screen waits for. Every action follows a click or a key; nothing is sent to
// Claude from here, but for « Sessions sans éditeur » (essai, off by default): a session Mirador
// runs gets the message the user typed and sent (↩), and no screen of it is answered without a
// click. The microphone only writes in the field (ChatDictation).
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
  RequestAction,
  RequestView,
  Platform,
  TerminalDialogView,
} from "../types";
import { isCommandKey, shortcutText } from "../state";
import { ChatComposerCard, ChatProjectRow, ChatSendButton, ComposeErrorLine } from "./ChatComposer";
import type { ComposerActions, ComposerTools } from "./ChatComposer";
import { findStep, newFind, withHits, type ChatFind } from "./ChatFind";
import { ImagePreviewLayer } from "./ChatImages";
import { ChatPanel, type ComposerMode } from "./ChatPanel";
import { useFocusedConversation } from "./ChatRequests";
import { DictationIssueLine, useDictation } from "./ChatDictation";
import {
  ChatHostedControls,
  ChatHostedStopped,
  ChatLaunchPlaceRow,
  ChatTerminalDialogCard,
  HostedResumeButton,
  hostedState,
  sessionsOutliveMirador,
  stoppedHostedState,
  storedLaunchPlace,
  storeLaunchPlace,
  type HostedState,
  type LaunchPlace,
} from "./ChatHosted";
import {
  attachmentId,
  isChoosable,
  MESSAGE_PAGE,
  moved,
  NEW_DRAFT,
  NEW_SELECTION,
  newPopup,
  pagesHolding,
  panelSize,
  rowCount,
  sameSelection,
  sessionOf,
  storedFocusView,
  storedLinksPanelOpen,
  storeFocusView,
  storeLinksPanelOpen,
  targetKey,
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
import { useProjectSuggestion } from "./useProjectSuggestion";
import { useSessionTasks } from "../components/TaskProgress";
import { currentLanguage, t } from "../i18n";

/** Between two reads while the chat is open. */
const READ_INTERVAL = 2000;
/** Between two reads of why the usage is missing. */
const USAGE_INTERVAL = 30_000;
/** The pause in the typing before a conversation is searched. */
const FIND_DELAY = 150;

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
  state: AppState;
  open: boolean;
  /** What opened it (a conversation, a new one in a project), with a counter so the same one re-triggers. */
  request: { value: ChatOpenRequest; count: number } | null;
  onClose: () => void;
  onOpenIntegrations: () => void;
  /** « Clés API » or « Réglages › Dictée », from a dictation that could not start. */
  onOpenSettings?: (fix: DictationFix) => void;
  onToast: (message: string, tone?: "info" | "error") => void;
  /** « Continuer dans Mirador », « Reprendre dans Cursor » while Claude works: asked first. */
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
  /** « Rechercher dans la conversation », while its bar is open. */
  const [find, setFind] = useState<ChatFind | null>(null);
  const [focusView, setFocusView] = useState(storedFocusView);
  const [scrollRequest, setScrollRequest] = useState<ScrollRequest | null>(null);
  const [promptStep, setPromptStep] = useState<PromptStep | null>(null);
  const [launched, setLaunched] = useState<LaunchedRequest | null>(null);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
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
  const [launching, setLaunching] = useState(false);
  /** Sessions sans éditeur: the sessions Mirador runs or ran in this run, by session. */
  const [hosted, setHosted] = useState<Record<string, HostedSessionView | null>>({});
  /** A message on its way into a hosted session's terminal. */
  const [hostedSending, setHostedSending] = useState<Record<string, boolean>>({});
  /** « Interrompre », « Arrêter », « Reprendre… » or a screen's button under way. */
  const [hostedBusy, setHostedBusy] = useState<Record<string, boolean>>({});
  const [launchPlace, setLaunchPlace] = useState<LaunchPlace>(storedLaunchPlace);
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

  const select = useCallback((next: ChatSelection) => {
    if (!sameSelection(latest.current.selection, next)) {
      setMessageLimit(MESSAGE_PAGE);
      latest.current.messageLimit = MESSAGE_PAGE;
      setPopup(null);
      setFind(null);
      setChangesOpen(false);
    }
    latest.current.selection = next;
    setSelection(next);
    const id = sessionOf(next);
    setSelected(id === null ? null : (latest.current.conversations.find((c) => c.sessionId === id) ?? null));
    // « Nouvelle conversation » again: the launched request is left to the editor.
    if (next.kind === "new") setLaunched(null);
    setFocusRequest((n) => n + 1);
  }, []);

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
          const launch = latest.current.launched;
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
              setLaunched(null);
              latest.current.launched = null;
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
    [select],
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
    } else {
      setFocusRequest((n) => n + 1);
    }
  }, [props.request, select]);

  // Closed: opened again, the conversation shows without its search nor its changes.
  useEffect(() => {
    if (open) return;
    setFind(null);
    setChangesOpen(false);
  }, [open]);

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
  const suggested = useProjectSuggestion(newDraft, picked, state.workspaces, state.settings?.fallbackPicker ?? "off");
  // « Sans workspace » chosen: no project selected.
  const pick = noWorkspace ? { ...suggested, selected: null } : suggested;
  const workspaceOf = (id: number | null) => (id === null ? undefined : state.workspaces.find((w) => w.id === id));
  const launchEditor = noWorkspace
    ? (scratch?.editorName ?? state.editorLabel)
    : (workspaceOf(pick.selected)?.launchEditorName ?? state.editorLabel);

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
    setComposeErrors((previous) => {
      if (!(key in previous)) return previous;
      const next = { ...previous };
      delete next[key];
      return next;
    });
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
    setComposeErrors((previous) => {
      const next = { ...previous };
      delete next[key];
      return next;
    });
  };

  /** The word under the caret: `@…` opens the files, `/…` at the start the commands; elsewhere the typed list closes. */
  const receiveToken = (token: ComposerToken | null, fromEdit: boolean) => {
    if (!token) {
      setPopup((current) => (current && (current.token !== null || fromEdit) ? null : current));
      return;
    }
    const kind: PopupKind = token.kind === "mention" ? "files" : "commands";
    if (kind === "files" && composerTarget === null) return;
    const range = { start: token.start, end: token.end };
    setPopup((current) => {
      if (current && current.kind === kind) {
        if (current.query !== token.query)
          return { ...current, query: token.query, selected: 0, hasLoaded: false, token: range };
        if (current.token?.start === range.start && current.token?.end === range.end) return current;
        return { ...current, token: range };
      }
      return newPopup(kind, token.query, range);
    });
  };

  /** ↩, Tab or a click in the list: a file becomes a chip (its typed `@…` goes), a command takes the head of the message. */
  const choose = (index: number | null) => {
    if (!popup) return;
    const row = index ?? popup.selected;
    if (!isChoosable(popup, row)) {
      // Nothing to choose (no match, the model, the effort): ↩ closes the list; the next one sends.
      if (rowCount(popup) === 0 || popup.kind === "model" || popup.kind === "effort") setPopup(null);
      return;
    }
    if (popup.kind === "files") {
      const file = popup.files[row];
      if (popup.token) setDraft(draftKey, replaceRange(draft, popup.token, ""));
      attach([{ id: attachmentId(), kind: "mention", path: file.path, name: file.path }], draftKey);
    } else if (popup.kind === "commands") {
      const name = popup.commands[row].name;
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
      setPopup(newPopup(kind));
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
        if (failure) setComposeErrors((previous) => ({ ...previous, [key]: failure }));
      });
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
        .catch((error) => setComposeErrors((previous) => ({ ...previous, [key]: errorText(error) })));
    },
    removeAttachment: (id) =>
      setAttachments((previous) => ({
        ...previous,
        [draftKey]: (previous[draftKey] ?? []).filter((a) => a.id !== id),
      })),
  };

  const newAttachments = attachments[NEW_DRAFT] ?? [];
  const canLaunch =
    (noWorkspace || pick.selected !== null) && !launching && (newDraft.trim() !== "" || newAttachments.length > 0);

  /**
   * ↩ on a new conversation: the editor opens in the project (or the scratch folder of « Sans
   * workspace ») with the request pre-filled (its files as `@path`); the user sends it there. The
   * chat waits for its session, then shows it.
   */
  const launch = async () => {
    const workspaceId = noWorkspace ? null : pick.selected;
    const text = newDraft.trim();
    if (!canLaunch) return;
    const files = newAttachments;
    const mentions = files.filter((a) => a.kind === "mention").map((a) => a.path);
    const joined = files.filter((a) => a.kind !== "mention").map((a) => a.path);
    const suggestedId = pick.suggested;
    const workspace = workspaceOf(workspaceId);
    const folder = noWorkspace ? (scratch ?? (await api.oneOffSettings().catch(() => null)))?.scratchFolder : null;
    const editorName = workspace?.launchEditorName ?? (noWorkspace ? scratch?.editorName : null) ?? state.editorLabel;
    const target: ChatTarget = workspaceId === null ? { kind: "scratch" } : { kind: "workspace", workspaceId };
    setLaunching(true);
    let request = text;
    if (files.length > 0) {
      try {
        request = await api.composeMessage(target, text, mentions, joined);
      } catch (error) {
        setLaunching(false);
        setComposeErrors((previous) => ({ ...previous, [NEW_DRAFT]: errorText(error) }));
        return;
      }
    }
    const next: LaunchedRequest = {
      text: request,
      workspaceId,
      workspaceName: workspace?.name ?? (noWorkspace ? t("Sans workspace") : ""),
      folder: folder ?? null,
      editorName,
      at: Date.now(),
      known: conversations.map((c) => c.sessionId),
    };
    select({ kind: "launched" });
    setLaunched(next);
    latest.current.launched = next;
    setAttachments((previous) => ({ ...previous, [NEW_DRAFT]: [] }));
    setDraft(NEW_DRAFT, "");
    setPicked(null);
    setNoWorkspace(false);
    try {
      if (workspaceId === null) await api.launchWithoutWorkspace(request);
      else await api.launch(workspaceId, request, suggestedId);
      onToast(t("{0} s’ouvre avec la demande pré-remplie, prête à être envoyée.", editorName));
    } catch (error) {
      // The editor did not open (the toast says why): the request goes back to the composer.
      setLaunched(null);
      latest.current.launched = null;
      select(NEW_SELECTION);
      setDraft(NEW_DRAFT, text);
      if (workspaceId === null) setNoWorkspace(true);
      else setPicked(workspaceId);
      setAttachments((previous) => ({ ...previous, [NEW_DRAFT]: files }));
      onToast(errorText(error), "error");
    } finally {
      setLaunching(false);
    }
  };

  // MARK: Sessions sans éditeur

  const trialOn = state.settings?.hostedSessions === true;
  const inMirador = trialOn && launchPlace === "mirador";

  /**
   * ↩ on a new conversation, « Lancer dans Mirador » : Claude Code starts in a terminal Mirador
   * owns, in the project (or the scratch folder), the request (its files as `@path`) as its first
   * message; the chat shows its session at once. On failure, the request stays in the composer.
   */
  const launchInMirador = async () => {
    if (!canLaunch) return;
    const workspaceId = noWorkspace ? null : pick.selected;
    const text = newDraft.trim();
    const files = newAttachments;
    const mentions = files.filter((a) => a.kind === "mention").map((a) => a.path);
    const joined = files.filter((a) => a.kind !== "mention").map((a) => a.path);
    const target: ChatTarget = workspaceId === null ? { kind: "scratch" } : { kind: "workspace", workspaceId };
    const suggestedId = pick.suggested;
    setLaunching(true);
    setComposeErrors((previous) => {
      const next = { ...previous };
      delete next[NEW_DRAFT];
      return next;
    });
    try {
      const request = files.length > 0 ? await api.composeMessage(target, text, mentions, joined) : text;
      const id = await api.launchHosted(target, request, suggestedId);
      setAttachments((previous) => ({ ...previous, [NEW_DRAFT]: [] }));
      setDraft(NEW_DRAFT, "");
      setPicked(null);
      setNoWorkspace(false);
      const view = await api.hostedSession(id).catch(() => null);
      setHosted((previous) => ({ ...previous, [id]: view }));
      latest.current.hosted = { ...latest.current.hosted, [id]: view };
      select({ kind: "session", sessionId: id });
      void read();
    } catch (error) {
      setComposeErrors((previous) => ({ ...previous, [NEW_DRAFT]: errorText(error) }));
    } finally {
      setLaunching(false);
    }
  };

  /**
   * ↩ in a session Mirador runs: put together by the core (files as `@path`), then written into
   * its terminal (pasted, then Enter). Only what the user typed, and only on ↩ or a click.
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
    setComposeErrors((previous) => {
      const next = { ...previous };
      delete next[id];
      return next;
    });
    try {
      const message =
        files.length > 0 ? await api.composeMessage({ kind: "session", sessionId: id }, text, mentions, joined) : text;
      await api.sendToHosted(id, message);
      setDraft(id, "");
      setAttachments((previous) => ({ ...previous, [id]: [] }));
      setReplySuggestions((previous) => ({ ...previous, [id]: null }));
    } catch (error) {
      setComposeErrors((previous) => ({ ...previous, [id]: errorText(error) }));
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
      if (inMirador) void launchInMirador();
      else void launch();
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
    info: infoKey ? (composerInfo[infoKey] ?? null) : null,
    attachments: attachments[draftKey] ?? [],
    popup,
    canAttach: composerTarget !== null,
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
    return view ? hostedState(view, false, busy) : stoppedHostedState(opensIn, busy);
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
        composer: <ChatHostedStopped state={now} onResume={() => resumeHosted(id)} />,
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

  const composer: ComposerMode =
    selection.kind === "new"
      ? {
          kind: "new",
          inMirador,
          composer: (
            <div className={trialOn ? "mi-chat-new-composer has-place" : "mi-chat-new-composer"}>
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
                send={
                  inMirador ? (
                    <ChatSendButton
                      title={t("Lancer dans Mirador")}
                      opensElsewhere={false}
                      help={t(
                        "Claude Code démarre dans {0}, sans éditeur, la demande pour premier message (↩)",
                        noWorkspace ? (scratch?.scratchFolder ?? t("le dossier libre")) : t("ce projet"),
                      )}
                      enabled={canLaunch}
                      sending={launching}
                      onClick={submit}
                    />
                  ) : (
                    <ChatSendButton
                      title={t("Lancer dans {0}", launchEditor)}
                      help={t(
                        "{0} s’ouvre dans {1}, avec la demande pré-remplie (↩)",
                        launchEditor,
                        noWorkspace ? (scratch?.scratchFolder ?? t("le dossier libre")) : t("ce projet"),
                      )}
                      enabled={canLaunch}
                      sending={launching}
                      onClick={submit}
                    />
                  )
                }
              />
              <ChatProjectRow
                pick={pick}
                onPick={(id) => {
                  setPicked(id);
                  setNoWorkspace(false);
                  focusComposer();
                }}
                noWorkspace={noWorkspace}
                noWorkspaceFolder={scratch?.scratchFolder ?? null}
                onPickNoWorkspace={() => {
                  setNoWorkspace(true);
                  focusComposer();
                }}
              />
              {trialOn ? (
                <ChatLaunchPlaceRow
                  place={launchPlace}
                  editorName={launchEditor}
                  outlives={sessionsOutliveMirador(state.platform)}
                  onChoose={(place) => {
                    storeLaunchPlace(place);
                    setLaunchPlace(place);
                    focusComposer();
                  }}
                />
              ) : null}
              {composeErrors[NEW_DRAFT] ? <ComposeErrorLine text={composeErrors[NEW_DRAFT]} /> : null}
              {dictationIssue}
            </div>
          ),
        }
      : selection.kind === "launched"
        ? { kind: "launched" }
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
          onContinueInMirador={trialOn ? continueInMirador : undefined}
          continuing={sessionId !== null && hostedBusy[sessionId] === true}
          onOpenIntegrations={() => {
            onClose();
            props.onOpenIntegrations();
          }}
          onClose={onClose}
          onToggleLinks={() => {
            // Behind « Modifications », it comes back in front rather than closing.
            const opens = changesOpen || !linksOpen;
            setChangesOpen(false);
            storeLinksPanelOpen(opens);
            setLinksOpen(opens);
          }}
          onFilterLinks={setLinkFilter}
          onToggleChanges={() => setChangesOpen(!changesOpen)}
          onShowChange={(file: ChangedFileView) => jump(file.messageId, file.messagesFromEnd, true)}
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
