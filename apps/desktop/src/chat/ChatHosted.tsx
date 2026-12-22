// « Sessions sans éditeur » in the chat (the Mac's `ChatHosted`): Claude Code runs in a
// terminal Mirador owns, and the chat is its window. What runs it is the core's (`hosted`, through
// src-tauri/src/hosted.rs); these views show where it stands and offer the user's buttons. Nothing
// is written into the terminal without a click or ↩, and no screen of Claude Code is answered
// without a click.
import type { ReactNode } from "react";
import type { HostedSessionView, PermissionMode, Platform, TerminalDialogView } from "../types";
import { Button } from "../components/Button";
import { Busy } from "../components/Layout";
import { KeyCap, Strip } from "../components/Tower";
import { t } from "../i18n";
import { ChipMenu } from "./launch/TaskLines";
import type { PermissionModeOption } from "./launch/types";

/** A session Mirador started, as the composer shows it. */
export interface HostedState {
  running: boolean;
  /** « Lancée dans Mirador, arrêtée quand Mirador quitte », or how it ended; who pays first, for a key. */
  statusLabel: string;
  /** A key pays (« API · DeepSeek »). */
  accountLabel: string | null;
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
    statusLabel: withAccount(view.accountLabel, view.statusLabel),
    accountLabel: view.accountLabel,
    dialog: view.running ? view.dialog : null,
    screenTail: view.screenTail,
    editorName: view.editorName,
    sending,
    busy,
  };
}

/** A session Mirador ran before it last quit: stopped, its conversation kept. */
export function stoppedHostedState(editorName: string, accountLabel: string | null, busy: boolean): HostedState {
  return {
    running: false,
    statusLabel: withAccount(accountLabel, t("Lancée dans Mirador, arrêtée quand Mirador a quitté.")),
    accountLabel,
    dialog: null,
    screenTail: [],
    editorName,
    sending: false,
    busy,
  };
}

const withAccount = (account: string | null, status: string) => [account, status].filter(Boolean).join(" · ");

/** What the hosted session's buttons do (each after a click). */
export interface HostedActions {
  interrupt: (sessionId: string) => void;
  stop: (sessionId: string) => void;
  resume: (sessionId: string) => void;
  /** A screen's button: the session, the screen it answers, the button's index. */
  answer: (sessionId: string, dialog: TerminalDialogView, index: number) => void;
}

/**
 * Whether the sessions Mirador runs go on when it quits: on Linux (and macOS) a keeper process
 * holds each one's terminal (`hosted::keeper` in the core); not on Windows yet.
 */
export function sessionsOutliveMirador(platform: Platform): boolean {
  return platform !== "windows";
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

/**
 * The mode of a session running in Mirador, and the list that changes it: Claude Code stops between
 * two turns and takes the same conversation up again. « Autorisations : Auto », in words: a closed
 * padlock would read as a mode that cannot be changed. The open one is « Accès complet ».
 */
export function HostedModeMenu(props: {
  mode: PermissionMode | null;
  /** « Auto »; empty until Claude Code has told it. */
  label: string;
  options: PermissionModeOption[];
  /** Claude works: « Accès complet » starts it again, between two turns only. */
  working: boolean;
  /** Claude waits for the user, or a change is under way: not now. */
  locked: boolean;
  onChoose: (mode: PermissionMode) => void;
}) {
  const { mode, locked, label } = props;
  const full = mode === "fullAccess";
  return (
    <ChipMenu
      title={label === "" ? t("Autorisations") : full ? label : t("Autorisations : {0}", label)}
      help={
        locked
          ? t("Claude attend ta réponse : le mode se change juste après")
          : t("Mode d’autorisation de la session, changé tout de suite")
      }
      icon={full ? "unlock" : undefined}
      disabled={locked}
      items={props.options.flatMap((option) => {
        const other = option.mode;
        if (other === null) return [];
        const later = props.working && other === "fullAccess" && !full ? t("Une fois le tour de Claude fini") : null;
        const unavailable = option.unavailable ?? later;
        return {
          label: option.label,
          detail: unavailable ?? option.detail,
          checked: other === mode,
          disabled: unavailable !== null,
          onSelect: () => {
            if (other !== mode) props.onChoose(other);
          },
        };
      })}
    />
  );
}

/** Where the session stands, its permission mode, and « Interrompre » / « Arrêter ». */
export function ChatHostedControls(props: {
  state: HostedState;
  mode: ReactNode;
  /** « Ctrl . ». */
  interruptShortcut: string;
  onInterrupt: () => void;
  onStop: () => void;
}) {
  const { state } = props;
  return (
    <div className="mi-hosted-controls">
      <TerminalIcon />
      <span className="mi-hosted-status" title={state.statusLabel}>
        {state.statusLabel}
      </span>
      {props.mode}
      <span className="mi-spacer" />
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
 * its own), « Continuer dans Mirador » (the same conversation, in a new terminal) and « Reprendre
 * dans Cursor ».
 */
export function ChatHostedStopped(props: { state: HostedState; onContinue: () => void; onResume: () => void }) {
  const { state } = props;
  return (
    <div className="mi-hosted-stopped">
      <div className="mi-chat-info">
        <TerminalIcon size={14} />
        <p>{state.statusLabel}</p>
        {state.busy ? <Busy /> : null}
        <button
          type="button"
          className="mi-chat-fill-btn"
          disabled={state.busy}
          title={t("La même conversation reprend ici, dans un nouveau terminal de Mirador")}
          onClick={props.onContinue}
        >
          {t("Continuer dans Mirador")}
        </button>
        <button
          type="button"
          className="mi-chat-fill-btn"
          disabled={state.busy}
          title={
            state.accountLabel === null
              ? undefined
              : t("Dans l’éditeur, la suite se fait avec le compte que Claude Code y utilise, plus avec cette clé.")
          }
          onClick={props.onResume}
        >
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
