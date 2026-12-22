// Under the field of a new conversation, what this task has of its own (the Mac's `ChatCopyLine`,
// `ChatModeLine`, `LinearToolsLine`), each with its way back; and the chip of its Linear issue.
import { useEffect, useState } from "react";
import { Button } from "../../components/Button";
import { cx } from "../../components/cx";
import { Icon } from "../../components/Icon";
import { Busy } from "../../components/Layout";
import { MenuButton, type MenuEntry } from "../../components/Menu";
import { t } from "../../i18n";
import { LinearLogo } from "../../linear/LinearLogo";
import type { LinearIssueTask } from "../../linear/types";
import { launchApi } from "./api";
import { copyHelp } from "./LaunchButton";
import type { LinearAgentTools, PermissionModeOption } from "./types";
import type { NewTask } from "./useNewTask";

/**
 * « Copie isolée de portail », the repository when the project has several, the branch it starts
 * from, « Dans le projet » to go back; below, why it is there, what prepares it, what it leaves
 * behind.
 */
export function CopyLine(props: {
  task: NewTask;
  projectName: string;
  /** A repository's settings, the project's or (`personal`) the user's own. */
  onOpenSettings: (repository: string, personal: boolean) => void;
}) {
  const { task } = props;
  const { sources, source, base, choice, settings, reason } = task.folder;
  return (
    <div className="mi-task-lines" role="group" aria-label={t("Dossier de la session")}>
      <div className="mi-task-line">
        <Icon name="branch" size={12} w={1.4} />
        <span className="mi-task-line-words" title={copyHelp()}>
          {t("Copie isolée de {0}", props.projectName)}
        </span>
        {source === null && sources === null ? <Busy /> : null}
        {source && sources && sources.length > 1 ? (
          <ChipMenu
            title={source.name}
            help={t("Dépôt à copier")}
            items={sources.map((other) => ({
              label: other.name,
              checked: other.repository === source.repository,
              onSelect: () => task.chooseFolder({ isolated: true, repository: other.repository, base: null }),
            }))}
          />
        ) : null}
        {source ? (
          <ChipMenu
            title={base === null ? t("Choisir la branche") : t("depuis {0}", base)}
            help={t("Branche de départ, où le travail revient avec « Intégrer »")}
            items={source.branches.map((branch) => ({
              label: branch,
              checked: branch === base,
              onSelect: () => task.chooseFolder({ isolated: true, repository: source.repository, base: branch }),
            }))}
          />
        ) : null}
        <Button
          variant="quiet"
          size="sm"
          className="mi-task-line-end"
          title={t("La session travaille dans le dossier du projet.")}
          onClick={() => task.chooseFolder({ ...choice, isolated: false })}
        >
          {t("Dans le projet")}
        </Button>
      </div>
      {reason ? <p className="mi-task-note">{reason}</p> : null}
      {source && settings ? (
        <div className="mi-task-line is-under">
          <span
            className={cx("mi-task-line-words", settings.error !== null && "is-error")}
            title={settings.detail || undefined}
          >
            {settings.error ?? settings.summary}
          </span>
          <ChipMenu
            title={t("Réglage")}
            help={t("Préparation des copies de ce dépôt : fichiers recopiés, commandes, ports")}
            items={[
              {
                label: settings.hasProjectFile
                  ? t("Ouvrir le réglage du projet")
                  : t("Créer le réglage du projet (.mirador/config.toml)"),
                onSelect: () => props.onOpenSettings(source.repository, false),
              },
              {
                label: settings.hasPersonalFile
                  ? t("Ouvrir le réglage personnel")
                  : t("Créer un réglage personnel, hors du dépôt"),
                onSelect: () => props.onOpenSettings(source.repository, true),
              },
            ]}
          />
        </div>
      ) : null}
      {source?.leftBehind ? <p className="mi-task-note is-strong">{source.leftBehind}</p> : null}
    </div>
  );
}

/** A small button and its list, above it: the composer sits at the foot of the chat. */
export function ChipMenu(props: {
  title: string;
  help: string;
  items: MenuEntry[];
  disabled?: boolean;
  icon?: "unlock";
}) {
  return (
    <MenuButton
      above
      items={props.items}
      trigger={(open, toggle) => (
        <button
          type="button"
          className={cx("mi-chip-btn", open && "is-on")}
          disabled={props.disabled}
          title={open ? undefined : props.help}
          aria-label={`${props.help} : ${props.title}`}
          aria-expanded={open}
          onClick={toggle}
        >
          {props.icon ? <Icon name={props.icon} size={11} w={1.5} /> : null}
          <span>{props.title}</span>
          <Icon name="down" size={8} w={2.6} />
        </button>
      )}
    />
  );
}

/**
 * The permission mode picked: what it means (« Accès complet » : what the copy protects and what it
 * does not), and the way back to Claude Code's own setting.
 */
export function ModeLine(props: { option: PermissionModeOption; inCopy: boolean; onReset: () => void }) {
  const { option, inCopy } = props;
  const full = option.mode === "fullAccess";
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    if (!full) return undefined;
    let alive = true;
    launchApi
      .fullAccessNotice(inCopy)
      .then((text) => alive && setNotice(text))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [full, inCopy]);
  return (
    <div className="mi-task-line is-top" role="group" aria-label={t("Autorisations")}>
      {full ? <Icon name="unlock" size={12} w={1.5} /> : <span className="mi-task-line-room" aria-hidden="true" />}
      <p className={cx("mi-task-line-text", full && "is-strong")}>
        {(full ? notice : null) ?? t("{0} : {1}.", option.label, option.detail)}
      </p>
      <Button variant="quiet" size="sm" title={t("Revenir au réglage de Claude Code")} onClick={props.onReset}>
        {t("Retirer")}
      </Button>
    </div>
  );
}

/** The issue the task is about, beside the joined files; taken off, the request goes alone. */
export function IssueChip(props: { issue: LinearIssueTask; onRemove: () => void }) {
  const { issue } = props;
  const label = t("Détacher {0}", issue.identifier);
  return (
    <span
      className="mi-chat-chip"
      title={
        issue.branch === null
          ? issue.title
          : `${issue.title}\n${t("Dans une copie : branche {0}, que Linear reconnaît.", issue.branch)}`
      }
      aria-label={t("Issue Linear : {0} {1}", issue.identifier, issue.title)}
    >
      <span className="mi-chat-chip-icon" aria-hidden="true">
        <LinearLogo size={12} />
      </span>
      <span className="mi-chat-chip-name is-strong">{issue.identifier}</span>
      <span className="mi-issue-chip-title">{issue.title}</span>
      <button
        type="button"
        className="mi-chat-chip-remove"
        title={label}
        aria-label={label}
        onMouseDown={(event) => event.preventDefault()}
        onClick={props.onRemove}
      >
        <Icon name="close" size={8} w={2.6} />
      </button>
    </span>
  );
}

/** Claude Code cannot read the issue, and the command that adds Linear's tools: Mirador never runs it. */
export function IssueToolsLine(props: { tools: LinearAgentTools }) {
  const [copied, setCopied] = useState(false);
  const label = copied ? t("Copié") : t("Copier la commande");
  return (
    <div className="mi-task-line is-top">
      <Icon name="info" size={13} w={1.4} />
      <div className="mi-task-line-text">
        <p>{props.tools.label}</p>
        <span className="mi-task-command">
          <code>{props.tools.command}</code>
          <button
            type="button"
            className="mi-chat-chip-remove"
            title={label}
            aria-label={label}
            onClick={() => {
              void navigator.clipboard.writeText(props.tools.command).then(() => {
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1500);
              });
            }}
          >
            <Icon name={copied ? "check" : "copy"} size={12} w={1.4} />
          </button>
        </span>
      </div>
    </div>
  );
}
