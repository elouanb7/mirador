// A new conversation's send button (the Mac's `ChatLaunchButton`): « Lancer dans Mirador » (↩) by
// default, and at its right a ⌄ whose list picks where this one starts, Mirador or an editor,
// whether it works in an isolated copy, and with which permission mode.
import { cx } from "../../components/cx";
import { Icon } from "../../components/Icon";
import { Busy } from "../../components/Layout";
import { Mark } from "../../components/Mark";
import { MenuButton, type MenuEntry } from "../../components/Menu";
import { t } from "../../i18n";
import type { NewTask } from "./useNewTask";

export function LaunchButton(props: {
  task: NewTask;
  /** The editor ↗ opens (« Cursor »). */
  editorName: string;
  /** A project is chosen, not « Sans workspace »: a copy of it can be made. */
  hasProject: boolean;
  help: string;
  enabled: boolean;
  sending: boolean;
  onLaunch: () => void;
  /** Something was picked in the list: the keyboard goes back to the field. */
  onPicked: () => void;
}) {
  const { task, enabled, sending } = props;
  const inMirador = task.place === "mirador";
  const title = inMirador ? t("Lancer dans Mirador") : t("Lancer dans {0}", props.editorName);
  return (
    <span className={cx("mi-launch", (enabled || sending) && "is-live")}>
      <button
        type="button"
        className="mi-launch-main"
        disabled={!enabled || sending}
        title={props.help}
        aria-label={sending ? t("Envoi en cours") : title}
        onMouseDown={(event) => event.preventDefault()}
        onClick={props.onLaunch}
      >
        {sending ? (
          <Busy />
        ) : (
          <>
            <span className="mi-launch-title">{title}</span>
            <Icon name={inMirador ? "send" : "open"} size={13} w={2} />
          </>
        )}
      </button>
      <span className="mi-launch-rule" aria-hidden="true" />
      <MenuButton
        above
        align="end"
        className="mi-launch-menu"
        items={entries(props)}
        trigger={(open, toggle) => (
          <button
            type="button"
            className={cx("mi-launch-more", open && "is-open")}
            disabled={sending}
            aria-label={t("Lieu de la session")}
            aria-expanded={open}
            title={
              open
                ? undefined
                : t(
                    "Où lancer la session : Mirador, sans éditeur, ou un éditeur ; dans une copie isolée ; avec quelles autorisations",
                  )
            }
            onMouseDown={(event) => event.preventDefault()}
            onClick={toggle}
          >
            <Icon name="down" size={9} w={2.6} />
          </button>
        )}
      />
    </span>
  );
}

function entries(props: Parameters<typeof LaunchButton>[0]): MenuEntry[] {
  const { task, hasProject, onPicked } = props;
  const inMirador = task.place === "mirador";
  const picked = (act: () => void) => () => {
    act();
    onPicked();
  };
  const noGit = task.folder.sources?.length === 0;
  const list: MenuEntry[] = [
    { heading: t("Lancer dans") },
    {
      label: "Mirador",
      detail: t("Sans éditeur"),
      icon: <Mark size={15} tone="mono" />,
      checked: inMirador,
      help: t(
        "Claude Code démarre dans Mirador, dans un terminal qu’il garde pour lui ; la conversation se suit dans le chat",
      ),
      onSelect: picked(task.chooseMirador),
    },
    ...task.editors.map((editor, index) => ({
      label: editor.name,
      detail: index === 0 ? (hasProject ? t("Celui du projet") : t("Celui des Réglages")) : null,
      icon: <Icon name="editor" size={15} w={1.4} />,
      checked: !inMirador && task.editor?.id === editor.id,
      help: t("{0} s’ouvre dans le projet, la demande pré-remplie ; l’envoi se fait depuis {0}", editor.name),
      onSelect: picked(() => task.chooseEditor(editor.id)),
    })),
    "rule",
    {
      label: t("Dans une copie isolée"),
      detail: !hasProject ? t("Choisis d’abord un projet") : noGit ? t("Ce projet n’a pas de dépôt git") : null,
      icon: <Icon name="branch" size={15} w={1.4} />,
      checked: hasProject && task.folder.isolated,
      disabled: !hasProject || noGit,
      help: !hasProject
        ? t("Une copie isolée se fait à partir du dépôt git d’un projet : choisis d’abord le projet.")
        : noGit
          ? t("Ce projet n’est pas un dépôt git : une copie isolée part d’un dépôt.")
          : copyHelp(),
      onSelect: picked(() => task.chooseFolder({ ...task.folder.choice, isolated: !task.folder.isolated })),
    },
  ];
  // The editor's own sessions go by the editor's setting.
  if (inMirador && task.modes.length > 0) {
    list.push(
      "rule",
      { heading: t("Autorisations") },
      ...task.modes.map((option) => ({
        label: option.label,
        detail: option.unavailable ?? option.detail,
        checked: option.mode === task.choice.permissionMode,
        disabled: option.unavailable !== null,
        onSelect: picked(() => task.chooseMode(option.mode)),
      })),
    );
  }
  return list;
}

/** What an isolated copy is for. */
export function copyHelp(): string {
  return t(
    "La session travaille dans une copie du projet, sur sa propre branche : plusieurs sessions avancent en même temps sans toucher aux mêmes fichiers. Les copies se gèrent sur la page du workspace.",
  );
}
