// « Claude travaille · 1 min 12 s », under the last message while the session runs (the Mac's
// `ChatWorkingLine`): Mirador's symbol in the accent, its open ring and its glint going round the
// lens, and a light crossing the words. Only `transform` moves (chat.css), which the compositor
// plays without painting the page again; nothing moves with `prefers-reduced-motion`. The time since
// the user's last message, when it is among the messages read, changes once a second, and only in
// this line.
import { useEffect, useState } from "react";
import type { ChatMessageView } from "../types";
import { MarkGlyph } from "../components/Mark";
import { t } from "../i18n";

/** When the turn started: the user's last message among those read. */
export function turnStart(messages: ChatMessageView[]): number | null {
  for (let i = messages.length - 1; i >= 0; i--) {
    if (messages[i].role === "user") return messages[i].at;
  }
  return null;
}

/** « 12 s », « 4 min 05 s »; past an hour, as the core's durations: « 1 h 25 », « 3 h ». */
export function elapsedLabel(ms: number): string {
  const seconds = Math.floor(Math.max(0, ms) / 1000);
  if (seconds < 60) return `${seconds} s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, "0")} s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 24 * 60) {
    const rest = minutes % 60;
    return rest === 0 ? `${minutes / 60} h` : `${Math.floor(minutes / 60)} h ${String(rest).padStart(2, "0")}`;
  }
  const days = Math.floor(minutes / (24 * 60));
  const hours = Math.floor((minutes % (24 * 60)) / 60);
  return hours === 0 ? t("{0} j", days) : t("{0} j {1} h", days, hours);
}

export function ChatWorkingLine(props: { text: string; since: number | null }) {
  const { since } = props;
  const [now, setNow] = useState(() => Date.now());

  // A tick a second, counted from the turn's start.
  useEffect(() => {
    if (since === null) return;
    let timer = 0;
    const schedule = () => {
      timer = window.setTimeout(
        () => {
          setNow(Date.now());
          schedule();
        },
        1000 - ((Date.now() - since) % 1000),
      );
    };
    setNow(Date.now());
    schedule();
    return () => window.clearTimeout(timer);
  }, [since]);

  // « Claude travaille » when the time follows, « Claude travaille… » alone.
  const words = since !== null && props.text.endsWith("…") ? props.text.slice(0, -1) : props.text;
  return (
    <div className="mi-chat-running">
      <MarkGlyph className="mi-working-mark" size={16} open />
      <span className="mi-working-text">
        <span className="mi-working-words">
          {words}
          <span className="mi-working-shine" aria-hidden="true">
            <span className="mi-working-band">
              <span className="mi-working-band-text">{words}</span>
            </span>
          </span>
        </span>
        {since !== null ? <span className="mi-working-time"> · {elapsedLabel(now - since)}</span> : null}
      </span>
    </div>
  );
}
