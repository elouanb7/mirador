// Icons: the charter's equivalents of its SF Symbols (bundle.js `Icon`), plus « refresh ».
import { cx } from "./cx";

const PATHS: Record<string, string[]> = {
  check: ["M3 8.5 6.5 12 13 4.5"],
  triangle: ["M8 2.5 14 13H2Z", "M8 6.5v3"],
  arrow: ["M3 8h10", "M9 4l4 4-4 4"],
  out: ["M6 3h7v7", "M13 3 4 12"],
  grid: ["M2.5 2.5h4.5v4.5H2.5Z", "M9 2.5h4.5v4.5H9Z", "M2.5 9h4.5v4.5H2.5Z", "M9 9h4.5v4.5H9Z"],
  list: ["M6 4h7.5", "M6 8h7.5", "M6 12h7.5", "M2.5 3.2l1 1 1.6-1.8", "M2.5 7.2l1 1 1.6-1.8", "M2.5 11.2l1 1 1.6-1.8"],
  gear: [
    "M8 5.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5Z",
    "M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4",
  ],
  sidebar: ["M2 3h12v10H2Z", "M6 3v10"],
  folder: ["M2 4.5h4l1.5 1.5H14v6.5H2Z"],
  chevron: ["M6 4l4 4-4 4"],
  down: ["M3.5 6 8 10.5 12.5 6"],
  up: ["M3.5 10 8 5.5 12.5 10"],
  // « Lancer » : in Mirador, or in another app.
  send: ["M8 13V3", "M3.5 7.5 8 3l4.5 4.5"],
  open: ["M5 11 11 5", "M6 5h5v5"],
  // An isolated copy: its branch leaves the project's.
  branch: [
    "M4.5 2.25a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
    "M4.5 10.75a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
    "M11.5 4.25a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
    "M4.5 5.25v5.5",
    "M11.5 7.25c0 2.2-3.2 1.7-7 3.5",
  ],
  // « Accès complet ».
  unlock: [
    "M4 7h8a.8.8 0 0 1 .8.8v4.9a.8.8 0 0 1-.8.8H4a.8.8 0 0 1-.8-.8V7.8A.8.8 0 0 1 4 7Z",
    "M5.3 7V5a2.7 2.7 0 0 1 5.2-1",
  ],
  info: ["M8 2a6 6 0 1 1 0 12a6 6 0 1 1 0-12Z", "M8 7.2v3.6", "M8 5.1v.01"],
  copy: ["M6 5.5h7v7.5H6Z", "M10 5.5V3H3v7.5h3"],
  trash: ["M3 4.5h10", "M6.5 4.5V3h3v1.5", "M4.5 4.5l.7 8.5h5.6l.7-8.5"],
  refresh: ["M13 8a5 5 0 1 1-1.6-3.7", "M13 2.5v3h-3"],
  minus: ["M4 8h8"],
  pin: ["M6 2.5h4l-.6 4.2 2.1 2.3H4.5l2.1-2.3Z", "M8 9v4.5"],
  hide: ["M2 8s2.2-4 6-4 6 4 6 4-2.2 4-6 4-6-4-6-4Z", "M8 6.3a1.7 1.7 0 1 1 0 3.4 1.7 1.7 0 0 1 0-3.4Z", "M3 13 13 3"],
  plus: ["M4 8h8", "M8 4v8"],
  // « Enregistrer la clé » : a key, its ring at the bottom left.
  key: ["M5.5 8a2.5 2.5 0 1 1 0 5a2.5 2.5 0 1 1 0-5Z", "M7.3 8.7 13 3", "M11 5l1.5 1.5", "M12.3 3.7l1.2 1.2"],
  // The « tour de contrôle » sidebar (the mockups' icons).
  today: [
    "M8 1.75a6.25 6.25 0 1 1 0 12.5a6.25 6.25 0 1 1 0-12.5Z",
    "M8 5a3 3 0 1 1 0 6a3 3 0 1 1 0-6Z",
    "M8 8l4.4-4.4",
  ],
  inbox: ["M2 9.5h3.2l1 2h3.6l1-2H14", "M3.6 3.5h8.8L14 9.5v3a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-3Z"],
  terminal: [
    "M4 3h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z",
    "M5 6.5l2 1.5-2 1.5",
    "M8.5 10H11",
  ],
  sliders: [
    "M3 5h6M11.5 5H13M3 11h1.5M7 11h6",
    "M10 3.5a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
    "M5.5 9.5a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
  ],
  // « Agents et tâches » : another agent, what a monitor watches.
  agent: [
    "M4.5 5.75h7A1.5 1.5 0 0 1 13 7.25v4a1.5 1.5 0 0 1-1.5 1.5h-7a1.5 1.5 0 0 1-1.5-1.5v-4a1.5 1.5 0 0 1 1.5-1.5Z",
    "M8 5.75V3",
    "M6.1 8.7v1.1",
    "M9.9 8.7v1.1",
  ],
  eye: ["M2 8s2.2-4 6-4 6 4 6 4-2.2 4-6 4-6-4-6-4Z", "M8 6.3a1.7 1.7 0 1 1 0 3.4 1.7 1.7 0 0 1 0-3.4Z"],
  // « Activité » : three bars on their baseline.
  chart: ["M2.5 13.5h11", "M4.75 11V8", "M8 11V3.5", "M11.25 11V6"],
  // « À relire » : a page read and ticked. « Linear » : its board's columns.
  review: ["M9.5 2H4.5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1V5Z", "M9.5 2v3h3", "M6 9.6l1.4 1.4L10 8.2"],
  columns: ["M3 2.5h2.5v11H3Z", "M6.75 2.5h2.5v7.5h-2.5Z", "M10.5 2.5H13v5h-2.5Z"],
  back: ["M10 3.5 5.5 8l4.5 4.5"],
  more: ["M4 8h.01", "M8 8h.01", "M12 8h.01"],
  search: ["M7 2.75a4.25 4.25 0 1 1 0 8.5a4.25 4.25 0 1 1 0-8.5Z", "M10.2 10.2 13.5 13.5"],
  close: ["M4 4l8 8", "M12 4l-8 8"],
  // « À relire » : a comment, a check nothing proves, a step to come.
  comment: [
    "M3.5 3h9a1.5 1.5 0 0 1 1.5 1.5v5a1.5 1.5 0 0 1-1.5 1.5H8l-3 2.5V11H3.5A1.5 1.5 0 0 1 2 9.5v-5A1.5 1.5 0 0 1 3.5 3Z",
  ],
  /** « ? » in its circle: Hint.tsx. */
  help: [
    "M8 1.75a6.25 6.25 0 1 1 0 12.5a6.25 6.25 0 1 1 0-12.5Z",
    "M6.3 6.4a1.75 1.75 0 1 1 2.6 1.55C8.3 8.3 8 8.6 8 9.3",
    "M8 11.4h.01",
  ],
  question: ["M5.6 5.8a2.4 2.4 0 1 1 3.6 2.1C8.4 8.4 8 8.8 8 9.7", "M8 12.4h.01"],
  circle: ["M8 4.5a3.5 3.5 0 1 1 0 7a3.5 3.5 0 1 1 0-7Z"],
  // The Linear page: its filters and orders, an issue's date, links and pictures.
  building: ["M3 14V2.5h6V14", "M9 6.5h4V14", "M1.5 14h13", "M5 5.5h2M5 8h2M5 10.5h2M11 9h.01M11 11.5h.01"],
  person: [
    "M8 2.5a2.75 2.75 0 1 1 0 5.5a2.75 2.75 0 1 1 0-5.5Z",
    "M2.75 13.5c.5-2.6 2.6-3.75 5.25-3.75s4.75 1.15 5.25 3.75",
  ],
  people: [
    "M6 3a2.5 2.5 0 1 1 0 5a2.5 2.5 0 1 1 0-5Z",
    "M1.25 13c.4-2.3 2.2-3.25 4.75-3.25S10.35 10.7 10.75 13",
    "M10.5 3.25a2.3 2.3 0 0 1 0 4.5",
    "M12.25 9.95c1.4.45 2.25 1.45 2.5 3.05",
  ],
  stack: ["M8 2 14 5 8 8 2 5Z", "M2 8l6 3 6-3", "M2 11l6 3 6-3"],
  tag: ["M2.5 3.5a1 1 0 0 1 1-1h4.6L13.75 8.15 8.15 13.75 2.5 8.1Z", "M5.5 5.5h.01"],
  calendar: [
    "M3 3.5h10a1 1 0 0 1 1 1V13a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V4.5a1 1 0 0 1 1-1Z",
    "M2 7h12",
    "M5.25 2v3M10.75 2v3",
  ],
  clock: ["M8 2a6 6 0 1 1 0 12a6 6 0 1 1 0-12Z", "M8 5v3l2.2 1.5"],
  bars: ["M3.5 13v-3", "M8 13V7", "M12.5 13V3"],
  link: [
    "M6.7 9.3a2.6 2.6 0 0 0 3.7 0l2.2-2.2a2.6 2.6 0 0 0-3.7-3.7l-.9.9",
    "M9.3 6.7a2.6 2.6 0 0 0-3.7 0L3.4 8.9a2.6 2.6 0 0 0 3.7 3.7l.9-.9",
  ],
  play: ["M5 3.5 12.5 8 5 12.5Z"],
  photo: ["M2.5 3h11v10h-11Z", "M2.5 11l3.3-3.3 3 3 1.7-1.7 3 3", "M10.5 6h.01"],
  // An editor's window, when its own icon is not at hand.
  editor: [
    "M2.5 3h11a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z",
    "M6.5 6.2 4.8 8l1.7 1.8",
    "M9.5 6.2 11.2 8l-1.7 1.8",
  ],
  pencil: ["M10.7 2.9l2.4 2.4-7.4 7.4-3.1.7.7-3.1Z"],
  // An alert that asks for nothing; the next task.
  alert: ["M8 1.75a6.25 6.25 0 1 1 0 12.5a6.25 6.25 0 1 1 0-12.5Z", "M8 4.75v4", "M8 11.2h.01"],
  next: ["M8 1.75a6.25 6.25 0 1 1 0 12.5a6.25 6.25 0 1 1 0-12.5Z", "M5 8h6", "M8.6 5.6 11 8l-2.4 2.4"],
  // Git: a pull request, a second checkout of the same repository.
  pull: [
    "M4.5 2.5a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
    "M4.5 10.5a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
    "M11.5 10.5a1.5 1.5 0 1 1 0 3a1.5 1.5 0 1 1 0-3Z",
    "M4.5 5.5v5",
    "M11.5 10.5V6a2 2 0 0 0-2-2H8",
    "M9.4 2.4 7.8 4l1.6 1.6",
  ],
  copies: ["M3.5 5.5h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1Z", "M5.5 2.5h7a1 1 0 0 1 1 1v7"],
};

export type IconName = keyof typeof PATHS;

export function Icon(props: { name: IconName; size?: number; w?: number; className?: string }) {
  const size = props.size ?? 14;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={props.w ?? 1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className={cx("mi-icon", props.className)}
    >
      {(PATHS[props.name] ?? []).map((d, i) => (
        <path key={i} d={d} />
      ))}
    </svg>
  );
}
