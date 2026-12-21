// The pieces « Suivi » lays its sections out with: a project's line, a line that folds what follows
// it, a panel with nothing in it.
import { useState, type ReactNode } from "react";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Panel } from "../components/Tower";
import { t } from "../i18n";

/** A project's name (a click opens its page), its folder, and a note at the end. */
export function ProjectLine(props: { title: string; folder: string; note?: string | null; onOpen: () => void }) {
  return (
    <div className="mi-wrapup-project">
      <button
        type="button"
        className="mi-wrapup-project-name"
        title={t("Ouvrir la page du workspace")}
        onClick={props.onOpen}
      >
        {props.title}
      </button>
      <span className="mi-wrapup-project-folder" title={props.folder}>
        {props.folder}
      </span>
      {props.note ? <span className="mi-wrapup-when">{props.note}</span> : null}
    </div>
  );
}

/** A line that shows or folds what follows it. */
export function Fold(props: { title: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="mi-wrapup-fold" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="mi-wrapup-mark">
          <Icon name="chevron" size={11} w={2} className={cx("mi-wrapup-chevron", open && "is-open")} />
        </span>
        {props.title}
      </button>
      {open ? props.children : null}
    </>
  );
}

export function EmptyPanel(props: { title: string; detail: string }) {
  return (
    <Panel className="mi-panel-row">
      <div className="mi-panel-text">
        <div className="mi-panel-title">{props.title}</div>
        <div className="mi-panel-sub">{props.detail}</div>
      </div>
    </Panel>
  );
}
