// Linear in « Réglages » (its keys in Clés API, its connection in Intégrations) and on a workspace's
// page: the Linear workspace or the team it is linked to (the Mac's LinearSettings.swift).
import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "../api";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import type { Confirmation } from "../components/Dialog";
import { Icon } from "../components/Icon";
import { Group, Help, Row, RowText, Section } from "../components/Layout";
import { StateGlyph } from "../components/StatusBadge";
import { ControlSection } from "../components/Tower";
import { t } from "../i18n";
import { linearApi } from "./api";
import { ChoicesButton, type ChoiceSection } from "../components/Choices";
import { reloadLinear, useLinear } from "./store";
import type { LinearWorkspaceSettings } from "./types";
import "../styles/linear.css";

// MARK: - Réglages

/** « Linear » in Intégrations: the connection in the core's words, and the way to its keys. */
export function LinearConnectionSection(props: { onOpenKeys: () => void }) {
  const status = useLinear((linear) => linear.page?.key);
  const hasKey = status?.state === "present";
  return (
    <Section title="Linear">
      <Group>
        <Row>
          <RowText
            title="Linear"
            subtitle={status?.label ?? t("Aucune clé enregistrée.")}
            error={hasKey ? status.error : null}
          />
          <Button size="sm" onClick={props.onOpenKeys}>
            <Icon name="key" size={12} />
            {hasKey ? t("Gérer les clés") : t("Enregistrer une clé")}
          </Button>
        </Row>
      </Group>
    </Section>
  );
}

/** Under Linear's key in Clés API: a line per Linear workspace, whose key it is or why it fails. */
export function LinearConnections(props: {
  disabled: boolean;
  onConfirm: (confirmation: Confirmation) => void;
  onError: (message: string | null) => void;
}) {
  const connections = useLinear((linear) => linear.page?.connections) ?? [];
  return (
    <ul className="mi-linear-connections">
      {connections.map((connection) => (
        <li key={connection.id}>
          <StateGlyph state={connection.error === null ? "review" : "error"} />
          <span className="mi-linear-connection-words">
            <span className="mi-linear-connection-name">{connection.name}</span>
            <span className={cx("mi-linear-connection-label", connection.error !== null && "is-error")}>
              {connection.error ?? connection.label}
            </span>
          </span>
          <Button
            size="sm"
            variant="quiet"
            disabled={props.disabled}
            ariaLabel={t("Retirer la clé de {0}", connection.name)}
            onClick={() =>
              props.onConfirm({
                title: t("Retirer la clé de {0} ?", connection.name),
                message: t(
                  "La clé est effacée du trousseau du système et les issues de ce workspace Linear ne s’affichent plus. Les workspaces qui lui sont reliés le restent, pour le jour où une clé revient.",
                ),
                action: t("Retirer"),
                destructive: true,
                run: () => {
                  props.onError(null);
                  linearApi
                    .removeKey(connection.id)
                    .catch((failure: unknown) => props.onError(errorText(failure)))
                    .finally(() => void reloadLinear());
                },
              })
            }
          >
            {t("Retirer")}
          </Button>
        </li>
      ))}
    </ul>
  );
}

// MARK: - A workspace's page

/**
 * « Linear » on a workspace's page, once a key is saved: the Linear workspace or the team it is
 * linked to, a project, and its label. A choice is saved at once, the label when its field is left
 * or ↩ is pressed.
 */
export function WorkspaceLinearSection(props: { workspaceId: number; onError: (message: string) => void }) {
  const { workspaceId } = props;
  // Read again at each answer of the core: a link just made, teams just read.
  const page = useLinear((linear) => linear.page);
  const [settings, setSettings] = useState<LinearWorkspaceSettings | null>(null);
  const isConnected = page?.key.state === "present";

  const read = useCallback(
    () =>
      linearApi.workspaceSettings(workspaceId).then(setSettings, () => {
        // The workspace has just gone: its page goes too.
      }),
    [workspaceId],
  );
  useEffect(() => {
    if (isConnected) void read();
  }, [isConnected, page, read]);
  if (!isConnected || settings === null) return null;

  const save = (change: Partial<LinearWorkspaceSettings>) => {
    const { organization, team, project, label } = { ...settings, ...change };
    linearApi
      .setWorkspaceSettings(workspaceId, { organization, team, project, label })
      .catch((failure: unknown) => props.onError(errorText(failure)))
      .finally(() => {
        void read();
        void reloadLinear();
      });
  };

  return (
    <ControlSection id="workspace-linear" title="Linear">
      <Group>
        <Row>
          <span className="mi-linear-setting-name">{t("Relié à")}</span>
          <SettingMenu
            name={t("Relié à")}
            value={settings.linkLabel}
            isSet={settings.linked}
            sections={linkSections(settings)}
            onChoose={(id) => {
              if (id === UNLINK) save({ organization: "", team: "", project: "" });
              const link = settings.links[Number(id)];
              if (!link) return;
              // A project belongs to one Linear workspace.
              const project = link.organization === settings.organization ? settings.project : "";
              save({ organization: link.organization, team: link.team, project });
            }}
          />
        </Row>
        {settings.projects.length > 0 || settings.project !== "" ? (
          <Row>
            <span className="mi-linear-setting-name">{t("Projet")}</span>
            <SettingMenu
              name={t("Projet")}
              value={settings.projectLabel}
              isSet={settings.project !== ""}
              sections={projectSections(settings)}
              onChoose={(id) => {
                if (id === EVERY_PROJECT) save({ project: "" });
                const project = settings.projects[Number(id)];
                if (project) save({ organization: project.organization, project: project.name });
              }}
            />
          </Row>
        ) : null}
        <Row>
          <span className="mi-linear-setting-name">{t("Label")}</span>
          <LabelField settings={settings} onSave={(label) => save({ label })} />
        </Row>
      </Group>
      <div className="mi-linear-setting-help">
        <Help>
          {t(
            "Les issues de ce workspace Linear, de cette équipe ou de ce projet arrivent dans ce workspace : « Lancer avec Claude » y ouvre les bons dossiers. Sans lien, Mirador s’appuie sur les mots-clés du titre.",
          )}
        </Help>
      </div>
    </ControlSection>
  );
}

const UNLINK = "unlink";
const EVERY_PROJECT = "every-project";

/** The options under their Linear workspace, in the core's order; an option's id is its place. */
function sectionsOf<Option extends { section: string; selected: boolean }>(
  options: Option[],
  title: (option: Option) => string,
): ChoiceSection[] {
  const sections: ChoiceSection[] = [];
  options.forEach((option, index) => {
    const choice = { id: String(index), title: title(option), selected: option.selected };
    const last = sections.at(-1);
    if (last && last.title === option.section) last.choices.push(choice);
    else sections.push({ title: option.section, choices: [choice] });
  });
  return sections;
}

function linkSections(settings: LinearWorkspaceSettings): ChoiceSection[] {
  const sections = sectionsOf(settings.links, (link) => link.title);
  if (settings.linked)
    sections.push({ choices: [{ id: UNLINK, title: t("Délier"), mark: <Icon name="close" size={12} w={1.8} /> }] });
  return sections;
}

function projectSections(settings: LinearWorkspaceSettings): ChoiceSection[] {
  return [
    { choices: [{ id: EVERY_PROJECT, title: t("Tous les projets"), selected: settings.project === "" }] },
    ...sectionsOf(settings.projects, (project) => project.name),
  ];
}

function SettingMenu(props: {
  name: string;
  value: string;
  isSet: boolean;
  sections: ChoiceSection[];
  onChoose: (id: string) => void;
}) {
  return (
    <ChoicesButton
      title={props.name}
      titled={false}
      sections={props.sections}
      width={300}
      onChoose={props.onChoose}
      trigger={(open, toggle) => (
        <Button
          size="sm"
          className={cx("mi-linear-pick", open && "is-open", !props.isSet && "is-unset")}
          ariaLabel={`${props.name} : ${props.value}`}
          onClick={toggle}
        >
          <span className="mi-linear-cut">{props.value}</span>
          <Icon name="chevron" size={9} w={2} className="mi-linear-down" />
        </Button>
      )}
    />
  );
}

function LabelField(props: { settings: LinearWorkspaceSettings; onSave: (label: string) => void }) {
  const { settings } = props;
  const [text, setText] = useState(settings.label);
  const latest = useRef({ text, saved: settings.label, onSave: props.onSave });
  latest.current = { text, saved: settings.label, onSave: props.onSave };
  const save = () => {
    const { text, saved, onSave } = latest.current;
    const label = text.trim();
    if (label === saved) return;
    latest.current.saved = label;
    onSave(label);
  };
  // The page left while typing.
  useEffect(() => save, []);
  return (
    <input
      className="mi-field mi-linear-label-field"
      value={text}
      placeholder={settings.labelPlaceholder}
      aria-label={t("Label")}
      autoComplete="off"
      spellCheck={false}
      onChange={(event) => setText(event.target.value)}
      onBlur={save}
      onKeyDown={(event) => {
        if (event.key === "Enter" && !event.nativeEvent.isComposing) save();
      }}
    />
  );
}
