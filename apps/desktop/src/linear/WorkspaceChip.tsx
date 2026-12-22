// The workspace an issue goes to, as a chip: its callsign, and the list to send it elsewhere
// (« Choisir un workspace » when none took it). Why this one shows on hover.
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Callsign } from "../components/Tower";
import { compareNames, t } from "../i18n";
import type { WorkspaceView } from "../types";
import { ChoicesButton, holds, type Choice, type ChoiceSection } from "../components/Choices";
import { pickedOf, pickWorkspace, useLinear } from "./store";
import type { LinearIssueView } from "./types";

export function WorkspaceChip(props: { issue: LinearIssueView; workspaces: WorkspaceView[]; large?: boolean }) {
  const { issue, workspaces } = props;
  const picked = useLinear((linear) => pickedOf(issue, linear.picks));
  const chosen = workspaces.find((workspace) => workspace.id === (picked ?? issue.workspaceId));

  const words = chosen ? (
    <Callsign text={chosen.callsign} />
  ) : issue.workspaceName !== null ? (
    <span className="mi-linear-cut">{issue.workspaceName}</span>
  ) : (
    <>
      <Icon name="folder" size={12} w={1.5} />
      <span className="mi-linear-cut is-asked">{t("Choisir un workspace")}</span>
    </>
  );
  const className = cx("mi-linear-chip", props.large && "is-large");

  if (!issue.canLaunch) {
    if (!chosen && issue.workspaceName === null) return null;
    return (
      <span className={className} title={issue.routeLabel}>
        {words}
      </span>
    );
  }
  return (
    <ChoicesButton
      title={t("Workspace de {0}", issue.identifier)}
      titled={false}
      placeholder={t("Rechercher un workspace")}
      nothing={(words) => t("Aucun workspace pour « {0} »", words)}
      width={320}
      sections={[]}
      find={(words) => workspaceChoices(words, issue, workspaces, chosen?.id)}
      onChoose={(id) => pickWorkspace(issue.id, Number(id))}
      trigger={(open, toggle) => (
        <button
          type="button"
          className={cx(className, open && "is-open")}
          aria-haspopup="dialog"
          aria-expanded={open}
          aria-label={`${t("Workspace de {0}", issue.identifier)} : ${chosen?.name ?? t("Choisir un workspace")}`}
          title={chosen ? issue.routeLabel : t("Un workspace est à choisir d’abord.")}
          onClick={toggle}
        >
          {words}
          <Icon name="chevron" size={9} w={2} className="mi-linear-down" />
        </button>
      )}
    />
  );
}

/**
 * Nothing typed: the one it goes to, the likeliest, then the others, the latest used first. Else
 * one list, the names that begin with the words first.
 */
function workspaceChoices(
  words: string,
  issue: LinearIssueView,
  workspaces: WorkspaceView[],
  chosen: number | undefined,
): ChoiceSection[] {
  const choice = (workspace: WorkspaceView): Choice => ({
    id: String(workspace.id),
    title: workspace.name,
    note: noteOf(workspace),
    detail: workspace.activityLabel === "—" ? null : workspace.activityLabel,
    selected: workspace.id === chosen,
  });
  const byActivity = [...workspaces].sort((a, b) => a.sidebarRank - b.sidebarRank);
  const wanted = words.trim();
  if (wanted !== "") {
    const found = byActivity.filter((workspace) =>
      [workspace.name, workspace.client, workspace.callsign, workspace.foldersLabel].some((text) =>
        holds(text, wanted),
      ),
    );
    const begins = (workspace: WorkspaceView) => holds(workspace.name.slice(0, wanted.length), wanted);
    const sorted = [...found.filter(begins), ...found.filter((workspace) => !begins(workspace))];
    return [{ title: t("Workspaces"), choices: sorted.map(choice) }].filter((group) => group.choices.length > 0);
  }
  const current = byActivity.filter((workspace) => workspace.id === chosen);
  const suggested = issue.choices.flatMap((suggestion) =>
    byActivity.filter((workspace) => workspace.id === suggestion.id && workspace.id !== chosen),
  );
  const placed = new Set([...current, ...suggested]);
  return [
    { title: t("Choisi pour cette issue"), choices: current.map(choice) },
    { title: t("Suggérés"), choices: suggested.map(choice) },
    { title: t("Derniers utilisés"), choices: byActivity.filter((w) => !placed.has(w)).map(choice) },
  ].filter((group) => group.choices.length > 0);
}

/** « Atelier Nord · portail · studio ». Folders named as the workspace say nothing more. */
function noteOf(workspace: WorkspaceView): string {
  const isItsName = compareNames(workspace.foldersLabel, workspace.name, { sensitivity: "accent" }) === 0;
  return [workspace.client, isItsName ? null : workspace.foldersLabel].filter(Boolean).join(" · ");
}
