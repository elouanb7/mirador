// The project of a new conversation, in the composer's toolbar after the microphone (the Mac's
// `ChatProjectChip`): its name, « Sans workspace », or « Projet à choisir » in orange when it is the
// user's turn. Its list: the projects found for the request, the others, « Sans workspace ».
import { useEffect, useMemo, useRef, useState } from "react";
import { Busy } from "../../components/Layout";
import { cx } from "../../components/cx";
import { Icon } from "../../components/Icon";
import { PopoverButton } from "../../components/PopoverButton";
import { t } from "../../i18n";
import type { WorkspaceChoice } from "../../types";
import type { ProjectPick } from "../useProjectSuggestion";

export function ProjectChip(props: {
  pick: ProjectPick;
  /** « Sans workspace » is chosen. */
  noWorkspace: boolean;
  /** Its folder (`~/Mirador`), once read. */
  noWorkspaceFolder: string | null;
  /** The task will work in a copy of the project. */
  inCopy: boolean;
  disabled: boolean;
  onPick: (id: number) => void;
  onPickNoWorkspace: () => void;
}) {
  const { pick, noWorkspace } = props;
  const current = noWorkspace ? null : (pick.all.find((c) => c.id === pick.selected) ?? null);
  const turn = !noWorkspace && current === null && pick.hasQuery && !pick.isSearching && pick.choices.length > 0;
  const title = noWorkspace
    ? t("Sans workspace")
    : current
      ? current.name
      : pick.isSearching
        ? t("Recherche…")
        : !pick.hasQuery
          ? t("Projet")
          : pick.choices.length === 0
            ? t("Aucun projet trouvé")
            : t("Projet à choisir");
  const help = noWorkspace
    ? t(
        "Une session ponctuelle, dans {0}, hors de tout workspace",
        props.noWorkspaceFolder ?? t("le dossier de Réglages › Workspaces"),
      )
    : current
      ? pick.isPicked
        ? t("{0}, choisi : un clic pour changer de projet", current.name)
        : t("{0}, détecté d’après la demande : un clic pour changer de projet", current.name)
      : pick.isSearching
        ? t("Recherche du projet…")
        : !pick.hasQuery
          ? t("Le projet se détecte à la saisie ; un clic pour le choisir")
          : t("Projet à choisir");
  return (
    <PopoverButton
      above
      label={t("Projets")}
      className="mi-project-list"
      trigger={(open, toggle) => (
        <button
          type="button"
          className={cx(
            "mi-chat-menu-btn",
            "mi-project-chip",
            open && "is-on",
            turn && "is-turn",
            (current !== null || noWorkspace) && "is-chosen",
          )}
          disabled={props.disabled}
          title={open ? undefined : help}
          aria-label={`${t("Projet de la demande")} : ${title}`}
          aria-expanded={open}
          onClick={toggle}
        >
          {pick.isSearching && !current ? (
            <Busy />
          ) : (
            <Icon name={noWorkspace ? "inbox" : props.inCopy ? "branch" : "folder"} size={13} w={1.4} />
          )}
          <span className="mi-project-chip-name">{title}</span>
          <Icon name="down" size={8} w={2.6} />
        </button>
      )}
    >
      {(close) => (
        <ProjectList
          pick={pick}
          noWorkspace={noWorkspace}
          noWorkspaceFolder={props.noWorkspaceFolder}
          onPick={(id) => {
            close();
            props.onPick(id);
          }}
          onPickNoWorkspace={() => {
            close();
            props.onPickNoWorkspace();
          }}
        />
      )}
    </PopoverButton>
  );
}

/** Without accents nor capitals, to filter as the Mac does. */
function plain(text: string): string {
  return text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

/** A filter, the projects found for the request, the others, then « Sans workspace ». ↑ ↓ ↩ too. */
function ProjectList(props: {
  pick: ProjectPick;
  noWorkspace: boolean;
  noWorkspaceFolder: string | null;
  onPick: (id: number) => void;
  onPickNoWorkspace: () => void;
}) {
  const { pick } = props;
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => field.current?.focus(), []);

  const words = plain(query.trim());
  const rows = useMemo(() => {
    const found = new Set(pick.choices.map((c) => c.id));
    const every = [...pick.choices, ...pick.all.filter((c) => !found.has(c.id))];
    return words === "" ? every : every.filter((c) => plain(`${c.name} ${c.client ?? ""}`).includes(words));
  }, [pick.choices, pick.all, words]);
  const grouped = words === "" && pick.choices.length > 0;
  const chosen = props.noWorkspace ? null : pick.selected;

  const move = (delta: number) => {
    const next = Math.min(Math.max(0, index + delta), rows.length - 1);
    setIndex(next);
    list.current?.querySelectorAll("[role=option]")[next]?.scrollIntoView({ block: "nearest" });
  };

  const row = (choice: WorkspaceChoice, at: number) => (
    <button
      key={choice.id}
      type="button"
      role="option"
      tabIndex={-1}
      aria-selected={choice.id === chosen}
      className={cx("mi-chat-popup-row", at === index && "is-selected")}
      onMouseEnter={() => setIndex(at)}
      onClick={() => props.onPick(choice.id)}
    >
      <span className="mi-project-list-name">{choice.name}</span>
      {choice.client ? <span className="mi-chat-popup-aside">{choice.client}</span> : null}
      <Icon name="check" size={11} w={2.2} className={cx("mi-chat-current", choice.id === chosen && "is-on")} />
    </button>
  );

  return (
    <>
      <label className="mi-project-list-filter">
        <Icon name="search" size={13} />
        <input
          ref={field}
          value={query}
          placeholder={t("Filtrer")}
          aria-label={t("Filtrer les projets")}
          spellCheck={false}
          onChange={(event) => {
            setQuery(event.target.value);
            setIndex(0);
          }}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === "ArrowDown" || event.key === "ArrowUp") {
              event.preventDefault();
              move(event.key === "ArrowDown" ? 1 : -1);
            } else if (event.key === "Enter") {
              event.preventDefault();
              if (rows[index]) props.onPick(rows[index].id);
            }
          }}
        />
      </label>
      {rows.length === 0 ? (
        <p className="mi-project-list-empty">{t("Aucun projet pour « {0} »", query.trim())}</p>
      ) : (
        <div className="mi-project-list-rows" role="listbox" aria-label={t("Projets")} ref={list}>
          {grouped ? <div className="mi-menu-heading">{t("Pour cette demande")}</div> : null}
          {rows.slice(0, grouped ? pick.choices.length : 0).map(row)}
          {grouped && rows.length > pick.choices.length ? (
            <div className="mi-menu-heading">{t("Autres projets")}</div>
          ) : null}
          {rows
            .slice(grouped ? pick.choices.length : 0)
            .map((choice, at) => row(choice, at + (grouped ? pick.choices.length : 0)))}
        </div>
      )}
      <div className="mi-project-list-foot">
        <button
          type="button"
          className="mi-chat-popup-row"
          title={t("Une session ponctuelle, hors de tout workspace")}
          onClick={props.onPickNoWorkspace}
        >
          <span className="mi-project-list-name">{t("Sans workspace")}</span>
          {props.noWorkspaceFolder ? <span className="mi-chat-popup-aside">{props.noWorkspaceFolder}</span> : null}
          <Icon name="check" size={11} w={2.2} className={cx("mi-chat-current", props.noWorkspace && "is-on")} />
        </button>
      </div>
    </>
  );
}
