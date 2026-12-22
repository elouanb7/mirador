// « Nouvelle issue » (the Mac's LinearNewIssue.swift), over any page: a title, a description, then
// the team, the project, the priority and who it goes to. It is created in Linear on a click, and
// can become a task at once.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { errorText } from "../api";
import { Button } from "../components/Button";
import { Icon } from "../components/Icon";
import { Busy } from "../components/Layout";
import { Sheet } from "../components/Sheet";
import { t } from "../i18n";
import type { Shell } from "../shell";
import { linearApi } from "./api";
import { ChoicesButton, type ChoiceSection } from "../components/Choices";
import { facetSections } from "./FilterBar";
import { assigneeChoices, priorityChoices } from "./IssuePanel";
import { Notice } from "./Notice";
import { reloadLinear } from "./store";
import type { LinearFacetOption, LinearNewIssueChoices, LinearNewIssueSeed } from "./types";
import "../styles/linear.css";

/** Linear's « Sans priorité ». */
const NO_PRIORITY = "0";
/** The choice that stands for no project: never an id of Linear's. */
const NO_PROJECT = "";

const chosen = (options: LinearFacetOption[] | undefined) => options?.find((option) => option.selected)?.id;

export function NewIssueSheet(props: { shell: Shell; seed: LinearNewIssueSeed; onClose: () => void }) {
  const { shell, seed } = props;
  const [title, setTitle] = useState(seed.title);
  const [description, setDescription] = useState(seed.description);
  /** null until read. */
  const [choices, setChoices] = useState<LinearNewIssueChoices | null>(null);
  const [projects, setProjects] = useState<LinearFacetOption[]>([]);
  const [project, setProject] = useState<string | null>(null);
  const [priority, setPriority] = useState(NO_PRIORITY);
  const [assignee, setAssignee] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);

  const team = chosen(choices?.teams);
  const canCreate = title.trim() !== "" && team !== undefined && !busy;

  /** What is offered, for `wanted` once picked; the person stays when the team has them. */
  const read = (wanted: string | null) =>
    linearApi.newIssueChoices(seed.workspaceId, wanted).then(
      (offered) => {
        setChoices(offered);
        setAssignee((now) =>
          offered.assignees.some((option) => option.id === now) ? now : (chosen(offered.assignees) ?? ""),
        );
      },
      (failure: unknown) => setError(errorText(failure)),
    );
  useEffect(() => {
    void read(null);
    field.current?.focus({ preventScroll: true });
  }, []);

  // The projects of the team picked: Linear refuses the others.
  useEffect(() => {
    if (team === undefined) return undefined;
    let isCurrent = true;
    linearApi.newIssueProjects(team, seed.workspaceId).then(
      (found) => {
        if (!isCurrent) return;
        setProjects(found);
        setProject(chosen(found) ?? null);
      },
      // Linear unreachable: the issue can go without a project.
      () => undefined,
    );
    return () => {
      isCurrent = false;
    };
  }, [team]);

  const create = (launches: boolean) => {
    if (!canCreate) return;
    setBusy(true);
    setError(null);
    linearApi
      .create({ team, title: title.trim(), description, priority, project, assignee })
      .then(async (issue) => {
        void reloadLinear();
        if (launches) {
          // In the chat, for the user to read and send.
          const task = await linearApi.task(issue.id);
          props.onClose();
          shell.startTask({ workspaceId: seed.workspaceId ?? issue.workspaceId ?? task.workspaceId, issue: task });
        } else {
          props.onClose();
          shell.toast(t("{0} est créée dans Linear : {1}", issue.identifier, issue.title));
        }
      })
      .catch((failure: unknown) => {
        setError(errorText(failure));
        setBusy(false);
      });
  };
  // Being created: the sheet stays until Linear's answer.
  const close = () => (busy ? undefined : props.onClose());

  return (
    <Sheet
      title={t("Nouvelle issue Linear")}
      wide
      onClose={close}
      actions={
        <>
          {busy ? <Busy /> : null}
          <Button disabled={busy} onClick={close}>
            {t("Annuler")}
          </Button>
          <Button
            disabled={!canCreate}
            title={t("Crée l’issue, puis ouvre sa demande dans une nouvelle tâche, à relire et à envoyer.")}
            onClick={() => create(true)}
          >
            {t("Créer et lancer…")}
          </Button>
          <Button variant="accent" disabled={!canCreate} onClick={() => create(false)}>
            {t("Créer l’issue")}
          </Button>
        </>
      }
    >
      <div className="mi-linear-new-words">
        <input
          ref={field}
          className="mi-linear-new-title"
          value={title}
          placeholder={t("Titre de l’issue")}
          aria-label={t("Titre de l’issue")}
          disabled={busy}
          onChange={(event) => setTitle(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
            event.preventDefault();
            create(false);
          }}
        />
        <textarea
          className="mi-linear-new-text"
          value={description}
          placeholder={t("Description, en Markdown")}
          aria-label={t("Description, en Markdown")}
          disabled={busy}
          onChange={(event) => setDescription(event.target.value)}
        />
      </div>
      {choices === null ? (
        error === null ? (
          <Busy />
        ) : null
      ) : team === undefined ? (
        <p className="mi-linear-quiet">{t("Aucune équipe Linear lue : la page Linear dit où en est la lecture.")}</p>
      ) : (
        <dl className="mi-linear-properties">
          <Pick
            name={t("Équipe")}
            sections={facetSections(choices.teams, "team")}
            disabled={busy}
            onPick={(id) => {
              if (id === team) return;
              setProjects([]);
              setProject(null);
              void read(id);
            }}
          />
          <Pick
            name={t("Projet")}
            sections={facetSections(
              [
                { ...NOTHING, title: t("Sans projet"), selected: project === null },
                ...projects.map((option) => ({ ...option, section: null, selected: option.id === project })),
              ],
              "project",
            )}
            disabled={busy}
            onPick={(id) => setProject(id === NO_PROJECT ? null : id)}
          />
          <Pick
            name={t("Priorité")}
            sections={[
              { choices: priorityChoices(choices.priorities.map((o) => ({ ...o, selected: o.id === priority }))) },
            ]}
            disabled={busy}
            onPick={setPriority}
          />
          <Pick
            name={t("Assignation")}
            sections={[
              { choices: assigneeChoices(choices.assignees.map((o) => ({ ...o, selected: o.id === assignee }))) },
            ]}
            disabled={busy}
            onPick={setAssignee}
          />
        </dl>
      )}
      {error !== null ? <Notice text={error} plain /> : null}
    </Sheet>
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

/** A property and its choices: what is chosen, on a button. */
function Pick(props: { name: string; sections: ChoiceSection[]; disabled: boolean; onPick: (id: string) => void }) {
  const picked = props.sections.flatMap((section) => section.choices).find((choice) => choice.selected);
  let words: ReactNode = picked?.title ?? "";
  if (picked?.mark)
    words = (
      <>
        <span className="mi-choice-mark">{picked.mark}</span>
        <span className="mi-linear-cut">{picked.title}</span>
      </>
    );
  return (
    <div className="mi-linear-property">
      <dt>{props.name}</dt>
      <dd>
        <ChoicesButton
          title={props.name}
          titled={false}
          sections={props.sections}
          width={280}
          onChoose={props.onPick}
          trigger={(open, toggle) => (
            <Button
              size="sm"
              className={open ? "mi-linear-pick is-open" : "mi-linear-pick"}
              ariaLabel={`${props.name} : ${picked?.title ?? ""}`}
              disabled={props.disabled}
              onClick={toggle}
            >
              {words}
              <Icon name="chevron" size={9} w={2} className="mi-linear-down" />
            </Button>
          )}
        />
      </dd>
    </div>
  );
}
