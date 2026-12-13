// « Dictée » in the chat's composer (the Mac's `ChatDictation` and `ChatDictationViews`): the
// microphone button or Ctrl+Maj+D records, the engine chosen in Réglages › Dictée turns the voice
// into text, the text goes into the field where the caret was, and « Relecture par Haiku » may
// then correct it. Nothing is ever sent: the user sends with ↩, as any message. The microphone,
// the conversion, the engines, the review and where the text goes are the shell's and the core's
// (src-tauri/src/dictation.rs, core `dictation`); this file only keeps where a dictation stands.
import { useCallback, useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { api, errorText } from "../api";
import type { DictationFix, DictationSetupView, Platform } from "../types";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { currentLanguage, t, tk } from "../i18n";

/** Where a dictation is. */
export type DictationPhase =
  | { kind: "idle" }
  /** The engine checked, the microphone opening. */
  | { kind: "preparing" }
  | { kind: "recording"; since: number }
  /** The recording with the engine. */
  | { kind: "transcribing" }
  /** « Relecture par Haiku » on the text written. */
  | { kind: "reviewing" };

/** Why a dictation stopped, under the field: a sentence, and where it is fixed. */
export interface DictationIssue {
  message: string;
  fix: DictationFix | null;
}

/** What the composer draws and calls. */
export interface DictationControl {
  phase: DictationPhase;
  /** The voice's loudness, 0 to 1, while recording. */
  level: number;
  /** « Ctrl+Maj+D ». */
  shortcut: string;
  /** Recording or waiting for its text: the field keeps its text until the dictated one is in. */
  holdsField: boolean;
  /** Where the caret goes once a text is in (the composer applies it once per serial). */
  caret: { key: string; at: number; serial: number } | null;
  /** The button or the shortcut: starts with the field's selection, or stops and writes. */
  toggle: (start: number, end: number) => void;
  /** ↩ or Échap while dictating: the recording stops (its text goes in), the opening is dropped. */
  interrupt: () => void;
  /** Ctrl+Z just after the review: back to the raw text. True when it did. */
  undoReview: () => boolean;
  /** Ctrl+Maj+D (⇧⌘D on a Mac, in development). */
  isShortcut: (event: KeyboardEvent | ReactKeyboardEvent) => boolean;
}

/** One dictation, from the button to the text in the field. */
interface Run {
  serial: number;
  /** The draft it is for, and the field's selection when it started (UTF-16). */
  key: string;
  start: number;
  end: number;
  setup: DictationSetupView | null;
  limit: number | null;
}

const NO_CORE: DictationIssue = { message: tk("Le cœur de Mirador n’a pas démarré."), fix: null };
const NOTHING_HEARD: DictationIssue = { message: tk("Aucune parole reconnue."), fix: null };
/** Between two readings of the voice's loudness. */
const LEVEL_INTERVAL = 90;

/** The language dictated: the system's (« fr-FR »), the interface's when the web view does not tell. */
function language(): string {
  return navigator.language || currentLanguage();
}

export function dictationShortcut(platform: Platform | undefined): string {
  return platform === "macos" ? "⇧⌘D" : t("Ctrl+Maj+D");
}

/**
 * The chat's dictation: one at a time, in the composer shown (`draftKey`, while `shown`). Should the
 * field go away before the text is in (the chat closed, another conversation shown), the text goes
 * at the end of the draft it was for.
 */
export function useDictation(props: {
  draftKey: string;
  /** The composer of `draftKey` is on screen. */
  shown: boolean;
  platform: Platform | undefined;
  getDraft: (key: string) => string;
  setDraft: (key: string, text: string) => void;
}): DictationControl & { issue: DictationIssue | null; clearIssue: () => void } {
  const [phase, setPhase] = useState<DictationPhase>({ kind: "idle" });
  const [level, setLevel] = useState(0);
  const [issue, setIssue] = useState<DictationIssue | null>(null);
  const [caret, setCaret] = useState<DictationControl["caret"]>(null);
  const run = useRef<Run | null>(null);
  const serial = useRef(0);
  /** The draft right after the review, and the one before it: Ctrl+Z goes back. */
  const review = useRef<{ key: string; reviewed: string; raw: string } | null>(null);
  const where = useRef({ draftKey: props.draftKey, shown: props.shown });
  where.current = { draftKey: props.draftKey, shown: props.shown };
  const draftAccess = useRef({ get: props.getDraft, set: props.setDraft });
  draftAccess.current = { get: props.getDraft, set: props.setDraft };
  const phaseRef = useRef(phase);
  phaseRef.current = phase;

  const current = (candidate: Run) => run.current?.serial === candidate.serial;

  const close = useCallback((candidate: Run) => {
    if (run.current?.serial !== candidate.serial) return;
    if (candidate.limit !== null) window.clearTimeout(candidate.limit);
    run.current = null;
    setPhase({ kind: "idle" });
    setLevel(0);
  }, []);

  const fail = useCallback(
    (candidate: Run, reason: DictationIssue) => {
      if (run.current?.serial !== candidate.serial) return;
      setIssue(reason);
      close(candidate);
    },
    [close],
  );

  const moveCaret = (key: string, at: number) => {
    serial.current += 1;
    setCaret({ key, at, serial: serial.current });
  };

  /** The recording stops and its text is written, then reviewed when « Relecture par Haiku » is on. */
  const stop = useCallback(async () => {
    const candidate = run.current;
    if (!candidate || phaseRef.current.kind !== "recording") return;
    if (candidate.limit !== null) window.clearTimeout(candidate.limit);
    candidate.limit = null;
    setPhase({ kind: "transcribing" });
    setLevel(0);
    const result = await api
      .dictationStop(language())
      .catch((error): { kind: "issue"; message: string; fix: null } => ({
        kind: "issue",
        message: errorText(error),
        fix: null,
      }));
    if (!current(candidate)) return;
    if (result.kind === "issue") return fail(candidate, { message: result.message, fix: result.fix });
    const text = result.text;
    if (text.trim() === "") return fail(candidate, NOTHING_HEARD);
    const { get, set } = draftAccess.current;
    const draft = get(candidate.key);
    const inField = where.current.shown && where.current.draftKey === candidate.key;
    let written: { start: number; end: number; text: string } | null = null;
    try {
      if (inField) {
        const spliced = await api.dictationInsert(draft, candidate.start, candidate.end, text);
        if (!current(candidate)) return;
        set(candidate.key, spliced.draft);
        moveCaret(candidate.key, spliced.end);
        written = { start: spliced.start, end: spliced.end, text: spliced.draft.slice(spliced.start, spliced.end) };
      } else {
        set(candidate.key, await api.dictationAppend(draft, text));
      }
    } catch (error) {
      return fail(candidate, { message: errorText(error), fix: null });
    }
    if (!candidate.setup?.reviews || !written) return close(candidate);
    setPhase({ kind: "reviewing" });
    const reviewed = await api.dictationReview(text).catch(() => null);
    if (!current(candidate)) return;
    if (reviewed?.reviewed && reviewed.text !== text) {
      const before = draftAccess.current.get(candidate.key);
      const swapped = await api
        .dictationReplace(before, written.start, written.end, written.text, reviewed.text)
        .catch(() => null);
      // Not if the user changed the field meanwhile.
      if (swapped && current(candidate) && draftAccess.current.get(candidate.key) === before) {
        draftAccess.current.set(candidate.key, swapped.draft);
        if (where.current.shown && where.current.draftKey === candidate.key) moveCaret(candidate.key, swapped.end);
        review.current = { key: candidate.key, reviewed: swapped.draft, raw: before };
      }
    }
    close(candidate);
    // `current` and `fail` only read refs.
  }, []);

  /** Everything dropped: the opening, the recording (the raw text stays when the review runs). */
  const cancel = useCallback(() => {
    const candidate = run.current;
    if (!candidate) return;
    const recording = phaseRef.current.kind === "preparing" || phaseRef.current.kind === "recording";
    close(candidate);
    if (recording) api.dictationCancel().catch(() => undefined);
  }, [close]);

  const start = useCallback(
    async (key: string, selection: { start: number; end: number }) => {
      cancel();
      setIssue(null);
      review.current = null;
      serial.current += 1;
      const candidate: Run = { serial: serial.current, key, ...selection, setup: null, limit: null };
      run.current = candidate;
      setPhase({ kind: "preparing" });
      const setup = await api.dictationSetup().catch(() => null);
      if (!current(candidate)) return;
      if (!setup) return fail(candidate, NO_CORE);
      if (setup.unavailable) return fail(candidate, { message: setup.unavailable, fix: setup.fix });
      try {
        await api.dictationStart();
      } catch (error) {
        return fail(candidate, { message: errorText(error), fix: null });
      }
      // Cancelled while the microphone opened.
      if (!current(candidate)) {
        api.dictationCancel().catch(() => undefined);
        return;
      }
      candidate.setup = setup;
      candidate.limit = window.setTimeout(() => void stop(), setup.maxSeconds * 1000);
      setPhase({ kind: "recording", since: Date.now() });
    },
    // `current` and `fail` only read refs.
    [cancel, stop],
  );

  // The meter follows the voice while recording.
  const recording = phase.kind === "recording";
  useEffect(() => {
    if (!recording) return undefined;
    let alive = true;
    const timer = window.setInterval(() => {
      api
        .dictationLevel()
        .then((value) => {
          if (alive) setLevel(value);
        })
        .catch(() => undefined);
    }, LEVEL_INTERVAL);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [recording]);

  // The composer goes away (the chat closes, another conversation shows): the recording stops and
  // its text goes to the draft it was for; a microphone still opening is dropped.
  useEffect(() => {
    const candidate = run.current;
    if (!candidate || (props.shown && props.draftKey === candidate.key)) return;
    if (phaseRef.current.kind === "recording") void stop();
    else if (phaseRef.current.kind === "preparing") cancel();
  }, [props.shown, props.draftKey, stop, cancel]);

  // Mirador's window goes: nothing keeps recording.
  useEffect(
    () => () => {
      if (run.current) api.dictationCancel().catch(() => undefined);
    },
    [],
  );

  const toggle = (selectionStart: number, selectionEnd: number) => {
    switch (phaseRef.current.kind) {
      case "idle":
      case "reviewing":
        void start(where.current.draftKey, { start: selectionStart, end: selectionEnd });
        return;
      case "recording":
        void stop();
        return;
      case "preparing":
        cancel();
        return;
      case "transcribing":
        return;
    }
  };

  const interrupt = () => {
    if (phaseRef.current.kind === "recording") void stop();
    else if (phaseRef.current.kind === "preparing") cancel();
  };

  const undoReview = () => {
    const last = review.current;
    review.current = null;
    if (!last || draftAccess.current.get(last.key) !== last.reviewed) return false;
    draftAccess.current.set(last.key, last.raw);
    return true;
  };

  return {
    phase,
    level,
    issue,
    clearIssue: () => setIssue(null),
    shortcut: dictationShortcut(props.platform),
    holdsField: phase.kind === "preparing" || phase.kind === "recording" || phase.kind === "transcribing",
    caret,
    toggle,
    interrupt,
    undoReview,
    isShortcut: (event) => {
      const command = props.platform === "macos" ? event.metaKey : event.ctrlKey;
      return command && event.shiftKey && !event.altKey && event.key.toLowerCase() === "d";
    },
  };
}

// MARK: - Views

/** The microphone of the composer's toolbar: starts a dictation, stops it while recording. */
export function DictationButton(props: { dictation: DictationControl; enabled: boolean; onClick: () => void }) {
  const { phase, shortcut } = props.dictation;
  const label =
    phase.kind === "recording"
      ? t("Arrêter la dictée ({0} ou Échap) : le texte va dans le champ", shortcut)
      : phase.kind === "preparing"
        ? t("Annuler la dictée ({0})", shortcut)
        : phase.kind === "transcribing"
          ? t("Transcription en cours")
          : t("Dicter ({0}) : le texte va dans le champ, rien n’est envoyé", shortcut);
  const on = phase.kind !== "idle" && phase.kind !== "reviewing";
  return (
    <button
      type="button"
      className={cx("mi-chat-tool-btn", on && "is-on")}
      disabled={!props.enabled || phase.kind === "transcribing"}
      title={label}
      aria-label={label}
      aria-pressed={on}
      // The field keeps the keyboard focus (and its selection).
      onMouseDown={(event) => event.preventDefault()}
      onClick={props.onClick}
    >
      {phase.kind === "recording" ? (
        <svg width="10" height="10" viewBox="0 0 16 16" aria-hidden="true">
          <rect x="2.5" y="2.5" width="11" height="11" rx="2.5" fill="currentColor" />
        </svg>
      ) : (
        <svg
          width="15"
          height="15"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.4"
          strokeLinecap="round"
          strokeLinejoin="round"
          aria-hidden="true"
        >
          <rect x="5.5" y="1.75" width="5" height="8.5" rx="2.5" />
          <path d="M3.25 7.5a4.75 4.75 0 0 0 9.5 0M8 12.25v2" />
        </svg>
      )}
    </button>
  );
}

/** Beside the microphone: a quiet red dot, the time and the level while recording; « Transcription… », « Relecture… » after. */
export function DictationStatus(props: { dictation: DictationControl }) {
  const { phase, level } = props.dictation;
  switch (phase.kind) {
    case "idle":
      return null;
    case "preparing":
      return <BusyLine text={t("Ouverture du micro…")} />;
    case "transcribing":
      return <BusyLine text={t("Transcription…")} />;
    case "reviewing":
      return <BusyLine text={t("Relecture…")} />;
    case "recording":
      return (
        <span className="mi-dictation-status" role="status" aria-label={t("Dictée en cours")}>
          <span className="mi-dictation-dot" aria-hidden="true" />
          <DictationTimer since={phase.since} />
          <span className="mi-dictation-meter" aria-hidden="true">
            {WEIGHTS.map((weight, index) => (
              <span
                key={index}
                className={cx(level > 0.05 && "is-on")}
                style={{ height: `${3 + 11 * level * weight}px` }}
              />
            ))}
          </span>
        </span>
      );
  }
}

/** Five bars that follow the voice (still when silent). */
const WEIGHTS = [0.45, 0.8, 1, 0.7, 0.5];

function BusyLine(props: { text: string }) {
  return (
    <span className="mi-dictation-status is-busy" role="status">
      <Busy />
      {props.text}
    </span>
  );
}

/** « 0:07 », once a second while recording. */
function DictationTimer(props: { since: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, []);
  const seconds = Math.max(0, Math.floor((now - props.since) / 1000));
  return (
    <span className="mi-dictation-time">
      {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}
    </span>
  );
}

/** Why the dictation stopped, under the composer: the sentence in `danger`, and the way to Réglages when that is where it is fixed. */
export function DictationIssueLine(props: { issue: DictationIssue; onFix: (fix: DictationFix) => void }) {
  const { issue } = props;
  return (
    <div className="mi-chat-compose-error mi-dictation-issue" role="alert">
      <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path d="M8 2.5 14 13H2Z" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
        <path d="M8 6.5v3M8 11.3v.01" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
      <span className="mi-dictation-issue-text">{t(issue.message)}</span>
      {issue.fix ? (
        <button type="button" className="mi-dictation-issue-fix" onClick={() => props.onFix(issue.fix!)}>
          {issue.fix === "apiKeys" ? t("Clés API") : t("Réglages › Dictée")}
        </button>
      ) : null}
    </div>
  );
}
