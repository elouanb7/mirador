// « Sessions sans éditeur (essai) » in the chat (the Mac's `ChatHosted`): Claude Code runs in a
// terminal Mirador owns, and the chat is its window. What runs it is the core's (`hosted`, through
// src-tauri/src/hosted.rs); these views show where it stands and offer the user's buttons. Nothing
// is written into the terminal without a click or ↩, and no screen of Claude Code is answered
// without a click.
import type { HostedSessionView, Platform, TerminalDialogView } from "../types";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { KeyCap, Strip } from "../components/Tower";
import { t } from "../i18n";

/** Where a new conversation starts while the trial is on: the editor, or Mirador. */
export type LaunchPlace = "editor" | "mirador";

/** A session Mirador started, as the composer shows it. */
export interface HostedState {
  running: boolean;
  /** « Lancée dans Mirador, arrêtée quand Mirador quitte », or how it ended. */
  statusLabel: string;
  /** What Claude Code waits for in its terminal (only while it runs). */
  dialog: TerminalDialogView | null;
  /** The terminal's last lines, when the session ended on its own. */
  screenTail: string[];
  /** The editor « Reprendre dans … » opens (« Cursor »). */
  editorName: string;
  /** The user's message is on its way into the terminal. */
  sending: boolean;
  /** « Interrompre », « Arrêter », « Reprendre… » or a screen's button is under way. */
  busy: boolean;
}

export function hostedState(view: HostedSessionView, sending: boolean, busy: boolean): HostedState {
  return {
    running: view.running,
    statusLabel: view.statusLabel,
    dialog: view.running ? view.dialog : null,
    screenTail: view.screenTail,
    editorName: view.editorName,
    sending,
    busy,
  };
}

/** A session Mirador ran before it last quit: stopped, its conversation kept. */
export function stoppedHostedState(editorName: string, busy: boolean): HostedState {
  return {
    running: false,
    statusLabel: t("Lancée dans Mirador, arrêtée quand Mirador a quitté."),
    dialog: null,
    screenTail: [],
    editorName,
    sending: false,
    busy,
  };
}

/** What the hosted session's buttons do (each after a click). */
export interface HostedActions {
  interrupt: (sessionId: string) => void;
  stop: (sessionId: string) => void;
  resume: (sessionId: string) => void;
  /** A screen's button: the session, the screen it answers, the button's index. */
  answer: (sessionId: string, dialog: TerminalDialogView, index: number) => void;
}

// MARK: - Where a new conversation starts

const LAUNCH_PLACE_KEY = "chat.launchPlace";

/** The last place chosen, kept across launches (a display preference, as the Mac keeps it). */
export function storedLaunchPlace(): LaunchPlace {
  try {
    return window.localStorage.getItem(LAUNCH_PLACE_KEY) === "mirador" ? "mirador" : "editor";
  } catch {
    return "editor";
  }
}

export function storeLaunchPlace(place: LaunchPlace): void {
  try {
    window.localStorage.setItem(LAUNCH_PLACE_KEY, place);
  } catch {
    // Private mode or a full storage: the choice holds until the window closes.
  }
}

/**
 * Whether the sessions Mirador runs go on when it quits: on Linux (and macOS) a keeper process
 * holds each one's terminal (`hosted::keeper` in the core); not on Windows yet.
 */
export function sessionsOutliveMirador(platform: Platform): boolean {
  return platform !== "windows";
}

/**
 * « Lancer dans » the editor or Mirador, under the project row while the trial is on. Says, next to
 * the choice, whether a session in Mirador goes on or stops when Mirador quits.
 */
export function ChatLaunchPlaceRow(props: {
  place: LaunchPlace;
  /** The workspace's editor (« Cursor »). */
  editorName: string;
  /** The session goes on when Mirador quits (`sessionsOutliveMirador`). */
  outlives: boolean;
  onChoose: (place: LaunchPlace) => void;
}) {
  const { place, editorName, outlives } = props;
  return (
    <div className="mi-chat-project mi-chat-place" role="group" aria-label={t("Lieu de la session")}>
      <span className="mi-chat-project-label">{t("Lancer dans")}</span>
      <span className="mi-chat-project-choices">
        <button
          type="button"
          className={cx("mi-chat-project-chip", place === "editor" && "is-on")}
          aria-pressed={place === "editor"}
          title={t("{0} s’ouvre dans le projet, la demande pré-remplie ; l’envoi se fait depuis {0}", editorName)}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => props.onChoose("editor")}
        >
          {editorName}
        </button>
        <button
          type="button"
          className={cx("mi-chat-project-chip", place === "mirador" && "is-on")}
          aria-pressed={place === "mirador"}
          title={
            outlives
              ? t(
                  "Claude Code tourne dans Mirador, sans fenêtre d’éditeur : la conversation se suit et se poursuit ici. La session continue quand Mirador quitte ; « Reprendre dans {0} » la continue dans l’éditeur.",
                  editorName,
                )
              : t(
                  "Claude Code tourne dans Mirador, sans fenêtre d’éditeur : la conversation se suit et se poursuit ici. La session s’arrête quand Mirador quitte ; « Reprendre dans {0} » la continue dans l’éditeur.",
                  editorName,
                )
          }
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => props.onChoose("mirador")}
        >
          Mirador
        </button>
      </span>
      <span className={cx("mi-chat-project-status", place === "mirador" && "is-strong")}>
        {place !== "mirador"
          ? t("envoi depuis {0}", editorName)
          : outlives
            ? t("continue quand Mirador quitte")
            : t("s’arrête quand Mirador quitte")}
      </span>
    </div>
  );
}

// MARK: - A screen of Claude Code's

/**
 * A screen Claude Code shows in its terminal before going on (trust the folder, the theme, a
 * login): its words, and its buttons, which send the key only on a click. Drawn as the
 * conversation's requests are, above the composer.
 */
export function ChatTerminalDialogCard(props: {
  dialog: TerminalDialogView;
  /** The conversation's callsign, for the tab. */
  callsign: string;
  busy: boolean;
  onAnswer: (index: number) => void;
  onStop: () => void;
}) {
  const { dialog } = props;
  return (
    <Strip
      callsign={props.callsign}
      word={t("Terminal")}
      tone="signal"
      label={t("Claude Code attend dans son terminal, {0}", dialog.title)}
    >
      <div className="mi-strip-head">
        <span className="mi-strip-title">{dialog.title}</span>
      </div>
      <p className="mi-strip-text">{dialog.detail}</p>
      {/* The command a permission asks for, as the terminal shows it. */}
      {dialog.prompt.length > 0 ? <pre className="mi-strip-code is-wrap">{dialog.prompt.join("\n")}</pre> : null}
      <div className="mi-strip-actions">
        {dialog.actions.map((title, index) => (
          <Button
            key={title}
            variant={index === 0 ? "primary" : "deny"}
            disabled={props.busy}
            onClick={() => props.onAnswer(index)}
          >
            {title}
          </Button>
        ))}
        <span className="mi-spacer" />
        {props.busy ? <Busy /> : null}
        {dialog.actions.length === 0 ? (
          <Button variant="secondary" disabled={props.busy} onClick={props.onStop}>
            {t("Arrêter la session")}
          </Button>
        ) : null}
      </div>
    </Strip>
  );
}

// MARK: - Under the composer

function TerminalIcon(props: { size?: number }) {
  const size = props.size ?? 12;
  return (
    <svg
      width={size}
      height={size}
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
  );
}

/** Where the session stands, and « Interrompre » / « Arrêter ». */
export function ChatHostedControls(props: {
  state: HostedState;
  /** « Ctrl . ». */
  interruptShortcut: string;
  onInterrupt: () => void;
  onStop: () => void;
}) {
  const { state } = props;
  return (
    <div className="mi-hosted-controls">
      <TerminalIcon />
      <span className="mi-hosted-status">{state.statusLabel}</span>
      {state.busy ? <Busy /> : null}
      <Button
        variant="quiet"
        size="sm"
        disabled={state.busy}
        title={t("Interrompre le tour de Claude, comme Échap dans son terminal ({0})", props.interruptShortcut)}
        onClick={props.onInterrupt}
      >
        {t("Interrompre")}
        <KeyCap text={props.interruptShortcut} />
      </Button>
      <Button
        variant="secondary"
        size="sm"
        disabled={state.busy}
        title={t("Arrêter la session : Claude Code se ferme comme à la fermeture de son terminal")}
        onClick={props.onStop}
      >
        {t("Arrêter")}
      </Button>
    </div>
  );
}

/**
 * A session Mirador ran, stopped since: how it ended (the terminal's last lines when it ended on
 * its own), and « Reprendre dans Cursor ».
 */
export function ChatHostedStopped(props: { state: HostedState; onResume: () => void }) {
  const { state } = props;
  return (
    <div className="mi-hosted-stopped">
      <div className="mi-chat-info">
        <TerminalIcon size={14} />
        <p>{state.statusLabel}</p>
        {state.busy ? <Busy /> : null}
        <button type="button" className="mi-chat-fill-btn" disabled={state.busy} onClick={props.onResume}>
          {t("Reprendre dans {0}", state.editorName)}
        </button>
      </div>
      {state.screenTail.length > 0 ? (
        <pre className="mi-hosted-tail" aria-label={t("Dernières lignes du terminal")}>
          {state.screenTail.join("\n")}
        </pre>
      ) : null}
    </div>
  );
}

/** « Reprendre dans Cursor » in the header, while the session runs in Mirador: stopped here first. */
export function HostedResumeButton(props: { state: HostedState; onResume: () => void }) {
  return (
    <button
      type="button"
      className="mi-chat-fill-btn"
      disabled={props.state.busy}
      title={t("Arrêter la session dans Mirador, puis rouvrir la conversation dans {0}", props.state.editorName)}
      onClick={props.onResume}
    >
      {t("Reprendre dans {0}", props.state.editorName)}
    </button>
  );
}
