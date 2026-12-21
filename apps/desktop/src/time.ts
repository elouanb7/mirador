// « il y a 5 min » for a date the bridge gives in milliseconds: the core's `present::ago`, its words
// and its steps.
import { useEffect, useState } from "react";
import { t } from "./i18n";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export function timeAgo(now: number, at: number): string {
  const elapsed = Math.max(now - at, 0);
  if (elapsed < MINUTE) return t("à l'instant");
  if (elapsed < HOUR) return t("il y a {0} min", Math.floor(elapsed / MINUTE));
  if (elapsed < DAY) return t("il y a {0} h", Math.floor(elapsed / HOUR));
  return t("il y a {0} j", Math.floor(elapsed / DAY));
}

/** Now, drawn again every 30 s so that the dates keep right. */
export function useNow(): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  return now;
}
