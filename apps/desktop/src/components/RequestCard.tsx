// A request (bundle.js `RequestCard`), as a strip of the « tour de contrôle »: the signal tab
// with the workspace's callsign and the kind of request, then the session, what Claude waits
// for, the detail as code and the actions; in the window, the session's figures in ruled boxes
// at the right. Two tones: « window » and « notch » (the floating window's black). Always read in
// the same order; one filled button per strip; every action follows a click. « Contexte », in the
// head, opens what Claude wrote just before the request (read by the core in the transcript).
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api } from "../api";
import { Inline } from "../chat/markdown";
import { t } from "../i18n";
import type { QuestionView, RequestAction, RequestView, SessionView } from "../types";
import { Button } from "./Button";
import { cx } from "./cx";
import { Icon } from "./Icon";
import { MenuButton } from "./Menu";
import {
  answersOf,
  answerText,
  cancelOther,
  choose,
  chosenOption,
  confirm,
  initialFlow,
  isAnswered,
  isComplete,
  othersWait,
  setOther,
  show,
  shown,
  tabTitle,
  toggle,
  type QuestionFlowState,
} from "./questionFlow";
import { Segmented } from "./Segmented";
import { metaItems, Strip } from "./Tower";

export function RequestCard(props: {
  request: RequestView;
  tone?: "window" | "notch";
  /** The request's session, for its figures (model, context, tokens, cost). */
  session?: SessionView | null;
  /** Opens the workspace page; absent on that page and in the floating window. */
  onSelectWorkspace?: () => void;
  /**
   * The floating window's queue: the strip may be shorter than its content, which then scrolls
   * between its head and its actions.
   */
  capped?: boolean;
  onAction: (action: RequestAction) => void;
}) {
  const { request } = props;
  const notch = props.tone === "notch";
  const kind = kindLabel(request);
  const title = request.session || request.project;
  const [context, setContext] = useState<ContextState>({ step: "hidden" });
  // Read again at each opening: the transcript may have grown.
  const toggleContext = () => {
    if (context.step !== "hidden") {
      setContext({ step: "hidden" });
      return;
    }
    setContext({ step: "loading" });
    api
      .requestContext(request.sessionId, request.receivedAt)
      .catch(() => null)
      .then((text) => setContext((current) => (current.step === "loading" ? { step: "shown", text } : current)));
  };
  const terminal = request.kind === "terminal" ? request.terminal : null;
  // In the notch, the context (under the sentence, as on the Mac); then the command, file or URL.
  // A terminal's screen: what it means, then its prompt whole (what « Autoriser » accepts).
  const lead = (
    <>
      {context.step !== "hidden" && notch ? <ContextBox state={context} notch={true} /> : null}
      {terminal?.detail ? <p className="mi-strip-text">{terminal.detail}</p> : null}
      {request.detail ? <CodeBlock text={request.detail} notch={notch} whole={terminal !== null} /> : null}
    </>
  );
  const open = (
    <OpenLink
      label={
        request.kind === "question" ? t("Répondre dans {0}", request.opensIn) : t("Ouvrir dans {0}", request.opensIn)
      }
      onClick={() => props.onAction({ type: "open" })}
    />
  );

  return (
    <Strip
      callsign={request.callsign || request.project.toUpperCase()}
      word={kind}
      tone="signal"
      notch={notch}
      meta={notch ? undefined : metaItems(props.session?.tokens)}
      label={`${kind}, ${request.label}`}
      className={props.capped ? "is-capped" : undefined}
    >
      <div className="mi-strip-head">
        {props.onSelectWorkspace ? (
          <button
            type="button"
            className="mi-strip-title is-link"
            title={t("Voir le workspace {0}", request.project)}
            onClick={props.onSelectWorkspace}
          >
            {title}
          </button>
        ) : (
          <span className="mi-strip-title">{title}</span>
        )}
        {/* A terminal's screen is no message of Claude's: nothing before it to read. */}
        {request.sessionId && request.kind !== "terminal" ? (
          <ContextButton open={context.step !== "hidden"} notch={notch} onClick={toggleContext} />
        ) : null}
        <span className="mi-strip-time">{meta(request, notch)}</span>
      </div>
      {/* Under the head in the window. */}
      {context.step !== "hidden" && !notch ? <ContextBox state={context} notch={false} /> : null}
      {request.kind !== "question" || request.questions.length === 0 ? (
        <p className="mi-strip-text">{request.sentence}</p>
      ) : null}
      {/* What scrolls when the strip is capped: the context and the code (with the question). */}
      {request.kind === "question" ? null : <div className="mi-strip-scroll">{lead}</div>}
      {request.kind === "permission" ? (
        <div className="mi-strip-actions">
          <Button variant="primary" size={notch ? "sm" : "md"} onClick={() => props.onAction({ type: "allow" })}>
            {t("Autoriser")}
          </Button>
          <AlwaysButton
            rules={request.rules}
            notch={notch}
            label={notch ? t("Toujours") : t("Toujours autoriser")}
            onPick={(rule) => props.onAction({ type: "always", rule })}
          />
          <Button variant="deny" size={notch ? "sm" : "md"} onClick={() => props.onAction({ type: "deny" })}>
            {t("Refuser")}
          </Button>
          <span className="mi-spacer" />
          {open}
        </div>
      ) : terminal ? (
        <div className="mi-strip-actions">
          {/* The first is the main one, the others say no (« Refuser »), as in the chat. */}
          {terminal.actions.map((title, index) => (
            <Button
              key={title}
              variant={index === 0 ? "primary" : "deny"}
              size={notch ? "sm" : "md"}
              onClick={() => props.onAction({ type: "terminal", action: index })}
            >
              {title}
            </Button>
          ))}
          <span className="mi-spacer" />
          {open}
        </div>
      ) : request.kind === "question" ? (
        <QuestionFlow
          key={request.id}
          questions={request.questions}
          notch={notch}
          lead={lead}
          open={open}
          onAnswer={(answers) => props.onAction({ type: "answer", answers })}
        />
      ) : request.editorPrompt ? (
        // A permission waiting in the editor: Mirador cannot give it. The core's words where
        // the decisions would be, and the way to the editor as the strip's one filled button.
        <div className="mi-strip-actions">
          <p className="mi-strip-text">{request.editorPrompt}</p>
          <span className="mi-spacer" />
          <Button variant="primary" size={notch ? "sm" : "md"} onClick={() => props.onAction({ type: "open" })}>
            {t("Ouvrir dans {0}", request.opensIn)}
          </Button>
        </div>
      ) : (
        <div className="mi-strip-actions">
          <span className="mi-spacer" />
          {open}
        </div>
      )}
    </Strip>
  );
}

/** Where a request's context stands: closed, being read, or shown (null: Claude wrote nothing). */
type ContextState = { step: "hidden" } | { step: "loading" } | { step: "shown"; text: string | null };

/** « Contexte ⌄ »: compact and quiet, in the strip's head. */
function ContextButton(props: { open: boolean; notch: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      className={cx("mi-btn", "mi-btn--quiet", "mi-btn--sm", "mi-context-btn", props.notch && "is-notch")}
      aria-expanded={props.open}
      aria-label={props.open ? t("Masquer le contexte") : t("Afficher le contexte")}
      title={props.open ? t("Masquer le contexte") : t("Ce que Claude a écrit juste avant cette demande")}
      onClick={props.onClick}
    >
      {t("Contexte")}
      <svg width="9" height="9" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path
          d={props.open ? "M3.5 10.5 8 6l4.5 4.5" : "M3.5 6 8 10.5 12.5 6"}
          stroke="currentColor"
          strokeWidth="2.2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </button>
  );
}

/** Past about twelve lines, the box keeps a fixed height and scrolls, its end in view. */
function isLongContext(text: string): boolean {
  return text.length > 900 || text.split("\n").length > 12;
}

/** What Claude wrote before the request, on `sunken`: whole when short, else its end. */
function ContextBox(props: { state: ContextState; notch: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const text = props.state.step === "shown" ? props.state.text : null;
  const long = text !== null && isLongContext(text);
  // The last lines are the ones the request follows.
  useLayoutEffect(() => {
    if (long && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [long, text]);
  return (
    <div ref={box} className={cx("mi-context", props.notch && "is-notch", long && "is-long")}>
      {props.state.step === "loading" ? (
        <span className="mi-context-quiet">{t("Lecture de la conversation…")}</span>
      ) : text === null ? (
        <span className="mi-context-quiet">{t("Claude n’a rien écrit avant cette demande.")}</span>
      ) : (
        <p className="mi-context-text">
          <Inline source={text} />
        </p>
      )}
    </div>
  );
}

export function kindLabel(request: RequestView): string {
  switch (request.kind) {
    case "permission":
      return t("Autorisation");
    case "question":
      return t("Question");
    case "notice":
      // A permission Claude Code shows in the editor is one, though Mirador cannot give it.
      return request.editorPrompt ? t("Autorisation") : t("Notification");
    case "terminal":
      return t("Terminal");
  }
}

/** « Bash · sous-agent · il y a 4 min »; in the floating window, the time alone. */
function meta(request: RequestView, notch: boolean): string {
  const parts: string[] = [];
  if (!notch && request.tool && (request.kind === "permission" || request.editorPrompt)) parts.push(request.tool);
  if (request.fromSubagent) parts.push(t("sous-agent"));
  parts.push(request.receivedLabel);
  return parts.join(" · ");
}

/** « Ouvrir dans Cursor ↗ »: in discreet ink, the color stays on what waits. */
export function OpenLink(props: { label: string; onClick: () => void }) {
  return (
    <button type="button" className="mi-open-link" onClick={props.onClick}>
      {props.label}
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path d="M5.5 10.5l5-5M6.5 5.5h4v4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
    </button>
  );
}

/**
 * The command, file or URL, as is: it is what the user authorizes. In the floating window it
 * wraps and scrolls past six lines; in the window it holds one line, and a click shows it whole.
 * `whole`: shown whole from the start (a terminal's prompt, several lines).
 */
function CodeBlock(props: { text: string; notch: boolean; whole?: boolean }) {
  const [expanded, setExpanded] = useState(false);
  if (props.notch || props.whole) return <pre className="mi-strip-code is-wrap">{props.text}</pre>;
  return (
    <pre
      className={cx("mi-strip-code", expanded && "is-expanded")}
      title={props.text}
      onClick={() => setExpanded(!expanded)}
    >
      {props.text}
    </pre>
  );
}

/** « Toujours autoriser » adds the first rule; with several, a menu says which one. */
function AlwaysButton(props: { rules: string[]; notch: boolean; label: string; onPick: (rule: number) => void }) {
  const size = props.notch ? "sm" : "md";
  if (props.rules.length <= 1) {
    return (
      <Button
        size={size}
        variant="secondary"
        disabled={props.rules.length === 0}
        title={props.rules[0]}
        onClick={() => props.onPick(0)}
      >
        {props.label}
      </Button>
    );
  }
  return (
    <MenuButton
      notch={props.notch}
      items={props.rules.map((rule, index) => ({ label: rule, code: true, onSelect: () => props.onPick(index) }))}
      trigger={(open, toggle) => (
        <Button size={size} variant="secondary" selected={open} onClick={toggle}>
          {props.label}
        </Button>
      )}
    />
  );
}

/**
 * Claude's questions. One question: a single choice answers on click; a multiple choice ticks
 * options, then « Envoyer ». Several: a tab per question (its short title, a check once
 * answered); an answer is recorded, then the next question without one shows, and nothing leaves
 * before « Envoyer les réponses ». « Autre réponse », after the options, turns into a text field:
 * ↩ records the text typed as the answer (with a multiple choice, after the options ticked,
 * joined by « , »).
 */
function QuestionFlow(props: {
  questions: QuestionView[];
  notch: boolean;
  /** The context and the code, which scroll with the question. */
  lead: ReactNode;
  open: ReactNode;
  onAnswer: (answers: Record<string, string>) => void;
}) {
  const { questions } = props;
  const [flow, setFlow] = useState<QuestionFlowState>(initialFlow);
  /** « Autre réponse » is a field (else a row). */
  const [writing, setWriting] = useState(false);
  /** The option under the pointer or the keyboard: its preview is the one shown. */
  const [focused, setFocused] = useState<string | null>(null);
  const [sent, setSent] = useState(false);
  const question = questions[flow.index];
  const tabs = questions.length > 1;

  if (!question) {
    return (
      <>
        <div className="mi-strip-scroll">{props.lead}</div>
        <div className="mi-strip-actions">
          <span className="mi-spacer" />
          {props.open}
        </div>
      </>
    );
  }

  const answer = shown(flow);
  const showTab = (next: QuestionFlowState) => {
    setFlow(next);
    if (next.index !== flow.index) setFocused(null);
    setWriting(shown(next).other !== "");
  };
  const send = (state: QuestionFlowState) => {
    if (sent || !isComplete(questions, state)) return;
    setSent(true);
    setWriting(false);
    props.onAnswer(answersOf(questions, state));
  };
  // One question: its answer leaves at once, as before. Several: they wait for « Envoyer les réponses ».
  const recorded = (next: QuestionFlowState) => {
    showTab(next);
    if (!tabs) send(next);
  };
  const pick = (option: string) => {
    if (question.multiSelect) setFlow(toggle(flow, option));
    else recorded(choose(questions, flow, option));
  };
  const confirmShown = () => {
    const next = confirm(questions, flow);
    if (next) recorded(next);
  };
  const otherText = answer.other.trim();
  const multipleAnswer = answerText(question, answer);
  const chosen = chosenOption(questions, flow);
  // One question: « Envoyer ». Several: « Suivant » while another waits, else « Valider ».
  const confirmLabel = !tabs ? t("Envoyer") : othersWait(questions, flow) ? t("Suivant") : t("Valider");

  // As in Claude Code: when options come with a preview, the one under the pointer shows at
  // the right (else the first one that has one).
  const details = question.details ?? [];
  const detailOf = (label: string) => details.find((d) => d.label === label);
  const hasPreviews = details.some((d) => d.preview);
  const previewed = (focused ? detailOf(focused) : undefined) ?? details.find((d) => d.preview);

  return (
    <div className="mi-question">
      {tabs ? (
        <Segmented
          label={t("Questions")}
          className="mi-question-tabs"
          value={String(flow.index)}
          options={questions.map((_, position) => ({ value: String(position), label: tabTitle(questions, position) }))}
          checked={
            new Set(
              questions.flatMap((_, position) => (isAnswered(questions, flow, position) ? [String(position)] : [])),
            )
          }
          onChange={(value) => showTab(show(flow, Number(value)))}
        />
      ) : null}
      <div className="mi-strip-scroll">
        {props.lead}
        <div className="mi-question-head">
          <span className="mi-question-text">{question.question}</span>
          {!tabs && question.header ? <span className="mi-question-step">{question.header}</span> : null}
        </div>
        <div className={cx(hasPreviews && "mi-options-split")}>
          <div className="mi-options">
            {question.options.map((option, position) => {
              const ticked = question.multiSelect && answer.options.includes(option);
              const isChosen = chosen === option;
              return (
                <button
                  key={option}
                  type="button"
                  className={cx("mi-option", ticked && "is-ticked", isChosen && "is-chosen")}
                  disabled={sent}
                  aria-pressed={question.multiSelect ? ticked : isChosen}
                  onClick={() => pick(option)}
                  onMouseEnter={() => setFocused(option)}
                  onFocus={() => setFocused(option)}
                >
                  {question.multiSelect ? (
                    <span className={cx("mi-option-box", ticked && "is-on")} aria-hidden="true">
                      {ticked ? (
                        <svg width="10" height="10" viewBox="0 0 16 16" fill="none">
                          <path
                            d="M3 8.5 6.5 12 13 4.5"
                            stroke="currentColor"
                            strokeWidth="2.4"
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          />
                        </svg>
                      ) : null}
                    </span>
                  ) : (
                    <kbd className="mi-keycap" aria-hidden="true">
                      {position + 1}
                    </kbd>
                  )}
                  <span className="mi-option-text">
                    {option}
                    {detailOf(option)?.description ? (
                      <span className="mi-option-desc">{detailOf(option)?.description}</span>
                    ) : null}
                  </span>
                  {isChosen ? <Icon name="check" size={12} w={2} className="mi-option-chosen" /> : null}
                </button>
              );
            })}
            {!writing ? (
              <button type="button" className="mi-option is-other" disabled={sent} onClick={() => setWriting(true)}>
                <span className="mi-option-lead" aria-hidden="true">
                  <svg width="12" height="12" viewBox="0 0 16 16" fill="none">
                    <path d="M4 8h8M8 4v8" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
                  </svg>
                </span>
                <span className="mi-option-text">{t("Autre réponse")}</span>
              </button>
            ) : (
              <label className="mi-option is-field">
                <input
                  className="mi-option-input"
                  autoFocus
                  value={answer.other}
                  disabled={sent}
                  placeholder={t("Autre réponse")}
                  aria-label={t("Autre réponse")}
                  onChange={(event) => setFlow(setOther(questions, flow, event.target.value))}
                  onKeyDown={(event) => {
                    if (event.nativeEvent.isComposing) return;
                    if (event.key === "Enter") {
                      event.preventDefault();
                      if (question.multiSelect ? multipleAnswer !== null : otherText !== "") confirmShown();
                    } else if (event.key === "Escape") {
                      event.stopPropagation();
                      // Back to the recorded answer, if any.
                      const next = cancelOther(questions, flow);
                      setFlow(next);
                      setWriting(shown(next).other !== "");
                    }
                  }}
                />
                <kbd className="mi-keycap" aria-hidden="true">
                  ↩
                </kbd>
              </label>
            )}
          </div>
          {hasPreviews ? (
            <div className="mi-option-preview">
              <span className="mi-option-preview-label">
                {previewed ? t("Aperçu · {0}", previewed.label) : t("Aperçu")}
              </span>
              {previewed?.preview ? (
                <pre>{previewed.preview}</pre>
              ) : (
                <span className="mi-option-preview-empty">{t("Pas d’aperçu pour cette réponse.")}</span>
              )}
            </div>
          ) : null}
        </div>
      </div>
      <div className="mi-strip-actions">
        {question.multiSelect ? (
          <Button
            size={props.notch ? "sm" : "md"}
            variant={tabs ? "secondary" : "primary"}
            disabled={sent || multipleAnswer === null}
            onClick={confirmShown}
          >
            {confirmLabel}
          </Button>
        ) : null}
        {tabs ? (
          <Button
            size={props.notch ? "sm" : "md"}
            variant="primary"
            disabled={sent || !isComplete(questions, flow)}
            onClick={() => send(flow)}
          >
            {t("Envoyer les réponses")}
          </Button>
        ) : null}
        <span className="mi-spacer" />
        {props.open}
      </div>
    </div>
  );
}
