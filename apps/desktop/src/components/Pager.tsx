// Pages for the long lists of the control pages (sessions, workspaces, requests): « Vue d’ensemble »
// never scrolls without end, whatever the number of workspaces. The core cuts the list and words
// it (`paging::slice`, « 1–10 sur 43 »), the same as on the Mac; this file only keeps the page
// asked for. The control sits at the right of the section's head, hidden when everything fits.
// The page is kept for the session of the app (across the core's refreshes and the pages of the
// window), and the core brings it back when the list shrinks.
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { currentLanguage, t } from "../i18n";
import type { PageSlice } from "../types";
import { Icon } from "./Icon";

export interface Paged<T> {
  /** The items of the page shown. */
  items: T[];
  /** The core's page: its index, count, words and neighbours; null until it answers once. */
  slice: PageSlice | null;
  previous: () => void;
  next: () => void;
  /** Back to the first page (a filter changed). */
  first: () => void;
  /** A given page, from 0 (the one holding a search result). */
  show: (page: number) => void;
}

/** The core's answers, by « total/size/page/language »: the same question is asked once. */
const slices = new Map<string, PageSlice>();
const MAX_SLICES = 512;

function storedPage(key: string): number {
  const value = Number(sessionStorage.getItem(`page.${key}`));
  return Number.isInteger(value) && value > 0 ? value : 0;
}

/** A list cut in pages of `perPage` by the core, its page kept under `key`. */
export function usePaged<T>(key: string, all: T[], perPage: number): Paged<T> {
  const [page, setPage] = useState(() => storedPage(key));
  const [, setAnswered] = useState(0);
  // « 1–10 sur 43 » is the core's words: asked again in a new language.
  const question = `${all.length}/${perPage}/${page}/${currentLanguage()}`;
  const answer = slices.get(question);
  // While the core answers a new question (a list grew by one), the last page stays drawn.
  const last = useRef<PageSlice | null>(null);
  const slice = answer ?? last.current;

  useEffect(() => {
    if (answer) {
      last.current = answer;
      return undefined;
    }
    let current = true;
    api
      .pageSlice(all.length, perPage, page)
      .then((next) => {
        if (slices.size > MAX_SLICES) slices.clear();
        slices.set(question, next);
        if (current) setAnswered((n) => n + 1);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [answer, question, all.length, perPage, page]);

  const go = useCallback(
    (next: number) => {
      const target = Math.max(0, next);
      setPage(target);
      sessionStorage.setItem(`page.${key}`, String(target));
    },
    [key],
  );

  // The list shrank under the page shown: the core's last page becomes the one kept.
  useEffect(() => {
    if (answer && answer.page !== page) go(answer.page);
  }, [answer, page, go]);

  return {
    items: slice ? all.slice(slice.start, slice.end) : [],
    slice,
    previous: () => go((slice?.page ?? page) - 1),
    next: () => go((slice?.page ?? page) + 1),
    first: () => go(0),
    show: go,
  };
}

/** « 1–10 sur 43 ‹ › », quiet; nothing when one page holds everything. */
export function Pager<T>(props: { paged: Paged<T>; label: string }) {
  const { slice } = props.paged;
  if (!slice || slice.pages <= 1) return null;
  return (
    <span className="mi-pager" role="group" aria-label={props.label}>
      <span className="mi-pager-label" aria-live="polite">
        {slice.label}
      </span>
      <button
        type="button"
        className="mi-pager-btn"
        aria-label={t("Page précédente")}
        title={t("Page précédente")}
        disabled={!slice.hasPrevious}
        onClick={props.paged.previous}
      >
        <Icon name="back" size={14} w={1.6} />
      </button>
      <button
        type="button"
        className="mi-pager-btn"
        aria-label={t("Page suivante")}
        title={t("Page suivante")}
        disabled={!slice.hasNext}
        onClick={props.paged.next}
      >
        <Icon name="chevron" size={14} w={1.6} />
      </button>
    </span>
  );
}
