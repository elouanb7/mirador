// Above the issues: the search, the filters (Linear workspace when several, team, project, label,
// assignee), « Effacer les filtres »; at the right, the columns shown and the order. The core works
// out the options and their words, Linear applies them: the columns are read again.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon, type IconName } from "../components/Icon";
import { KeyCap } from "../components/Tower";
import { t } from "../i18n";
import { isCommandKey, shortcutText } from "../state";
import type { Platform } from "../types";
import { ChoicesButton, type ChoiceSection } from "../components/Choices";
import { Initials, StateMark, tint } from "./marks";
import { clearFacet, clearFilters, show, toggleColumn, toggleOption, useLinear } from "./store";
import type { LinearBoardView, LinearFacet, LinearFacetKind, LinearFacetOption, LinearSort } from "./types";

export function FilterBar(props: { board: LinearBoardView; platform: Platform | undefined }) {
  const { board } = props;
  return (
    <div className="mi-linear-filters">
      <div className="mi-linear-filters-main">
        <SearchField platform={props.platform} />
        {board.facets.map((facet) => (
          <FacetButton key={facet.kind} facet={facet} />
        ))}
        {board.facets.some((facet) => facet.active) ? (
          <Button size="sm" variant="quiet" onClick={clearFilters}>
            {t("Effacer les filtres")}
          </Button>
        ) : null}
      </div>
      <div className="mi-linear-filters-end">
        <ColumnsButton board={board} />
        <SortButton board={board} />
      </div>
    </div>
  );
}

// MARK: - Search

/** Something is over the page: its shortcuts are not for it. */
export function isCovered(): boolean {
  return document.querySelector(".mi-scrim, .mi-window[inert]") !== null;
}

/**
 * « Rechercher une issue » : Linear is asked after a pause in the typing; Ctrl F from anywhere on
 * the page, Échap clears, then leaves.
 */
function SearchField(props: { platform: Platform | undefined }) {
  const { platform } = props;
  const search = useLinear((linear) => linear.shown.search);
  const [text, setText] = useState(search);
  const field = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (text === search) return undefined;
    // Cleared: everything at once.
    const timer = setTimeout(() => show({ search: text }), text === "" ? 0 : 300);
    return () => clearTimeout(timer);
  }, [text, search]);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!isCommandKey(event, platform) || event.key.toLowerCase() !== "f" || isCovered()) return;
      event.preventDefault();
      field.current?.focus();
      field.current?.select();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [platform]);

  const shortcut = shortcutText(platform, "F");
  return (
    <label
      className={cx("mi-tag-search mi-linear-search", text !== "" && "has-text")}
      title={t("Titre, description ou identifiant de l’issue ({0})", shortcut)}
    >
      <Icon name="search" size={13} />
      <input
        ref={field}
        value={text}
        placeholder={t("Rechercher une issue")}
        aria-label={t("Rechercher une issue")}
        autoComplete="off"
        spellCheck={false}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter") show({ search: text });
          if (event.key !== "Escape") return;
          event.preventDefault();
          event.stopPropagation();
          if (text === "") event.currentTarget.blur();
          else setText("");
        }}
      />
      {text !== "" ? (
        <button
          type="button"
          className="mi-linear-icon-button is-small"
          aria-label={t("Effacer la recherche")}
          title={t("Effacer")}
          onClick={() => {
            setText("");
            field.current?.focus();
          }}
        >
          <Icon name="close" size={10} w={2} />
        </button>
      ) : (
        <KeyCap text={shortcut} />
      )}
    </label>
  );
}

// MARK: - Buttons

/** At rest on a fill; once something is chosen, on a wash of the accent, with ✕ to clear it. */
function Pill(props: {
  label: string;
  value: string;
  help: string;
  active: boolean;
  open: boolean;
  onClick: () => void;
  onClear?: () => void;
  children: ReactNode;
}) {
  const clears = props.active && props.onClear;
  return (
    <span className={cx("mi-linear-pill", props.active && "is-active", props.open && "is-open")}>
      <button
        type="button"
        className={cx("mi-linear-pill-button", clears && "has-clear")}
        aria-haspopup="dialog"
        aria-expanded={props.open}
        aria-label={`${props.label} : ${props.value}`}
        title={props.help}
        onClick={props.onClick}
      >
        {props.children}
        {clears ? null : <Icon name="chevron" size={9} w={2} className="mi-linear-down" />}
      </button>
      {clears ? (
        <button
          type="button"
          className="mi-linear-pill-clear"
          aria-label={`${t("Retirer ce filtre")} : ${props.label}`}
          title={t("Retirer ce filtre")}
          onClick={props.onClear}
        >
          <Icon name="close" size={9} w={2.2} />
        </button>
      ) : null}
    </span>
  );
}

const FACET_ICONS: Record<LinearFacetKind, IconName> = {
  organization: "building",
  team: "people",
  project: "stack",
  label: "tag",
  assignee: "person",
};

/** Someone's initials, the colour of a label, a team or a project, else the filter's icon. */
export function OptionMark(props: { option: LinearFacetOption; kind: LinearFacetKind; size?: number }) {
  const { option } = props;
  const size = props.size ?? 18;
  if (option.initials !== null) return <Initials initials={option.initials} size={size} />;
  if (option.color !== null) return <span className="mi-linear-dot is-large" style={tint(option.color)} />;
  return <Icon name={FACET_ICONS[props.kind]} size={Math.round(size * 0.72)} w={1.4} />;
}

/** The options under their Linear workspace, when several are read; the core sorted them. */
export function facetSections(options: LinearFacetOption[], kind: LinearFacetKind): ChoiceSection[] {
  const sections: ChoiceSection[] = [];
  for (const option of options) {
    const choice = {
      id: option.id,
      title: option.title,
      detail: option.detail,
      mono: true,
      selected: option.selected,
      mark: <OptionMark option={option} kind={kind} />,
    };
    const last = sections.at(-1);
    if (last && last.title === option.section) last.choices.push(choice);
    else sections.push({ title: option.section, choices: [choice] });
  }
  return sections;
}

/** A filter; its options in a bubble that stays, to tick several. */
function FacetButton(props: { facet: LinearFacet }) {
  const { facet } = props;
  const chosen = facet.options.filter((option) => option.selected);
  return (
    <ChoicesButton
      title={facet.title}
      clear={{ label: t("Tout afficher"), enabled: facet.active, run: () => clearFacet(facet.kind) }}
      sections={facetSections(facet.options, facet.kind)}
      several
      onChoose={(id) => toggleOption(facet.kind, id)}
      trigger={(open, toggle) => (
        <Pill
          label={facet.title}
          value={facet.label}
          help={t("Filtrer : {0}", facet.title)}
          active={facet.active}
          open={open}
          onClick={toggle}
          onClear={() => clearFacet(facet.kind)}
        >
          {facet.active ? (
            <>
              <span className="mi-linear-pill-marks">
                {chosen.slice(0, 3).map((option) => (
                  <OptionMark key={option.id} option={option} kind={facet.kind} size={15} />
                ))}
              </span>
              <span className="mi-linear-cut">{facet.label}</span>
            </>
          ) : (
            <>
              <Icon name={FACET_ICONS[facet.kind]} size={13} w={1.4} />
              {facet.title}
            </>
          )}
        </Pill>
      )}
    />
  );
}

/** « Colonnes » : the states shown; those hidden are not read. */
function ColumnsButton(props: { board: LinearBoardView }) {
  const options = props.board.columnOptions;
  const shown = options.filter((option) => option.shown).length;
  const isCut = shown < options.length;
  return (
    <ChoicesButton
      title={t("Colonnes affichées")}
      clear={{ label: t("Tout afficher"), enabled: isCut, run: () => show({ hiddenColumns: [] }) }}
      sections={[
        {
          choices: options.map((option) => ({
            id: option.key,
            title: option.title,
            selected: option.shown,
            mark: <StateMark kind={option.kind} color={option.color} />,
          })),
        },
      ]}
      several
      align="end"
      onChoose={toggleColumn}
      trigger={(open, toggle) => (
        <Pill
          label={t("Colonnes affichées")}
          value={`${shown}/${options.length}`}
          help={t("Choisir les colonnes affichées")}
          active={isCut}
          open={open}
          onClick={toggle}
        >
          <Icon name="columns" size={13} w={1.4} />
          {isCut ? t("Colonnes {0}/{1}", shown, options.length) : t("Colonnes")}
        </Pill>
      )}
    />
  );
}

const SORT_ICONS: Record<LinearSort, IconName> = {
  updated: "clock",
  priority: "bars",
  dueDate: "calendar",
  team: "people",
};

function SortButton(props: { board: LinearBoardView }) {
  const { sorts } = props.board;
  const sort = useLinear((linear) => linear.shown.sort);
  const title = sorts.find((option) => option.sort === sort)?.title ?? "";
  return (
    <ChoicesButton
      title={t("Trier par")}
      sections={[
        {
          choices: sorts.map((option) => ({
            id: option.sort,
            title: option.title,
            selected: option.sort === sort,
            mark: <Icon name={SORT_ICONS[option.sort]} size={14} w={1.4} />,
          })),
        },
      ]}
      align="end"
      width={240}
      onChoose={(id) => {
        const chosen = sorts.find((option) => option.sort === id);
        if (chosen) show({ sort: chosen.sort });
      }}
      trigger={(open, toggle) => (
        <Pill
          label={t("Trier par")}
          value={title}
          help={t("Trier les issues")}
          active={false}
          open={open}
          onClick={toggle}
        >
          <Icon name={SORT_ICONS[sort]} size={13} w={1.4} className="mi-linear-accent" />
          {title}
        </Pill>
      )}
    />
  );
}
