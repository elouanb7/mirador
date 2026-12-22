// A page's toolbar: its title and what goes with it on the left, its actions on the right. It
// stays at the top while the page scrolls under it.
import type { ReactNode } from "react";
import { t } from "../i18n";
import { Icon } from "./Icon";

export function PageBar(props: {
  title: string;
  subtitle?: string | null;
  /** « Retour à la vue d’ensemble », on a workspace's page. */
  onBack?: () => void;
  children?: ReactNode;
}) {
  return (
    <header className="mi-bar">
      {props.onBack ? (
        <button
          type="button"
          className="mi-bar-back"
          aria-label={t("Retour à la vue d’ensemble")}
          title={t("Vue d’ensemble")}
          onClick={props.onBack}
        >
          <Icon name="back" size={16} w={1.5} />
        </button>
      ) : null}
      <h1 className="mi-bar-title">{props.title}</h1>
      {props.subtitle ? <span className="mi-bar-sub">{props.subtitle}</span> : null}
      <div className="mi-bar-actions">{props.children}</div>
    </header>
  );
}
