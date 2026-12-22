// « Nouvelle issue » (the Mac's LinearNewIssue.swift), at the right of the window where an issue
// opens: the page stays readable and usable beside it. Its team at the top, a title and a description
// written as on a page, then the priority, who it goes to and the project, each a list to choose from.
// It is created in Linear on a click or on Ctrl ↩, and can become a task at once.
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { errorText } from "../api";
import { Button } from "../components/Button";
import { ChoicesButton, type ChoiceSection } from "../components/Choices";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Busy } from "../components/Layout";
import { KeyCap } from "../components/Tower";
import { t } from "../i18n";
import type { Shell } from "../shell";
import { isCommandKey, shortcutText } from "../state";
import { linearApi } from "./api";
import { facetSections, OptionMark } from "./FilterBar";
import { assigneeChoices, IconButton, PersonMark, priorityChoices, priorityOf } from "./IssuePanel";
import { PriorityMark } from "./marks";
import { Notice } from "./Notice";
import { reloadLinear } from "./store";
import type { LinearFacetOption, LinearNewIssueChoices } from "./types";
import type { NewIssue, OpenNewIssue } from "./useNewIssue";
import "../styles/linear.css";

/** Linear's « Sans priorité ». */
const NO_PRIORITY = "0";
/** The choice that stands for no project: never an id of Linear's. */
const NO_PROJECT = "";

const chosen = (options: LinearFacetOption[] | undefined) => options?.find((option) => option.selected);
const selecting = (options: LinearFacetOption[], id: string) =>
  options.map((option) => ({ ...option, selected: option.id === id }));

export function NewIssuePanel(props: {
  shell: Shell;
  issue: OpenNewIssue;
  newIssue: NewIssue;
  /** The chat is open: the panel is over it, as high as it. */
  overChat: boolean;
}) {
  const { shell, issue, newIssue } = props;
  const { seed } = issue;
  const { platform } = shell.state;
  const [title, setTitle] = useState(seed.title);
  const [description, setDescription] = useState(seed.description);
  /** null until read. */
  const [choices, setChoices] = useState<LinearNewIssueChoices | null>(null);
  const [projects, setProjects] = useState<LinearFacetOption[]>([]);
  const [project, setProject] = useState(NO_PROJECT);
  const [priority, setPriority] = useState(NO_PRIORITY);
  const [assignee, setAssignee] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const panel = useRef<HTMLElement>(null);
  const titleField = useRef<HTMLTextAreaElement>(null);
  const descriptionField = useRef<HTMLTextAreaElement>(null);

  const team = chosen(choices?.teams);
  const teamId = team?.id;
  // On one line: a pasted title may hold several.
  const trimmedTitle = title
    .split(/\s*[\r\n]+\s*/)
    .join(" ")
    .trim();
  const canCreate = trimmedTitle !== "" && teamId !== undefined && !busy;

  /** What is offered, for `wanted` once picked; the person stays when the team has them. */
  const read = (wanted: string | null) =>
    linearApi.newIssueChoices(seed.workspaceId, wanted).then(
      (offered) => {
        setChoices(offered);
        setAssignee((now) =>
          offered.assignees.some((option) => option.id === now) ? now : (chosen(offered.assignees)?.id ?? ""),
        );
      },
      (failure: unknown) => setError(errorText(failure)),
    );
  useEffect(() => {
    void read(null);
  }, []);
  // The projects of the team picked: Linear refuses the others.
  useEffect(() => {
    if (teamId === undefined) return undefined;
    let isCurrent = true;
    linearApi.newIssueProjects(teamId, seed.workspaceId).then(
      (found) => {
        if (!isCurrent) return;
        setProjects(found);
        setProject(chosen(found)?.id ?? NO_PROJECT);
      },
      // Linear unreachable: the issue can go without a project.
      () => undefined,
    );
    return () => {
      isCurrent = false;
    };
  }, [teamId]);
  const pickTeam = (id: string) => {
    if (id === teamId) return;
    setProjects([]);
    setProject(NO_PROJECT);
    void read(id);
  };

  // What had the keyboard before; then the first field left to write.
  const before = useRef<Element | null>(null);
  useEffect(() => {
    before.current ??= document.activeElement;
    const field = seed.title === "" ? titleField.current : descriptionField.current;
    field?.focus({ preventScroll: true });
    field?.setSelectionRange(field.value.length, field.value.length);
  }, []);
  useEffect(() => newIssue.keep(issue, { title, description }), [title, description]);

  /** Unless the user went to write elsewhere meanwhile. */
  const giveFocusBack = () => {
    if (!panel.current?.contains(document.activeElement)) return;
    if (before.current instanceof HTMLElement) before.current.focus({ preventScroll: true });
  };
  // Being created: the panel stays until Linear's answer.
  const close = () => {
    if (busy) return;
    newIssue.close();
    giveFocusBack();
  };
  const latest = useRef(close);
  latest.current = close;
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      // A question or a menu over it closes first.
      if (document.querySelector(".mi-scrim, .mi-menu")) return;
      event.preventDefault();
      latest.current();
    };
    // On the document: after the fields' own Échap, before the window's (the issue open under it, the
    // chat).
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  const create = async (launches: boolean) => {
    if (!canCreate) return;
    setBusy(true);
    setError(null);
    try {
      const created = await linearApi.create({
        team: teamId,
        title: trimmedTitle,
        description,
        priority,
        project: project === NO_PROJECT ? null : project,
        assignee,
      });
      void reloadLinear();
      newIssue.finish(issue);
      giveFocusBack();
      if (!launches) {
        shell.toast(t("{0} est créée dans Linear : {1}", created.identifier, created.title));
        return;
      }
      // In the chat, for the user to read and send. The issue is there whatever becomes of this.
      linearApi
        .task(created.id)
        .then(
          (task) =>
            shell.startTask({ workspaceId: seed.workspaceId ?? created.workspaceId ?? task.workspaceId, issue: task }),
          shell.fail,
        );
    } catch (failure) {
      setError(errorText(failure));
      setBusy(false);
    }
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Enter" || event.defaultPrevented || !isCommandKey(event, platform)) return;
    event.preventDefault();
    void create(false);
  };

  const shownPriority = choices?.priorities.find((option) => option.id === priority);
  const shownAssignee = choices?.assignees.find((option) => option.id === assignee);
  const projectOptions = [{ ...NOTHING, title: t("Sans projet") }, ...projects].map((option) => ({
    ...option,
    section: null,
    selected: option.id === project,
  }));
  const shownProject = chosen(projectOptions) ?? projectOptions[0];

  return (
    <aside
      ref={panel}
      className={cx("mi-linear-panel is-new", props.overChat && "is-over-chat", busy && "is-busy")}
      tabIndex={-1}
      aria-label={t("Nouvelle issue Linear")}
      aria-busy={busy}
      onKeyDown={onKeyDown}
    >
      <div className="mi-linear-panel-bar">
        {team ? (
          <>
            <Pick
              name={t("Équipe")}
              value={team.title}
              mark={<OptionMark option={team} kind="team" size={16} />}
              sections={facetSections(choices?.teams ?? [], "team")}
              disabled={busy}
              onPick={pickTeam}
            />
            <Icon name="chevron" size={10} w={1.8} className="mi-linear-new-into" />
          </>
        ) : null}
        <h2 className="mi-linear-new-name">{t("Nouvelle issue")}</h2>
        <span className="mi-linear-space" />
        <IconButton label={t("Fermer (Échap)")} icon="close" onClick={close} />
      </div>
      <div className="mi-linear-new-words">
        <WrittenField
          field={titleField}
          className="is-title"
          text={title}
          placeholder={t("Titre de l’issue")}
          readOnly={busy}
          onChange={setTitle}
          // ↩ goes on to the description.
          onEnter={() => descriptionField.current?.focus()}
        />
        <WrittenField
          field={descriptionField}
          text={description}
          placeholder={t("Description, en Markdown")}
          readOnly={busy}
          onChange={setDescription}
        />
      </div>
      {choices !== null && team === undefined ? (
        <p className="mi-linear-new-note mi-linear-quiet">
          {t("Aucune équipe Linear lue : la page Linear dit où en est la lecture.")}
        </p>
      ) : (
        <div className="mi-linear-new-picks">
          {choices !== null ? (
            <>
              <Pick
                name={t("Priorité")}
                value={shownPriority?.title ?? t("Sans priorité")}
                isMissing={priority === NO_PRIORITY}
                mark={<PriorityMark priority={priorityOf(priority)} label={null} quiet />}
                sections={[{ choices: priorityChoices(selecting(choices.priorities, priority)) }]}
                width={200}
                disabled={busy}
                onPick={setPriority}
              />
              <Pick
                name={t("Assignation")}
                value={shownAssignee?.title ?? t("Sans assignation")}
                isMissing={!shownAssignee?.initials}
                mark={<PersonMark initials={shownAssignee?.initials ?? null} size={16} />}
                sections={[{ choices: assigneeChoices(selecting(choices.assignees, assignee)) }]}
                disabled={busy}
                onPick={setAssignee}
              />
              <Pick
                name={t("Projet")}
                value={shownProject.title}
                isMissing={project === NO_PROJECT}
                mark={<OptionMark option={shownProject} kind="project" size={16} />}
                sections={facetSections(projectOptions, "project")}
                disabled={busy}
                onPick={setProject}
              />
            </>
          ) : null}
        </div>
      )}
      {error !== null ? (
        <div className="mi-linear-new-note">
          <Notice text={error} plain />
        </div>
      ) : null}
      <div className="mi-linear-new-foot">
        {busy ? (
          <Busy />
        ) : (
          <span className={cx("mi-linear-new-keys", !canCreate && "is-off")}>
            <KeyCap text={shortcutText(platform, "↩")} />
            {t("pour créer")}
          </span>
        )}
        <span className="mi-linear-space" />
        <Button
          disabled={!canCreate}
          title={t("Crée l’issue, puis ouvre sa demande dans une nouvelle tâche, à relire et à envoyer.")}
          onClick={() => void create(true)}
        >
          {t("Créer et lancer…")}
        </Button>
        <Button variant="accent" disabled={!canCreate} onClick={() => void create(false)}>
          {t("Créer l’issue")}
        </Button>
      </div>
    </aside>
  );
}

const NOTHING: LinearFacetOption = {
  id: NO_PROJECT,
  title: "",
  detail: null,
  section: null,
  color: null,
  initials: null,
  selected: false,
};

/**
 * Words written as on a page: no box around them, as tall as they are (up to what the panel has left,
 * then they scroll). The same words, unseen, give the field its height (the stylesheet).
 */
function WrittenField(props: {
  field: React.RefObject<HTMLTextAreaElement | null>;
  className?: string;
  text: string;
  placeholder: string;
  readOnly: boolean;
  onChange: (text: string) => void;
  /** Missing: ↩ starts a new line. */
  onEnter?: () => void;
}) {
  const { onEnter } = props;
  return (
    <div className={cx("mi-linear-new-field", props.className)} data-words={props.text}>
      <textarea
        ref={props.field}
        rows={1}
        value={props.text}
        placeholder={props.placeholder}
        aria-label={props.placeholder}
        readOnly={props.readOnly}
        onChange={(event) => props.onChange(event.target.value)}
        onKeyDown={(event) => {
          if (!onEnter || event.key !== "Enter" || event.nativeEvent.isComposing) return;
          if (event.ctrlKey || event.metaKey) return;
          event.preventDefault();
          onEnter();
        }}
      />
    </div>
  );
}

/** What is chosen, on a button that opens its list. */
function Pick(props: {
  name: string;
  value: string;
  mark: ReactNode;
  /** Nothing chosen: said quietly. */
  isMissing?: boolean;
  sections: ChoiceSection[];
  width?: number;
  disabled: boolean;
  onPick: (id: string) => void;
}) {
  return (
    <ChoicesButton
      title={props.name}
      sections={props.sections}
      width={props.width ?? 260}
      onChoose={props.onPick}
      trigger={(open, toggle) => (
        <span className={cx("mi-linear-pill", open && "is-open")}>
          <button
            type="button"
            className="mi-linear-pill-button"
            aria-haspopup="dialog"
            aria-expanded={open}
            aria-label={`${props.name} : ${props.value}`}
            title={props.name}
            disabled={props.disabled}
            onClick={toggle}
          >
            {props.mark}
            <span className={cx("mi-linear-cut", props.isMissing && "is-missing")}>{props.value}</span>
            <Icon name="chevron" size={9} w={2} className="mi-linear-down" />
          </button>
        </span>
      )}
    />
  );
}
