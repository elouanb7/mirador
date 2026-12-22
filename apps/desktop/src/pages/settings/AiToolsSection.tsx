// « Outils d’IA » (the Mac's SettingsAiToolsTab.swift and ToolUpdates.swift): the updates of the
// tools with a command line here, Claude Code (its hooks, written only after a confirmation, and
// the quotas), Mirador's rules in CLAUDE.md, Codex (its sessions, read only, shown or not), then
// the tools Mirador does not follow yet.
import { useEffect, useState } from "react";
import { api, errorText } from "../../api";
import { Button } from "../../components/Button";
import { Check } from "../../components/Check";
import { cx } from "../../components/cx";
import type { Confirmation } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { Busy, Group, Row, RowText, Section } from "../../components/Layout";
import { StateGlyph } from "../../components/StatusBadge";
import { Toggle } from "../../components/Toggle";
import { t } from "../../i18n";
import type {
  AiToolView,
  ClaudeRule,
  IntegrationStatus,
  SessionState,
  SettingsView,
  StatusRuleView,
  ToolVersionView,
} from "../../types";
import {
  aiToolAnchor,
  CODEX_SESSIONS_HINT,
  CODEX_SESSIONS_TITLE,
  HOOKS_ANCHOR,
  OTHER_TOOLS_ANCHOR,
  OTHER_TOOLS_TITLE,
  TOOL_UPDATES_ANCHOR,
  TOOL_UPDATES_TITLE,
  USAGE_FROM_CLAUDE_HINT,
  USAGE_FROM_CLAUDE_TITLE,
} from "../SettingsSearch";
import { StatusRuleSection } from "./StatusRuleSection";
import "../../styles/settings.css";

export function AiToolsSection(props: {
  versions: ToolVersionView[];
  status: IntegrationStatus | null;
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
  onConfirm: (confirmation: Confirmation) => void;
  onError: (message: string) => void;
  onConnect: (replaceNotifications: boolean, removeOtherApps: boolean) => void;
  onDisconnect: () => void;
  statusRule: StatusRuleView | null;
  statusRuleError: string | null;
  onInstallRules: (rules: ClaudeRule[]) => void;
  onRemoveRules: (rules: ClaudeRule[]) => void;
}) {
  const { versions, settings, change } = props;
  /** null while the core looks for them. */
  const [tools, setTools] = useState<AiToolView[] | null>(null);
  /** The versions are being read. */
  const [reading, setReading] = useState(true);
  useEffect(() => {
    let alive = true;
    api
      .aiTools()
      .then((found) => alive && setTools(found))
      .catch(() => alive && setTools([]));
    api
      .checkToolUpdates()
      .catch(() => undefined)
      .finally(() => alive && setReading(false));
    return () => {
      alive = false;
    };
  }, []);

  const hasVersion = (tool: AiToolView) => versions.some((version) => version.id === tool.id);
  const tool = (id: string) => {
    const found = tools?.find((candidate) => candidate.id === id);
    return found ? <ToolRow tool={found} isHere={found.installed || hasVersion(found)} /> : null;
  };
  const upcoming = (tools ?? []).filter((candidate) => candidate.upcoming);
  // Those of this computer first.
  const others = [...upcoming.filter(hasVersion), ...upcoming.filter((candidate) => !hasVersion(candidate))];

  return (
    <>
      <Section title={t(TOOL_UPDATES_TITLE)}>
        <div data-settings-anchor={TOOL_UPDATES_ANCHOR}>
          <Group>
            {tools && versions.length > 0 ? (
              versions.map((version) => {
                const updated = tools.find((candidate) => candidate.id === version.id);
                if (!updated) return null;
                return (
                  <ToolUpdateRow
                    key={version.id}
                    tool={updated}
                    version={version}
                    automatic={settings.autoUpdatedTools.includes(version.id)}
                    onUpdate={() =>
                      void api.updateTool(version.id).catch((failure) => props.onError(errorText(failure)))
                    }
                    onAutomatic={(on) =>
                      change({
                        autoUpdatedTools: [
                          ...settings.autoUpdatedTools.filter((id) => id !== version.id),
                          ...(on ? [version.id] : []),
                        ],
                      })
                    }
                  />
                );
              })
            ) : (
              <Row>
                <div className="mi-group-sub mi-settings-note">
                  {tools === null || reading ? (
                    <>
                      <Busy />
                      {t("Recherche des outils…")}
                    </>
                  ) : (
                    t("Aucun outil d’IA en ligne de commande sur cet ordinateur")
                  )}
                </div>
              </Row>
            )}
          </Group>
        </div>
      </Section>
      <Section title="Claude Code">
        <Group>
          {tool("claude-code")}
          <HooksRows {...props} />
          <Row>
            <RowText title={t(USAGE_FROM_CLAUDE_TITLE)} hint={t(USAGE_FROM_CLAUDE_HINT)} />
            <Toggle
              label={t(USAGE_FROM_CLAUDE_TITLE)}
              checked={settings.usageFromClaudeCode}
              onChange={(usageFromClaudeCode) => change({ usageFromClaudeCode })}
            />
          </Row>
        </Group>
      </Section>
      <StatusRuleSection
        rule={props.statusRule}
        error={props.statusRuleError}
        onConfirm={props.onConfirm}
        onInstall={props.onInstallRules}
        onRemove={props.onRemoveRules}
      />
      <Section title="Codex">
        <Group>
          {tool("codex")}
          <Row>
            <RowText title={t(CODEX_SESSIONS_TITLE)} hint={t(CODEX_SESSIONS_HINT)} />
            <Toggle
              label={t(CODEX_SESSIONS_TITLE)}
              checked={settings.showCodexSessions}
              onChange={(showCodexSessions) => change({ showCodexSessions })}
            />
          </Row>
        </Group>
      </Section>
      <Section title={t(OTHER_TOOLS_TITLE)}>
        <div data-settings-anchor={OTHER_TOOLS_ANCHOR}>
          <Group>
            {tools ? (
              others.map((other) => <ToolRow key={other.id} tool={other} isHere={hasVersion(other)} />)
            ) : (
              <Row>
                <div className="mi-group-sub mi-settings-note">
                  <Busy />
                  {t("Recherche des outils…")}
                </div>
              </Row>
            )}
          </Group>
        </div>
      </Section>
    </>
  );
}

// MARK: - Rows

/** « Codex » → « C », « VS Code » → « VS »: the Mac's `AppIconTile` without an app's icon. */
function initials(name: string): string {
  const words = name.split(" ");
  if (words[0].length <= 3 && words[0] === words[0].toUpperCase()) return words[0];
  if (words.length >= 3 && /^\p{Lu}/u.test(words[1])) return (words[0][0] + words[1][0]).toUpperCase();
  return words[0].slice(0, 1).toUpperCase();
}

function ToolTile(props: { name: string }) {
  return (
    <span className="mi-tool-tile" aria-hidden="true">
      {initials(props.name)}
    </span>
  );
}

/** One AI tool: its name, whether it is on this computer, its folder. Greyed when it is missing. */
function ToolRow(props: { tool: AiToolView; isHere: boolean }) {
  const { tool } = props;
  return (
    <Row className={cx("mi-tool", !props.isHere && "is-missing")} anchor={aiToolAnchor(tool.id)}>
      <ToolTile name={tool.name} />
      <RowText title={tool.name} subtitle={tool.state} />
      {tool.folder ? <PathChip path={tool.folder} /> : null}
    </Row>
  );
}

/** A file or folder path in mono, its end cut when too long. */
function PathChip(props: { path: string }) {
  return (
    <span className="mi-path-chip mi-ellipsis" title={props.path}>
      {props.path}
    </span>
  );
}

/**
 * One tool to keep up to date: its version, « Mettre à jour », « Automatique ». No « Automatique »
 * for a copy Mirador cannot update: its note says why.
 */
function ToolUpdateRow(props: {
  tool: AiToolView;
  version: ToolVersionView;
  automatic: boolean;
  onUpdate: () => void;
  onAutomatic: (on: boolean) => void;
}) {
  const { tool, version } = props;
  return (
    <Row className="mi-tool">
      <ToolTile name={tool.name} />
      <div className="mi-group-main">
        <div className="mi-group-title">{tool.name}</div>
        <div className={cx("mi-group-sub mi-tool-version", version.state === "available" && "is-new")}>
          {version.label}
          {version.state === "updating" ? <Busy /> : null}
        </div>
        {version.error ? (
          <div className="mi-group-sub mi-error">
            <Icon name="triangle" size={11} />
            {version.error}
          </div>
        ) : null}
        {version.note ? <div className="mi-group-sub">{version.note}</div> : null}
      </div>
      <span className="mi-row mi-row--nowrap mi-tool-actions">
        {version.canUpdate ? (
          <Button
            size="sm"
            variant={version.state === "available" ? "ink" : "secondary"}
            ariaLabel={t("Mettre à jour {0}", tool.name)}
            onClick={props.onUpdate}
          >
            {t("Mettre à jour")}
          </Button>
        ) : null}
        {version.updatable ? (
          <span className={cx("mi-tool-auto", props.automatic && "is-on")}>
            <span aria-hidden="true">{t("Automatique")}</span>
            <Toggle
              label={t("Mettre à jour {0} automatiquement", tool.name)}
              checked={props.automatic}
              onChange={props.onAutomatic}
            />
          </span>
        ) : null}
      </span>
    </Row>
  );
}

// MARK: - Claude Code

/** Connected and up to date: done; to update: an error; to connect: at rest. */
function connection(status: IntegrationStatus): SessionState {
  if (status.installed && status.upToDate) return "review";
  return status.installed ? "error" : "idle";
}

/** The hooks: whether they are in place, the file, « Connecter » and « Déconnecter »; then what
 *  else goes when connecting. */
function HooksRows(props: {
  status: IntegrationStatus | null;
  onConfirm: (confirmation: Confirmation) => void;
  onConnect: (replaceNotifications: boolean, removeOtherApps: boolean) => void;
  onDisconnect: () => void;
}) {
  const [removeOtherApps, setRemoveOtherApps] = useState(true);
  const [replaceNotifications, setReplaceNotifications] = useState(true);
  const status = props.status;
  if (!status) {
    return (
      <Row anchor={HOOKS_ANCHOR}>
        <RowText
          title={t("Hooks")}
          subtitle={t("Mirador ne peut pas lire les réglages de Claude Code pour l’instant")}
        />
      </Row>
    );
  }

  // Not connected, connected with old hooks, or other hooks the user may want gone.
  const canConnect =
    status.readable &&
    (!status.installed || !status.upToDate || status.otherApps.length > 0 || status.foreignNotifications.length > 0);
  // Up to date already: only the checked removals would change the file.
  const changesSomething =
    !status.installed ||
    !status.upToDate ||
    (removeOtherApps && status.otherApps.length > 0) ||
    (replaceNotifications && status.foreignNotifications.length > 0);

  const connect = () => {
    const removing = removeOtherApps && status.otherApps.length > 0 ? status.otherApps : [];
    const replace = replaceNotifications && status.foreignNotifications.length > 0;
    const lines = [
      t(
        "Mirador copie {0} en settings.json.bak, puis y écrit ses hooks et sa ligne d’état : Claude Code lui enverra ses demandes d’autorisation, ses questions et l’usage du forfait. Une ligne d’état déjà en place continue de s’afficher.",
        status.settingsPath,
      ),
    ];
    if (removing.length > 0) lines.push(t("Les hooks de {0} seront retirés.", removing.join(", ")));
    if (replace) lines.push(t("Le hook de notification actuel sera remplacé par celui de Mirador."));
    props.onConfirm({
      title: status.installed ? t("Mettre à jour la connexion ?") : t("Connecter Claude Code ?"),
      message: lines.join(" "),
      action: status.installed ? t("Mettre à jour") : t("Connecter"),
      destructive: false,
      run: () => props.onConnect(replace, removing.length > 0),
    });
  };
  const disconnect = () =>
    props.onConfirm({
      title: t("Déconnecter Claude Code ?"),
      message: t(
        "Mirador copie {0} en settings.json.bak, puis en retire ses hooks et sa ligne d’état (l’ancienne revient). Les demandes ne passeront plus par Mirador.",
        status.settingsPath,
      ),
      action: t("Déconnecter"),
      destructive: true,
      run: props.onDisconnect,
    });

  const problem = !status.readable
    ? status.label
    : status.hookPath
      ? null
      : t("mirador-hook est absent de cette installation.");
  return (
    <>
      <Row align="start" anchor={HOOKS_ANCHOR}>
        <div className="mi-group-main mi-hooks">
          <div className="mi-group-title">{t("Hooks")}</div>
          {status.readable ? (
            <div className="mi-key-status is-saved">
              <StateGlyph state={connection(status)} />
              <span>{status.label}</span>
            </div>
          ) : null}
          {problem ? (
            <div className="mi-group-sub mi-error">
              <Icon name="triangle" size={11} />
              {problem}
            </div>
          ) : null}
          <PathChip path={status.settingsPath} />
        </div>
        <span className="mi-row mi-row--nowrap">
          {status.installed ? (
            <Button size="sm" variant="secondary" disabled={!status.readable} onClick={disconnect}>
              {t("Déconnecter")}
            </Button>
          ) : null}
          {canConnect ? (
            <Button size="sm" variant="ink" disabled={!changesSomething || !status.hookPath} onClick={connect}>
              {status.installed ? t("Mettre à jour") : t("Connecter Claude Code")}
            </Button>
          ) : null}
        </span>
      </Row>
      {canConnect && status.otherApps.length > 0 ? (
        <CheckRow
          title={t("Retirer les hooks de : {0}", status.otherApps.join(", "))}
          subtitle={t("Ces apps reçoivent aussi les demandes de Claude Code")}
          checked={removeOtherApps}
          onChange={setRemoveOtherApps}
        />
      ) : null}
      {canConnect && status.foreignNotifications.length > 0 ? (
        <CheckRow
          title={t("Remplacer le hook de notification actuel")}
          subtitle={t("Mirador prévient déjà quand Claude attend une réponse")}
          commands={status.foreignNotifications}
          checked={replaceNotifications}
          onChange={setReplaceNotifications}
        />
      ) : null}
    </>
  );
}

function CheckRow(props: {
  title: string;
  subtitle: string;
  commands?: string[];
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <Row align="start">
      <Check checked={props.checked} label={props.title} onChange={props.onChange} />
      <div className="mi-group-main">
        <div className="mi-group-title">{props.title}</div>
        <div className="mi-group-sub">{props.subtitle}</div>
        {props.commands?.map((command) => (
          <div key={command} className="mi-mono-inline mi-muted mi-ellipsis" title={command}>
            {command}
          </div>
        ))}
      </div>
    </Row>
  );
}
