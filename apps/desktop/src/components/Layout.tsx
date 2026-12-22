// The window's building blocks from the charter's screen: sections, grouped lists.
import type { ReactNode } from "react";
import { t } from "../i18n";
import { cx } from "./cx";
import { Button } from "./Button";
import { Hint } from "./Hint";
import { Icon } from "./Icon";

export function Section(props: {
  title: string;
  /** A « ? » beside the title (Hint.tsx). */
  hint?: string;
  signal?: boolean;
  trailing?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="mi-section">
      <div className="mi-section-head">
        <div className="mi-section-name">
          <h2 className={cx("mi-section-title", props.signal && "is-signal")}>
            {props.signal ? <span className="mi-dot mi-dot--waiting" /> : null}
            {props.title}
          </h2>
          {props.hint ? <Hint text={props.hint} /> : null}
        </div>
        {props.trailing}
      </div>
      {props.children}
    </section>
  );
}

export function Group(props: { children: ReactNode }) {
  return <div className="mi-group">{props.children}</div>;
}

export function Row(props: {
  children: ReactNode;
  align?: "center" | "start";
  className?: string;
  /** Where a search of « Réglages » leads (pages/SettingsSearch). */
  anchor?: string;
}) {
  return (
    <div
      className={cx("mi-group-row", props.align === "start" && "is-top", props.className)}
      data-settings-anchor={props.anchor}
    >
      {props.children}
    </div>
  );
}

export function RowText(props: {
  title: string;
  subtitle?: string | null;
  /** A « ? » beside the title (Hint.tsx). */
  hint?: string;
  error?: string | null;
}) {
  return (
    <div className="mi-group-main">
      {props.hint ? (
        <div className="mi-group-name">
          <div className="mi-group-title">{props.title}</div>
          <Hint text={props.hint} />
        </div>
      ) : (
        <div className="mi-group-title">{props.title}</div>
      )}
      {props.subtitle ? <div className="mi-group-sub">{props.subtitle}</div> : null}
      {props.error ? (
        <div className="mi-group-sub mi-error">
          <Icon name="triangle" size={11} />
          {props.error}
        </div>
      ) : null}
    </div>
  );
}

export function Help(props: { children: ReactNode }) {
  return <span className="mi-help">{props.children}</span>;
}

export function Busy() {
  return <span className="mi-busy" aria-hidden="true" />;
}

/** « Détecter les workspaces » : reads the editors' recent folders again. */
export function DetectButton(props: { detecting: boolean; onClick: () => void }) {
  return (
    <Button size="sm" variant="secondary" disabled={props.detecting} onClick={props.onClick}>
      {props.detecting ? <Busy /> : <Icon name="refresh" size={12} w={1.8} />}
      {props.detecting ? t("Lecture…") : t("Détecter les workspaces")}
    </Button>
  );
}
