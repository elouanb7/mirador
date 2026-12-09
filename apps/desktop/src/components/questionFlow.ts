// Where the answers to a request's questions stand (the Mac's `QuestionFlowState`).
//
// With several questions, each one has a tab. An answer is recorded (a click on a single choice,
// the confirm button or ↩ otherwise), then the next question without one shows. Answers can be
// changed until « Envoyer les réponses », the only way they leave: nothing here sends. With one
// question, the card sends the answer as soon as it is recorded, as before.
import { t } from "../i18n";
import type { QuestionView } from "../types";

/** An answer to one question: the options chosen (clicked or ticked) and the free answer. */
export type QuestionAnswer = { options: string[]; other: string };

export type QuestionFlowState = {
  /** The question shown. */
  index: number;
  /** The answers recorded, by question. */
  recorded: Record<number, QuestionAnswer>;
  /** What was ticked or typed on a question since, not recorded yet. */
  edits: Record<number, QuestionAnswer>;
};

const EMPTY: QuestionAnswer = { options: [], other: "" };

export const initialFlow: QuestionFlowState = { index: 0, recorded: {}, edits: {} };

/** What the core receives: the options in the question's order, then the free answer, joined with ", ". */
export function answerText(question: QuestionView, answer: QuestionAnswer): string | null {
  const labels = question.options.filter((option) => answer.options.includes(option));
  const other = answer.other.trim();
  if (other) labels.push(other);
  return labels.length > 0 ? labels.join(", ") : null;
}

/** The words of a question's tab: its short title, else « Question 2 ». */
export function tabTitle(questions: QuestionView[], position: number): string {
  return questions[position]?.header || t("Question {0}", position + 1);
}

/** What a question shows: what was ticked or typed, else its recorded answer. */
export function shown(state: QuestionFlowState, position = state.index): QuestionAnswer {
  return state.edits[position] ?? state.recorded[position] ?? EMPTY;
}

/** The answer a question shows: ticked options and free answer (several); free answer, else the recorded option (one). */
function onScreen(questions: QuestionView[], state: QuestionFlowState, position: number): string | null {
  const question = questions[position];
  const answer = shown(state, position);
  if (question.multiSelect) return answerText(question, answer);
  const other = answer.other.trim();
  return other || state.recorded[position]?.options[0] || null;
}

/** A question has an answer when one was recorded and what it shows still says the same. */
export function isAnswered(questions: QuestionView[], state: QuestionFlowState, position: number): boolean {
  const question = questions[position];
  const answer = state.recorded[position];
  if (!question || !answer) return false;
  return onScreen(questions, state, position) === answerText(question, answer);
}

/** Every question has an answer: « Envoyer les réponses » can send them. */
export function isComplete(questions: QuestionView[], state: QuestionFlowState): boolean {
  return questions.length > 0 && questions.every((_, position) => isAnswered(questions, state, position));
}

/** Another question than the current one still waits for an answer. */
export function othersWait(questions: QuestionView[], state: QuestionFlowState): boolean {
  return questions.some((_, position) => position !== state.index && !isAnswered(questions, state, position));
}

/** The option recorded for the current question (one answer), while it still holds. */
export function chosenOption(questions: QuestionView[], state: QuestionFlowState): string | null {
  const question = questions[state.index];
  if (!question || question.multiSelect || !isAnswered(questions, state, state.index)) return null;
  if (shown(state).other.trim()) return null;
  return state.recorded[state.index]?.options[0] ?? null;
}

/** Question text → answer, as the core takes it: the recorded answers. */
export function answersOf(questions: QuestionView[], state: QuestionFlowState): Record<string, string> {
  const result: Record<string, string> = {};
  questions.forEach((question, position) => {
    const answer = state.recorded[position];
    const text = answer ? answerText(question, answer) : null;
    if (text !== null) result[question.question] = text;
  });
  return result;
}

function withEdit(state: QuestionFlowState, edit: QuestionAnswer | null): QuestionFlowState {
  const edits = { ...state.edits };
  if (edit) edits[state.index] = edit;
  else delete edits[state.index];
  return { ...state, edits };
}

/** Ticks or unticks an option of the current question (several answers). */
export function toggle(state: QuestionFlowState, option: string): QuestionFlowState {
  const current = shown(state);
  const options = current.options.includes(option)
    ? current.options.filter((o) => o !== option)
    : [...current.options, option];
  return withEdit(state, { ...current, options });
}

/** The free answer of the current question, as typed (one answer: it replaces the option). */
export function setOther(questions: QuestionView[], state: QuestionFlowState, other: string): QuestionFlowState {
  const question = questions[state.index];
  const base = question?.multiSelect ? shown(state) : EMPTY;
  return withEdit(state, { ...base, other });
}

/** Drops what was typed in « Autre réponse » since the last recorded answer. */
export function cancelOther(questions: QuestionView[], state: QuestionFlowState): QuestionFlowState {
  if (!questions[state.index]?.multiSelect) return withEdit(state, null);
  return withEdit(state, { ...shown(state), other: state.recorded[state.index]?.other ?? "" });
}

/** Keeps the answer, then shows the next question without one (after this one, then from the start). */
function record(questions: QuestionView[], state: QuestionFlowState, answer: QuestionAnswer): QuestionFlowState {
  const next = withEdit({ ...state, recorded: { ...state.recorded, [state.index]: answer } }, null);
  const order = [
    ...questions.map((_, i) => i).slice(state.index + 1),
    ...questions.map((_, i) => i).slice(0, state.index),
  ];
  const waiting = order.find((position) => !isAnswered(questions, next, position));
  return waiting === undefined ? next : { ...next, index: waiting };
}

/** Records an option of the current question (one answer). */
export function choose(questions: QuestionView[], state: QuestionFlowState, option: string): QuestionFlowState {
  return record(questions, state, { options: [option], other: "" });
}

/** Records what the current question shows; null when there is nothing to record. */
export function confirm(questions: QuestionView[], state: QuestionFlowState): QuestionFlowState | null {
  const question = questions[state.index];
  if (!question) return null;
  const current = shown(state);
  const answer: QuestionAnswer = question.multiSelect
    ? { options: question.options.filter((o) => current.options.includes(o)), other: current.other.trim() }
    : { options: [], other: current.other.trim() };
  if (answerText(question, answer) === null) return null;
  return record(questions, state, answer);
}

/** Shows a question; its answer, or what was ticked or typed on it, comes back with it. */
export function show(state: QuestionFlowState, position: number): QuestionFlowState {
  return { ...state, index: position };
}
