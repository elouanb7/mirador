// The main window (« tour de contrôle »): the glass sidebar at the left, then the page under its
// toolbar (title and day, the page's actions, the counters, « Nouvelle tâche »). The toolbar stays
// at the top of the page while it scrolls under it. Ctrl K (or the global shortcut) opens the
// chat over the whole window.
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, performRequest } from "./api";
import { t, tn } from "./i18n";
import type { AppState, RequestAction, RequestView, SessionState, SettingsView, WorkspaceView } from "./types";
import {
  COMMAND_BAR_EVENT,
  isCommandKey,
  OPEN_CONVERSATION_EVENT,
  platformClass,
  QUIT_QUESTION_EVENT,
  shortcutText,
} from "./state";
import { OPEN_UPDATES_EVENT, UPDATES_ANCHOR } from "./updates";
import type { Shell } from "./shell";
import { ChatLayer } from "./chat/ChatLayer";
import type { ChatOpenRequest } from "./chat/model";
import type { DictationFix } from "./types";
import { Button } from "./components/Button";
import { cx } from "./components/cx";
import { Dialog, type Confirmation } from "./components/Dialog";
import { Icon } from "./components/Icon";
import { Mark } from "./components/Mark";
import { MenuButton } from "./components/Menu";
import { NewTaskButton } from "./components/NewTaskButton";
import { PageBar } from "./components/PageBar";
import { Sidebar, type Destination, type TodaySection } from "./components/Sidebar";
import { StateGlyph } from "./components/StatusBadge";
import { Toast, type ToastMessage } from "./components/Toast";
import { LinearScreen } from "./linear/LinearScreen";
import { NewIssuePanel } from "./linear/NewIssuePanel";
import { useNewIssue } from "./linear/useNewIssue";
import { ActivityPage, RecapControls, useRecap } from "./pages/ActivityPage";
import { Overview } from "./pages/Overview";
import { SettingsPage, type SettingsTab } from "./pages/SettingsPage";
import type { SettingsAnchor } from "./pages/SettingsSearch";
import { SetupScreen } from "./pages/SetupScreen";
import { WorkspacePage } from "./pages/WorkspacePage";
import { ReviewScreen } from "./review/ReviewScreen";
import { WrapUpScreen } from "./wrapup/WrapUpScreen";

/**
 * The first setup: shown while the core says it was not gone through (« auto »), asked again
 * from Réglages › Éditeurs (« open »), gone once « Terminer » or « Passer » is clicked here
 * (« closed », before the core's new state arrives).
 */
type SetupMode = "auto" | "open" | "closed";

/** The Réglages tab where a dictation that could not start is fixed (« Clés API », « Dictée »). */
const DICTATION_TABS: Record<DictationFix, SettingsTab> = { apiKeys: "keys", dictation: "dictation" };

export function MainWindow(props: { state: AppState }) {
  const { state } = props;
  const [destination, setDestination] = useState<Destination>({ page: "today" });
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const [chatOpen, setChatOpen] = useState(false);
  const [chatRequest, setChatRequest] = useState<{ value: ChatOpenRequest; count: number } | null>(null);
  const [setupMode, setSetupMode] = useState<SetupMode>("auto");
  const [section, setSection] = useState<{ id: TodaySection; count: number } | null>(null);
  const [settingsTarget, setSettingsTarget] = useState<{
    tab: SettingsTab;
    count: number;
    anchor?: SettingsAnchor;
  } | null>(null);
  const newIssue = useNewIssue();
  const toastTimer = useRef<number | undefined>(undefined);
  const main = useRef<HTMLElement>(null);
  // « Activité »: its period stays chosen while another page is open; read only while it shows.
  const recap = useRecap(destination.page === "activity" && !state.startError, state);

  const show = useCallback((message: string, tone: "info" | "error" = "info") => {
    setToast({ id: Date.now(), message, tone });
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), tone === "error" ? 6000 : 4000);
  }, []);
  const fail = useCallback((message: string) => show(message, "error"), [show]);

  /** Opens the chat: as it was left, on a conversation, or on a new one (in a project). */
  const openChat = useCallback((value: ChatOpenRequest) => {
    setChatOpen(true);
    setChatRequest((r) => ({ value, count: (r?.count ?? 0) + 1 }));
  }, []);
  const closeChat = useCallback(() => setChatOpen(false), []);

  // The global shortcut, from any app: the chat, open.
  useEffect(() => {
    const unlisten = listen(COMMAND_BAR_EVENT, () => openChat({ kind: "open" }));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [openChat]);

  // « Ouvrir » on a session Mirador runs, from either window (src-tauri `show_conversation`): the
  // chat on its conversation, as the Mac's `showConversation`.
  useEffect(() => {
    const unlisten = listen<string>(OPEN_CONVERSATION_EVENT, (event) =>
      openChat({ kind: "conversation", sessionId: event.payload }),
    );
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [openChat]);

  // The tray's « Quitter », while sessions that would stop with Mirador work or wait.
  useEffect(() => {
    const unlisten = listen<{ count: number; stopping: boolean }>(QUIT_QUESTION_EVENT, ({ payload }) =>
      setConfirmation({
        title: tn(payload.count, "Une session travaille dans Mirador", "{0} sessions travaillent dans Mirador"),
        message: t(
          "Claude Code y travaille ou attend une réponse. Quitter Mirador arrête ces sessions ; leur conversation est gardée et se reprend ensuite dans Mirador ou dans l’éditeur.",
        ),
        action: t("Quitter quand même"),
        destructive: true,
        run: () => void api.quit(payload.stopping),
      }),
    );
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  // The tray's « Rechercher une mise à jour… » : Réglages › Général, « Mises à jour » lit up.
  useEffect(() => {
    const unlisten = listen(OPEN_UPDATES_EVENT, () => {
      setDestination({ page: "settings" });
      setSettingsTarget((t) => ({ tab: "general", count: (t?.count ?? 0) + 1, anchor: { id: UPDATES_ANCHOR } }));
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  // Ctrl K (⌘K on a Mac): opens the chat, or closes it.
  const platform = state.platform;
  const canChat = !state.startError;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!canChat || !isCommandKey(event, platform) || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      if (chatOpen) setChatOpen(false);
      else openChat({ kind: "open" });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [chatOpen, openChat, platform, canChat]);

  // A hidden workspace leaves its page: back to « Vue d’ensemble ».
  const workspace =
    destination.page === "workspace" ? state.workspaces.find((w) => w.id === destination.id) : undefined;
  useEffect(() => {
    if (destination.page === "workspace" && !workspace) setDestination({ page: "today" });
  }, [destination, workspace]);

  // A new page starts at its top.
  useEffect(() => {
    main.current?.scrollTo({ top: 0 });
  }, [destination]);

  const navigate = (next: Destination) => {
    setSection(null);
    setDestination(next);
  };
  const showSection = (id: TodaySection) => {
    setDestination({ page: "today" });
    setSection((s) => ({ id, count: (s?.count ?? 0) + 1 }));
  };

  const onRequest = (request: RequestView, action: RequestAction) => {
    performRequest(request, action).catch((error) => fail(errorText(error)));
  };
  const detect = () => {
    if (detecting) return;
    setDetecting(true);
    api
      .detectWorkspaces()
      .catch((error) => fail(errorText(error)))
      .finally(() => setDetecting(false));
  };
  const run = (call: Promise<unknown>) => {
    call.catch((error) => fail(errorText(error)));
  };
  const hideWorkspace = (target: WorkspaceView) => {
    api
      .ignoreWorkspace(target.id)
      .then(() => show(t("« {0} » est masqué. Réglages › Workspaces l’affiche de nouveau.", target.name)))
      .catch((error) => fail(errorText(error)));
  };
  const startSession = (workspaceId: number) => openChat({ kind: "new", workspaceId });
  const openConversation = (sessionId: string) => openChat({ kind: "conversation", sessionId });
  const openSettings = (tab: SettingsTab, anchor?: SettingsAnchor) => {
    closeChat();
    setDestination({ page: "settings" });
    setSettingsTarget((t) => ({ tab, count: (t?.count ?? 0) + 1, anchor }));
  };
  const openIntegrations = () => openSettings("integrations");

  const openDictationSettings = (fix: DictationFix) => openSettings(DICTATION_TABS[fix]);

  const shell: Shell = {
    state,
    navigate,
    openSettings,
    openConversation,
    canReceiveMessage: (sessionId) =>
      state.snapshot.sessions.some((s) => s.sessionId === sessionId && s.hosted && !s.readOnly),
    writeIn: (sessionId, draft) => openChat({ kind: "conversation", sessionId, draft }),
    startTask: (task) => openChat({ kind: "new", ...task }),
    newIssue: newIssue.write,
    confirm: setConfirmation,
    toast: show,
    fail: (error) => fail(errorText(error)),
  };

  const settings = state.settings;
  const showSetup =
    !state.startError && settings !== null && (setupMode === "open" || (setupMode === "auto" && !settings.setupDone));
  const closeSetup = (edit: Partial<SettingsView>, then?: () => void) => {
    if (!settings) return;
    const previous = setupMode;
    setSetupMode("closed");
    api
      .updateSettings({ ...settings, ...edit, setupDone: true })
      .then(then)
      .catch((error) => {
        setSetupMode(previous);
        fail(errorText(error));
      });
  };

  if (showSetup && settings) {
    return (
      <div className={cx("mi-root", "mi-app", platformClass(state.platform))}>
        <SetupScreen
          settings={settings}
          editorLabel={state.editorLabel}
          onFinish={(edit) => closeSetup(edit)}
          onSkip={() => closeSetup({})}
          onFinishAndConnect={(edit) =>
            // « Connecter Claude Code » is one more click there, after its confirmation.
            closeSetup(edit, openIntegrations)
          }
        />
        <Toast toast={toast} />
      </div>
    );
  }

  let title = t("Vue d’ensemble");
  let subtitle: string | null = state.dayLabel;
  let actions = (
    <>
      <Counters state={state} />
      <NewTaskButton
        shortcut={shortcutText(state.platform, "K")}
        open={chatOpen}
        onClick={() => (chatOpen ? closeChat() : openChat({ kind: "new", workspaceId: null }))}
      />
    </>
  );
  let back = false;
  let page;
  /** A page that draws its own toolbar. */
  let screen = null;

  if (state.startError) {
    title = "Mirador";
    subtitle = null;
    actions = <></>;
    page = (
      <div className="mi-closed">
        <Mark size={56} tone="mono" />
        <div className="mi-closed-title">{t("Mirador ne peut pas démarrer")}</div>
        <div className="mi-page-sub mi-closed-text">{state.startError}</div>
      </div>
    );
  } else if (destination.page === "settings") {
    title = t("Réglages");
    subtitle = null;
    page = (
      <SettingsPage
        state={state}
        detecting={detecting}
        target={settingsTarget}
        onDetect={detect}
        onConfirm={setConfirmation}
        onError={fail}
        onSetup={() => setSetupMode("open")}
      />
    );
  } else if (destination.page === "activity") {
    title = recap.view?.title ?? t("Activité");
    subtitle = recap.view?.label ?? null;
    actions = <RecapControls recap={recap} />;
    page = (
      <ActivityPage
        recap={recap}
        workspaces={state.workspaces}
        onOpenWorkspace={(id) => navigate({ page: "workspace", id })}
      />
    );
  } else if (destination.page === "review") {
    screen = <ReviewScreen shell={shell} />;
  } else if (destination.page === "wrapup") {
    screen = <WrapUpScreen shell={shell} />;
  } else if (destination.page === "linear") {
    screen = <LinearScreen shell={shell} />;
  } else if (workspace) {
    title = workspace.name;
    subtitle = workspace.client;
    back = true;
    actions = (
      <WorkspaceActions
        workspace={workspace}
        onNewSession={() => startSession(workspace.id)}
        onOpen={() => run(api.openWorkspace(workspace.id))}
        onTogglePin={() => run(api.pinWorkspace(workspace.id, !workspace.pinned))}
        onHide={() => hideWorkspace(workspace)}
      />
    );
    page = (
      <WorkspacePage
        key={workspace.id}
        shell={shell}
        state={state}
        workspace={workspace}
        onRequest={onRequest}
        onOpenSession={(sessionId) => run(api.openSession(sessionId))}
        onOpenConversation={openConversation}
        onRevealFolder={(folder) => run(api.revealFolder(folder))}
        onError={fail}
      />
    );
  } else {
    page = (
      <Overview
        shell={shell}
        state={state}
        detecting={detecting}
        section={section}
        onRequest={onRequest}
        onOpenWorkspace={(id) => navigate({ page: "workspace", id })}
        onOpenInEditor={(id) => run(api.openWorkspace(id))}
        onOpenConversation={openConversation}
        onDetect={detect}
        onCreateWorkspace={(sessionId) =>
          api
            .createWorkspaceForSession(sessionId)
            .then((id) => navigate({ page: "workspace", id }))
            .catch((error) => fail(errorText(error)))
        }
        onSetOneOff={(sessionId, oneOff) =>
          api
            .setSessionOneOff(sessionId, oneOff)
            .then(() =>
              show(
                oneOff
                  ? t("Session ponctuelle, hors de « Non classé ». Dans Sessions, le × de sa marque l’y remet.")
                  : t("Session remise dans « Non classé »."),
              ),
            )
            .catch((error) => fail(errorText(error)))
        }
        onKeepFolderOneOff={(sessionId) =>
          api
            .keepFolderOneOff(sessionId)
            .then((folder) =>
              show(t("Sessions de {0} toujours ponctuelles. Réglages › Workspaces garde la liste.", folder)),
            )
            .catch((error) => fail(errorText(error)))
        }
        onError={fail}
      />
    );
  }

  return (
    <div className={cx("mi-root", "mi-app", platformClass(state.platform))}>
      <div className="mi-window" inert={chatOpen}>
        <Sidebar state={state} destination={destination} onNavigate={navigate} onShowSection={showSection} />
        <main className="mi-main" ref={main}>
          {screen ?? (
            <>
              <PageBar title={title} subtitle={subtitle} onBack={back ? () => navigate({ page: "today" }) : undefined}>
                {actions}
              </PageBar>
              <div className="mi-content">{page}</div>
            </>
          )}
        </main>
      </div>
      <ChatLayer
        shell={shell}
        state={state}
        open={chatOpen && canChat}
        request={chatRequest}
        onClose={closeChat}
        onOpenIntegrations={openIntegrations}
        onOpenSettings={openDictationSettings}
        onToast={show}
        onConfirm={setConfirmation}
      />
      {newIssue.open ? (
        <NewIssuePanel
          key={newIssue.open.id}
          shell={shell}
          issue={newIssue.open}
          newIssue={newIssue}
          overChat={chatOpen && canChat}
        />
      ) : null}
      <Toast toast={toast} />
      <Dialog confirmation={confirmation} onClose={() => setConfirmation(null)} />
    </div>
  );
}

/**
 * The counters of the toolbar, as plain figures next to their shape: « ■ 2 en attente »,
 * « ◌ 3 en cours », « ✓ 1 à relire ». Only the states that count.
 */
function Counters(props: { state: AppState }) {
  const { snapshot } = props.state;
  const counters: Array<{ state: SessionState; count: number; word: string }> = [
    { state: "waiting", count: snapshot.pending.length, word: t("en attente") },
    { state: "running", count: snapshot.runningCount, word: t("en cours") },
    { state: "review", count: snapshot.reviewCount, word: t("à relire") },
  ];
  const shown = counters.filter((c) => c.count > 0);
  if (shown.length === 0) return null;
  return (
    <div className="mi-counters">
      {shown.map((c) => (
        <span key={c.state} className="mi-counter">
          <StateGlyph state={c.state} />
          <span className="mi-counter-figure">{c.count}</span>
          <span className="mi-counter-word">{c.word}</span>
        </span>
      ))}
    </div>
  );
}

/** A workspace page's toolbar: « Nouvelle session », « Ouvrir dans Cursor », and « Plus d’actions ». */
function WorkspaceActions(props: {
  workspace: WorkspaceView;
  onNewSession: () => void;
  onOpen: () => void;
  onTogglePin: () => void;
  onHide: () => void;
}) {
  const { workspace } = props;
  return (
    <>
      <Button
        variant="ink"
        title={t("La demande se saisit ici, puis s’ouvre dans {0}, pré-remplie.", workspace.launchEditorName)}
        onClick={props.onNewSession}
      >
        <Icon name="plus" size={14} w={1.75} />
        {t("Nouvelle session")}
      </Button>
      <Button
        variant="secondary"
        title={t("Ouvre le workspace entier dans {0}.", workspace.editorName)}
        onClick={props.onOpen}
      >
        {t("Ouvrir dans {0}", workspace.editorName)}
      </Button>
      <MenuButton
        align="end"
        items={[
          { label: workspace.pinned ? t("Désépingler") : t("Épingler"), onSelect: props.onTogglePin },
          { label: t("Masquer"), destructive: true, onSelect: props.onHide },
        ]}
        trigger={(open, toggle) => (
          <Button
            variant="secondary"
            className="mi-btn--icon"
            ariaLabel={t("Plus d’actions")}
            selected={open}
            onClick={toggle}
          >
            <Icon name="more" size={16} w={2.5} />
          </Button>
        )}
      />
    </>
  );
}
