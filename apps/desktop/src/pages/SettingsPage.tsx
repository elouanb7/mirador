// « Réglages » : a column of tabs at the left (the mockup « Réglages »), one tab shown at a time,
// the last one kept. Général, Fenêtre flottante, Éditeurs, Choix du projet and Dictée write the
// core's settings; Workspaces pins, hides or shows again what detection found; Outils d'IA
// updates the tools and plugs Mirador into Claude Code (after a confirmation, and a .bak copy
// made by the core: `settings/AiToolsSection`), offers the STATUS.md rule for ~/.claude/CLAUDE.md
// (`settings/StatusRuleSection`, same care); Intégrations says which Linear workspaces are read;
// Clés API saves the keys in the system's keychain (`settings/ApiKeysSection`); Stockage measures what each place takes and empties the images and
// the cache (`settings/StorageSection`, after a confirmation); Règles lists what Claude Code no
// longer asks about. « Rechercher »
// (Ctrl F), above the tabs, finds a setting, a workspace or a project's rules, and leads to its
// row (`SettingsSearch`).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errorText } from "../api";
import type {
  AllowRuleView,
  ApiKeyKind,
  AppState,
  CurrencyMenu,
  EditorView,
  IntegrationStatus,
  LanguageOption,
  OneOffSettingsView,
  ReplySuggestionSettingView,
  SettingsView,
  StatusRuleView,
  Swatch,
  UninstallView,
  WorkspaceView,
} from "../types";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { DefaultEditorRow, EditorRows, followedEditors, useEditors, withDefault } from "../components/Editors";
import { Icon } from "../components/Icon";
import { Pager, usePaged } from "../components/Pager";
import { Segmented } from "../components/Segmented";
import { StateGlyph } from "../components/StatusBadge";
import { Toggle } from "../components/Toggle";
import { Callsign } from "../components/Tower";
import type { Confirmation } from "../components/Dialog";
import { DetectButton, Group, Row, RowText, Section } from "../components/Layout";
import { Hint } from "../components/Hint";
import { Select } from "../components/Select";
import { compareNames, currentLanguage, t, tk } from "../i18n";
import { isCommandKey, shortcutText } from "../state";
import {
  FLOAT_THEME_TITLE,
  HIDDEN_WORKSPACES_ANCHOR,
  ONE_OFF_FOLDERS_ANCHOR,
  RAISE_EDITOR_HINT,
  RAISE_EDITOR_TITLE,
  SHORTCUT_TITLE,
  UNINSTALL_TITLE,
  apiKeyAnchor,
  revealAnchor,
  ruleGroups,
  rulesAnchor,
  searchSettings,
  settingsEntries,
  SettingsSearchField,
  SettingsSearchResults,
  workspaceAnchor,
  type SettingsAnchor,
  type SettingsEntry,
} from "./SettingsSearch";
import { toolWaits, useToolVersions } from "../tools";
import { UPDATES_ANCHOR, useUpdateStatus } from "../updates";
import { AddRulesForm } from "./settings/AddRulesForm";
import { ApiKeysSection, type ApiKeyEditRequest } from "./settings/ApiKeysSection";
import { LinearConnectionSection } from "../linear/Settings";
import { AiToolsSection } from "./settings/AiToolsSection";
import { DictationSection } from "./settings/DictationSection";
import { PickerSection, ReplySuggestionSection, usePickerSteps } from "./settings/PickerSection";
import { StorageSection } from "./settings/StorageSection";
import { TagsSection } from "./settings/TagsSection";
import { useKeysAndDictation } from "./settings/useKeysAndDictation";

export type SettingsTab =
  | "general"
  | "float"
  | "workspaces"
  | "editors"
  | "tools"
  | "integrations"
  | "keys"
  | "picker"
  | "dictation"
  | "storage"
  | "rules";

const TABS: Array<{ id: SettingsTab; label: string }> = [
  { id: "general", label: tk("Général") },
  { id: "float", label: tk("Fenêtre flottante") },
  { id: "workspaces", label: tk("Workspaces") },
  { id: "editors", label: tk("Éditeurs") },
  { id: "tools", label: tk("Outils d’IA") },
  { id: "integrations", label: tk("Intégrations") },
  { id: "keys", label: tk("Clés API") },
  { id: "picker", label: tk("Choix du projet") },
  { id: "dictation", label: tk("Dictée") },
  { id: "storage", label: tk("Stockage") },
  { id: "rules", label: tk("Règles") },
];
const TAB_KEY = "settings.tab";
/** « Couleur » : the first dot, the system's own accent (read by the shell, see `system_accent.rs`). */
const SYSTEM_ACCENT = tk("Couleur d’accent du système");

function storedTab(): SettingsTab {
  const stored = localStorage.getItem(TAB_KEY);
  return TABS.find((tab) => tab.id === stored)?.id ?? "general";
}

/** The tab's name in the interface's language. */
function tabLabel(tab: SettingsTab): string {
  const label = TABS.find((item) => item.id === tab)?.label;
  return label ? t(label) : "";
}

export function SettingsPage(props: {
  state: AppState;
  detecting: boolean;
  /** A tab asked for from elsewhere (the first setup's « Connecter Claude Code »); the counter re-asks. */
  /** A tab to show, and a row to light up in it (the tray's « Mises à jour »). */
  target: { tab: SettingsTab; count: number; anchor?: SettingsAnchor } | null;
  onDetect: () => void;
  onConfirm: (confirmation: Confirmation) => void;
  onError: (message: string) => void;
  /** « Relancer la configuration » : the first setup's screen again. */
  onSetup: () => void;
}) {
  const { state } = props;
  const settings = state.settings;
  const editors = useEditors();
  const [tab, setTab] = useState<SettingsTab>(storedTab);
  const [swatches, setSwatches] = useState<Swatch[]>([]);
  const [integration, setIntegration] = useState<IntegrationStatus | null>(null);
  const [statusRule, setStatusRule] = useState<StatusRuleView | null>(null);
  const [statusRuleError, setStatusRuleError] = useState<string | null>(null);
  const [uninstall, setUninstall] = useState<UninstallView | null>(null);
  const [rules, setRules] = useState<AllowRuleView[] | null>(null);
  const [hidden, setHidden] = useState<WorkspaceView[]>([]);
  const [oneOff, setOneOff] = useState<OneOffSettingsView | null>(null);
  const [replySuggestion, setReplySuggestion] = useState<ReplySuggestionSettingView | null>(null);
  const { keys, dictation, reload: reloadKeys } = useKeysAndDictation(state);
  const pickerSteps = usePickerSteps(state);
  const toolVersions = useToolVersions(state);
  /** A dot on the tab where an update waits. */
  const waits: Partial<Record<SettingsTab, boolean>> = {
    general: Boolean(useUpdateStatus()?.ready),
    tools: toolWaits(toolVersions),
  };
  /** « Clés API » : the key a jump leads to, whose editor opens when it has no key. */
  const [keyEditRequest, setKeyEditRequest] = useState<ApiKeyEditRequest | null>(null);
  const keyEditSerial = useRef(0);

  const pick = (next: SettingsTab) => {
    setTab(next);
    localStorage.setItem(TAB_KEY, next);
    // Handled once: coming back to the tab later does not open the editor again.
    setKeyEditRequest(null);
  };
  useEffect(() => {
    if (!props.target) return;
    pick(props.target.tab);
    const anchor = props.target.anchor;
    if (anchor) setJump((current) => ({ anchor, serial: (current?.serial ?? 0) + 1 }));
  }, [props.target]);

  // MARK: Search

  const [query, setQuery] = useState("");
  /** Moved with ↑ / ↓ in the results; ↩ opens it (the first one when none is chosen). */
  const [selectedResult, setSelectedResult] = useState<number | null>(null);
  /** A result chosen: its row, once its tab shows (a new one each time, even for the same row). */
  const [jump, setJump] = useState<{ anchor: SettingsAnchor; serial: number } | null>(null);
  const searchField = useRef<HTMLInputElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const searching = query.trim() !== "";
  // The index speaks the interface's language: built again when it changes.
  const language = currentLanguage();
  const results = useMemo(() => {
    if (!searching) return [];
    const entries = settingsEntries(state.workspaces, hidden, rules ?? [], keys ?? [], dictation, pickerSteps ?? []);
    const found = searchSettings(query, entries, tabLabel);
    // In the order shown: tab after tab.
    return TABS.flatMap((item) => found.filter((entry) => entry.tab === item.id));
  }, [searching, query, state.workspaces, hidden, rules, keys, dictation, pickerSteps, language]);

  const search = (text: string) => {
    setQuery(text);
    setSelectedResult(null);
  };
  const openResult = (entry: SettingsEntry) => {
    search("");
    searchField.current?.blur();
    pick(entry.tab);
    setJump((current) => ({ anchor: entry.anchor, serial: (current?.serial ?? 0) + 1 }));
    const anchor = entry.anchor;
    const key = "id" in anchor ? keys?.find((view) => apiKeyAnchor(view.kind) === anchor.id) : undefined;
    if (key) setKeyEditRequest({ kind: key.kind, serial: ++keyEditSerial.current });
  };
  const selectTab = (next: SettingsTab) => {
    search("");
    pick(next);
  };
  /** « Enregistrer la clé » elsewhere: « Clés API », that key's row lit up. */
  const openKey = (kind: ApiKeyKind) => openResult({ tab: "keys", title: "", anchor: { id: apiKeyAnchor(kind) } });

  // A row on another page of its list shows up once the core cut that page: tried again for a
  // moment, on each frame.
  useEffect(() => {
    if (!jump) return undefined;
    let frame = 0;
    let tries = 0;
    const attempt = () => {
      const found = body.current ? revealAnchor(body.current, jump.anchor) : false;
      if (!found && ++tries < REVEAL_TRIES) frame = window.requestAnimationFrame(attempt);
    };
    frame = window.requestAnimationFrame(attempt);
    return () => window.cancelAnimationFrame(frame);
  }, [jump]);

  // Ctrl F (⌘F on a Mac): the search field, while Réglages is on screen and the chat is not over it.
  const platform = state.platform;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!isCommandKey(event, platform) || event.key.toLowerCase() !== "f") return;
      if (document.querySelector(".mi-chat-layer")) return;
      event.preventDefault();
      searchField.current?.focus();
      searchField.current?.select();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [platform]);

  // Again in a new language: the core names the swatches.
  useEffect(() => {
    api
      .swatches()
      .then(setSwatches)
      .catch(() => undefined);
  }, [state.language]);

  // Read from files: on every new state (the core tells when it wrote them), and when the
  // window comes back (they may have been edited meanwhile).
  const reload = useCallback(() => {
    api
      .claudeIntegration()
      .then(setIntegration)
      .catch(() => setIntegration(null));
    api
      .statusRule()
      .then(setStatusRule)
      .catch(() => setStatusRule(null));
    api
      .uninstallView()
      .then(setUninstall)
      .catch(() => setUninstall(null));
    api
      .allowRules()
      .then(setRules)
      .catch(() => setRules([]));
    api
      .allWorkspaces()
      .then((all) => setHidden(all.filter((w) => w.status === "ignored").sort((a, b) => compareNames(a.name, b.name))))
      .catch(() => undefined);
    api
      .oneOffSettings()
      .then(setOneOff)
      .catch(() => setOneOff(null));
    api
      .replySuggestionSetting()
      .then(setReplySuggestion)
      .catch(() => setReplySuggestion(null));
  }, []);
  useEffect(reload, [reload, state]);
  useEffect(() => {
    const unlisten = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) reload();
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [reload]);

  const run = (call: Promise<unknown>) => {
    call.catch((error) => props.onError(errorText(error))).finally(reload);
  };
  const change = (edit: Partial<SettingsView>) => {
    if (!settings) return;
    run(api.updateSettings({ ...settings, ...edit }));
  };
  /** « Ajouter à CLAUDE.md », « Mettre à jour », « Retirer » : only after the dialog's click. */
  const writeStatusRule = (call: Promise<StatusRuleView>) => {
    setStatusRuleError(null);
    call.then(setStatusRule).catch((error) => setStatusRuleError(errorText(error)));
  };

  let content;
  if (tab === "workspaces") {
    content = (
      <>
        <WorkspacesSection
          workspaces={state.workspaces}
          hidden={hidden}
          detecting={props.detecting}
          onDetect={props.onDetect}
          onPin={(id, pinned) => run(api.pinWorkspace(id, pinned))}
          onHide={(id) => run(api.ignoreWorkspace(id))}
          onShow={(id) => run(api.restoreWorkspace(id))}
          oneOff={oneOff}
          onRemoveOneOff={(path) => run(api.removeOneOffFolder(path))}
          onSetScratch={(path) => api.setScratchFolder(path).finally(reload)}
          revealing={jump}
        />
        <TagsSection state={state} onConfirm={props.onConfirm} onError={props.onError} />
      </>
    );
  } else if (!settings) {
    content = (
      <Section title={tabLabel(tab)}>
        <Group>
          <Row>
            <div className="mi-group-sub">
              {state.startError ?? t("Les réglages s’affichent dès que le cœur de Mirador a démarré.")}
            </div>
          </Row>
        </Group>
      </Section>
    );
  } else if (tab === "general") {
    content = (
      <>
        <UpdatesSection settings={settings} change={change} />
        <GeneralSection state={state} settings={settings} swatches={swatches} change={change} onError={props.onError} />
        <UninstallSection view={uninstall} onConfirm={props.onConfirm} />
      </>
    );
  } else if (tab === "float") {
    content = <FloatSection settings={settings} change={change} />;
  } else if (tab === "editors") {
    content = (
      <EditorsSection
        settings={settings}
        editors={editors}
        editorLabel={state.editorLabel}
        change={change}
        onSetup={props.onSetup}
      />
    );
  } else if (tab === "tools") {
    content = (
      <AiToolsSection
        versions={toolVersions}
        status={integration}
        settings={settings}
        change={change}
        onConfirm={props.onConfirm}
        onError={props.onError}
        onConnect={(replace, removeOthers) => run(api.connectClaudeCode(replace, removeOthers))}
        onDisconnect={() => run(api.disconnectClaudeCode())}
        statusRule={statusRule}
        statusRuleError={statusRuleError}
        onInstallRules={(rules) => writeStatusRule(api.installClaudeRules(rules))}
        onRemoveRules={(rules) => writeStatusRule(api.removeClaudeRules(rules))}
      />
    );
  } else if (tab === "integrations") {
    content = <LinearConnectionSection onOpenKeys={() => openKey("linear")} />;
  } else if (tab === "keys") {
    content = (
      <ApiKeysSection
        keys={keys}
        settings={settings}
        change={change}
        editRequest={keyEditRequest}
        onConfirm={props.onConfirm}
        onChanged={reloadKeys}
      />
    );
  } else if (tab === "picker") {
    content = (
      <>
        <PickerSection
          steps={pickerSteps}
          hasKey={(kind) => keys?.some((key) => key.kind === kind && key.saved) ?? true}
          change={change}
          onOpenKey={openKey}
        />
        <ReplySuggestionSection
          setting={replySuggestion}
          settings={settings}
          change={change}
          onOpenKeys={() => openKey("typesafe")}
        />
      </>
    );
  } else if (tab === "dictation") {
    content = <DictationSection setting={dictation} settings={settings} change={change} onOpenKey={openKey} />;
  } else if (tab === "storage") {
    content = (
      <StorageSection settings={settings} language={state.language} change={change} onConfirm={props.onConfirm} />
    );
  } else {
    content = (
      <RulesSection
        rules={rules ?? []}
        onAdded={reload}
        onRemove={(rule) => {
          const file = rule.file.split(/[\\/]/).pop() ?? rule.file;
          props.onConfirm({
            title: t("Retirer cette règle ?"),
            message: t(
              "Claude Code redemandera l’autorisation avant {0} ({1}). Mirador copie d’abord {2} en {2}.bak.",
              rule.rule,
              rule.scopeLabel,
              file,
            ),
            action: t("Retirer"),
            destructive: true,
            run: () => run(api.removeAllowRule(rule.file, rule.rule)),
          });
        }}
      />
    );
  }

  return (
    <div className="mi-settings">
      <nav className="mi-settings-nav" aria-label={t("Rubriques des réglages")}>
        <SettingsSearchField
          value={query}
          shortcut={shortcutText(platform, "F")}
          inputRef={searchField}
          onChange={search}
          onMove={(delta) => {
            if (results.length === 0) return;
            setSelectedResult((current) => {
              const from = current ?? (delta > 0 ? -1 : 0);
              return (from + delta + results.length) % results.length;
            });
          }}
          onSubmit={() => {
            if (results.length === 0) return;
            const index = selectedResult !== null && selectedResult < results.length ? selectedResult : 0;
            openResult(results[index]);
          }}
        />
        {TABS.map((item) => {
          const active = !searching && tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              className={cx("mi-nav", active && "is-active")}
              aria-current={active ? "page" : undefined}
              onClick={() => selectTab(item.id)}
            >
              <span className="mi-nav-label">{t(item.label)}</span>
              {waits[item.id] ? (
                <span className="mi-update-dot" role="img" aria-label={t("Une mise à jour attend")} />
              ) : null}
            </button>
          );
        })}
      </nav>
      <div className="mi-settings-body" ref={body}>
        {searching ? (
          <SettingsSearchResults
            results={results}
            selected={selectedResult}
            tabs={TABS.map((item) => ({ id: item.id, label: t(item.label) }))}
            onOpen={openResult}
          />
        ) : (
          content
        )}
      </div>
    </div>
  );
}

// MARK: - Général

function GeneralSection(props: {
  state: AppState;
  settings: SettingsView;
  swatches: Swatch[];
  change: (edit: Partial<SettingsView>) => void;
  onError: (message: string) => void;
}) {
  const { settings, change } = props;
  // « Couleur d’accent du système » : no swatch is chosen, the system's accent is.
  const followsSystem = settings.followSystemAccent;
  const selectedHex = followsSystem ? "" : (settings.signalColor ?? props.swatches[0]?.hex ?? "").toLowerCase();
  const selected = props.swatches.find((swatch) => swatch.hex.toLowerCase() === selectedHex);
  const selectedName = followsSystem ? t(SYSTEM_ACCENT) : selected?.name;
  return (
    <>
      <LanguageSection settings={settings} state={props.state} change={change} />
      <Section title={t("Apparence")}>
        <Group>
          <Row>
            <RowText title={t("Thème")} />
            <Segmented
              label={t("Thème")}
              value={settings.appearance}
              options={[
                { value: "auto", label: t("Auto") },
                { value: "light", label: t("Clair") },
                { value: "dark", label: t("Sombre") },
              ]}
              onChange={(appearance) => change({ appearance })}
            />
          </Row>
          <Row>
            <RowText title={t("Verre")} />
            <Segmented
              label={t("Verre")}
              value={settings.glassContent ? "content" : "bars"}
              options={[
                { value: "bars", label: t("Barres seulement") },
                { value: "content", label: t("Aussi le contenu") },
              ]}
              onChange={(value) => change({ glassContent: value === "content" })}
            />
          </Row>
          <Row>
            <RowText title={t("Couleur")} />
            <div className="mi-swatch-pick">
              <div className="mi-swatches" role="radiogroup" aria-label={t("Couleur")}>
                {/* First, the system's accent: a multicolor disc (`.mi-swatch-system`). */}
                <button
                  type="button"
                  role="radio"
                  aria-checked={followsSystem}
                  aria-label={t(SYSTEM_ACCENT)}
                  title={t(SYSTEM_ACCENT)}
                  className={cx("mi-swatch", "mi-swatch-system", followsSystem && "is-on")}
                  onClick={() => change({ followSystemAccent: true })}
                />
                {props.swatches.map((swatch, index) => {
                  const on = swatch.hex.toLowerCase() === selectedHex;
                  return (
                    <button
                      key={swatch.hex}
                      type="button"
                      role="radio"
                      aria-checked={on}
                      aria-label={swatch.name}
                      title={swatch.name}
                      className={cx("mi-swatch", on && "is-on")}
                      style={{ background: swatch.hex, ["--swatch" as string]: swatch.hex }}
                      // The first swatch is the charter's orange: choosing it stores no color.
                      onClick={() =>
                        change({ signalColor: index === 0 ? null : swatch.hex, followSystemAccent: false })
                      }
                    />
                  );
                })}
              </div>
              {selectedName ? <span className="mi-swatch-name">{selectedName}</span> : null}
            </div>
          </Row>
          <Row>
            <RowText title={t("Bouton Autoriser")} />
            <Segmented
              label={t("Bouton Autoriser")}
              value={settings.allowButtonStyle}
              options={[
                { value: "color", label: t("Couleur") },
                { value: "ink", label: t("Encre") },
              ]}
              onChange={(allowButtonStyle) => change({ allowButtonStyle })}
            />
          </Row>
          <AppearancePreview />
        </Group>
      </Section>
      <Section title={t("Fenêtre")}>
        <Group>
          <Row>
            <RowText title={t("Masquer les workspaces au repos")} />
            <Toggle
              label={t("Masquer les workspaces au repos")}
              checked={settings.sidebarHideIdle}
              onChange={(sidebarHideIdle) => change({ sidebarHideIdle })}
            />
          </Row>
        </Group>
      </Section>
      <Section title={t("Sur cet ordinateur")}>
        <Group>
          <Row>
            <RowText title={t("Icône dans la barre des tâches")} />
            <Toggle
              label={t("Icône dans la barre des tâches")}
              checked={settings.showInDock}
              onChange={(showInDock) => change({ showInDock })}
            />
          </Row>
          <Row>
            <RowText title={t("Icône dans la zone de notification")} />
            <Toggle
              label={t("Icône dans la zone de notification")}
              checked={settings.showInMenuBar}
              onChange={(showInMenuBar) => change({ showInMenuBar })}
            />
          </Row>
          <Row>
            <RowText title={t("Ouvrir Mirador à la connexion")} />
            <Toggle
              label={t("Ouvrir Mirador à la connexion")}
              checked={settings.launchAtLogin}
              onChange={(launchAtLogin) => change({ launchAtLogin })}
            />
          </Row>
          <ShortcutRow state={props.state} settings={settings} change={change} />
        </Group>
      </Section>
    </>
  );
}

/**
 * « Désinstaller Mirador » : one row; its button asks first, with the list of what goes (the
 * core's words), then the core takes it out, the login item goes and Mirador quits. An error
 * leaves Mirador open, under the row.
 */
/**
 * « Mises à jour », first in Général: the version, the button that looks (or installs the version
 * downloaded), and the automatic updates (src-tauri/src/updates.rs).
 */
function UpdatesSection(props: { settings: SettingsView; change: (edit: Partial<SettingsView>) => void }) {
  const status = useUpdateStatus();
  const busy = !status || status.checking || status.downloading !== null || status.installing;
  let subtitle: string | null = null;
  if (status?.installing) subtitle = t("Installation…");
  else if (status?.ready)
    subtitle = t("La version {0} est téléchargée : un clic l’installe et relance Mirador", status.ready);
  else if (status?.downloading) subtitle = t("Téléchargement de la version {0}…", status.downloading);
  else if (status?.checking) subtitle = t("Recherche d’une nouvelle version…");
  else if (status?.upToDate) subtitle = t("Mirador est à jour.");
  return (
    <Section title={t("Mises à jour")}>
      <Group>
        <Row anchor={UPDATES_ANCHOR}>
          <RowText title={t("Mirador {0}", status?.current ?? "")} subtitle={subtitle} error={status?.error} />
          {status?.ready ? (
            <Button size="sm" variant="accent" disabled={status.installing} onClick={() => void api.installUpdate()}>
              {t("Installer et relancer")}
            </Button>
          ) : (
            <Button size="sm" variant="secondary" disabled={busy} onClick={() => void api.checkForUpdate()}>
              {t("Rechercher une mise à jour")}
            </Button>
          )}
        </Row>
        <Row>
          <RowText title={t("Mises à jour automatiques")} />
          <Toggle
            label={t("Mises à jour automatiques")}
            checked={props.settings.checkForUpdates}
            onChange={(checkForUpdates) => props.change({ checkForUpdates })}
          />
        </Row>
      </Group>
    </Section>
  );
}

function UninstallSection(props: { view: UninstallView | null; onConfirm: (confirmation: Confirmation) => void }) {
  const { view } = props;
  const [error, setError] = useState<string | null>(null);
  const confirm = (view: UninstallView) => {
    const head =
      view.items.length === 0
        ? t("Rien de Mirador ne reste dans les fichiers de Claude Code : Mirador quitte, simplement.")
        : [t("Mirador retire, puis quitte :"), ...view.items.map((item) => `• ${item}`)].join("\n");
    props.onConfirm({
      title: t("Désinstaller Mirador ?"),
      message: `${head}\n\n${view.note}`,
      action: t("Retirer et quitter"),
      destructive: true,
      run: () => {
        setError(null);
        api.uninstall().catch((failure) => setError(errorText(failure)));
      },
    });
  };
  const subtitle =
    view && view.items.length === 0 ? t("Rien de Mirador ne reste dans les fichiers de Claude Code.") : null;
  const problems = [...(view?.unreadable ?? []), ...(error ? [error] : [])];
  return (
    <Section title={t("Désinstaller")}>
      <Group>
        <Row align={problems.length > 0 ? "start" : "center"}>
          <div className="mi-group-main">
            <div className="mi-group-title">{t(UNINSTALL_TITLE)}</div>
            {subtitle ? <div className="mi-group-sub">{subtitle}</div> : null}
            {problems.map((line) => (
              <div key={line} className="mi-group-sub mi-error">
                <Icon name="triangle" size={11} />
                {line}
              </div>
            ))}
          </div>
          {view ? (
            <Button size="sm" variant="deny" onClick={() => confirm(view)}>
              {t("Désinstaller…")}
            </Button>
          ) : null}
        </Row>
      </Group>
    </Section>
  );
}

/**
 * « Langue » : « Système » (`language` null: the system's, English when Mirador does not speak
 * it), then the languages the core has a catalog for, each by its name in itself. The window
 * speaks the new one as soon as the core sends its state. Then « Monnaie » : « Système (EUR) »
 * (`currency` null: the system's country), then the currencies the core converts to.
 */
function LanguageSection(props: {
  settings: SettingsView;
  state: AppState;
  change: (edit: Partial<SettingsView>) => void;
}) {
  // Read again with each state: the rate comes a moment after the choice.
  const [currencies, setCurrencies] = useState<CurrencyMenu | null>(null);
  useEffect(() => {
    api
      .currencyMenu()
      .then(setCurrencies)
      .catch(() => undefined);
  }, [props.state]);
  const currency = props.settings.currency ?? "";
  const currencyOptions = [
    { value: "", label: currencies?.systemLabel ?? t("Système") },
    ...(currencies?.options ?? []).map((option) => ({ value: option.code, label: option.label })),
  ];
  if (!currencyOptions.some((option) => option.value === currency)) {
    currencyOptions.push({ value: currency, label: currency });
  }
  const [languages, setLanguages] = useState<LanguageOption[]>([]);
  useEffect(() => {
    api
      .languages()
      .then(setLanguages)
      .catch(() => undefined);
  }, []);
  const value = props.settings.language ?? "";
  const options = [
    { value: "", label: t("Système") },
    ...languages.map((language) => ({ value: language.code, label: language.name })),
  ];
  // Until the list arrives, the language chosen stays the one shown.
  if (!options.some((option) => option.value === value)) options.push({ value, label: value });
  return (
    <Section title={t("Langue et monnaie")}>
      <Group>
        <Row>
          <RowText title={t("Langue de l’interface")} />
          <Select
            label={t("Langue de l’interface")}
            value={value}
            options={options}
            onChange={(code) => props.change({ language: code === "" ? null : code })}
          />
        </Row>
        <Row>
          <RowText title={t("Monnaie")} subtitle={currencies?.status} />
          <Select
            label={t("Monnaie")}
            value={currency}
            options={currencyOptions}
            onChange={(code) => props.change({ currency: code === "" ? null : code })}
          />
        </Row>
      </Group>
    </Section>
  );
}

/**
 * « Aperçu » : a strip drawn with the settings above (theme, glass, color, Autoriser button), to
 * see them without a request waiting. Not a request: nothing in it answers anything.
 */
function AppearancePreview() {
  return (
    <div className="mi-group-row mi-preview-row" aria-hidden="true">
      <div className="mi-preview-caption">{t("Aperçu")}</div>
      <div className="mi-preview">
        <div className="mi-strip-tab is-signal">
          <Callsign text={t("COO·TOURNÉES")} breakable />
          <span className="mi-strip-word">{t("Autorisation")}</span>
        </div>
        <div className="mi-preview-body">
          <pre className="mi-strip-code">
            <span className="mi-strip-prompt">$ </span>pnpm prisma migrate deploy
          </pre>
          <div className="mi-preview-actions">
            <span className="mi-btn mi-btn--primary mi-btn--sm">{t("Autoriser")}</span>
            <span className="mi-btn mi-btn--deny mi-btn--sm">{t("Refuser")}</span>
            <span className="mi-preview-legend">
              <span className="mi-counter">
                <StateGlyph state="waiting" />
                <span className="mi-counter-figure is-signal">2</span> {t("en attente")}
              </span>
              <span className="mi-counter">
                <StateGlyph state="running" />
                {t("En cours")}
              </span>
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}

function ShortcutRow(props: {
  state: AppState;
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);

  const save = async () => {
    if (text.trim() === "") {
      setEditing(false);
      setError(null);
      props.change({ globalShortcut: "" });
      return;
    }
    try {
      const stored = await api.normalizeShortcut(text);
      setEditing(false);
      setError(null);
      props.change({ globalShortcut: stored });
    } catch (failure) {
      setError(errorText(failure));
    }
  };

  return (
    <Row>
      <RowText title={t(SHORTCUT_TITLE)} error={error ?? props.state.shortcutError} />
      {editing ? (
        <span className="mi-row mi-row--nowrap">
          <input
            className="mi-field"
            autoFocus
            value={text}
            placeholder={t("Ctrl+Alt+Espace")}
            aria-label={t(SHORTCUT_TITLE)}
            onChange={(event) => setText(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void save();
              if (event.key === "Escape") {
                setEditing(false);
                setError(null);
              }
            }}
          />
          <Button
            size="sm"
            variant="quiet"
            onClick={() => {
              setEditing(false);
              setError(null);
            }}
          >
            {t("Annuler")}
          </Button>
          <Button size="sm" variant="secondary" onClick={() => void save()}>
            {t("Enregistrer")}
          </Button>
        </span>
      ) : (
        <span className="mi-row mi-row--nowrap">
          <kbd className="mi-kbd mi-kbd--lg">{props.state.shortcutLabel}</kbd>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              // No shortcut: an empty field (the label says « Aucun » in the interface's language).
              setText(
                props.settings.globalShortcut.trim() === "" ? "" : props.state.shortcutLabel.replace(/ \+ /g, "+"),
              );
              setEditing(true);
            }}
          >
            {t("Modifier")}
          </Button>
        </span>
      )}
    </Row>
  );
}

// MARK: - Éditeurs

/**
 * The editors Mirador follows and the one new sessions open in. A first change writes the whole
 * list: until then the core follows every editor found with the Claude Code extension.
 */
function EditorsSection(props: {
  settings: SettingsView;
  editors: EditorView[] | null;
  editorLabel: string;
  change: (edit: Partial<SettingsView>) => void;
  onSetup: () => void;
}) {
  const { settings, change } = props;
  const followed = props.editors ? followedEditors(settings, props.editors) : [];
  const toggle = (id: string, on: boolean) => {
    const next = on ? [...followed, id] : followed.filter((x) => x !== id);
    change({ editors: withDefault(next, settings.editor) });
  };
  const pickDefault = (editor: string) => {
    // A list already chosen takes the new default in; no list yet stays « every editor found ».
    change({ editor, editors: settings.editors.length > 0 ? withDefault(settings.editors, editor) : [] });
  };
  return (
    <Section
      title={t("Éditeurs")}
      trailing={
        <Button size="sm" variant="secondary" onClick={props.onSetup}>
          {t("Relancer la configuration")}
        </Button>
      }
    >
      <Group>
        <DefaultEditorRow
          editors={props.editors}
          value={settings.editor}
          valueName={props.editorLabel}
          onChange={pickDefault}
        />
      </Group>
      <Group>
        <EditorRows editors={props.editors} checked={followed} defaultId={settings.editor} onToggle={toggle} />
      </Group>
    </Section>
  );
}

// MARK: - Fenêtre flottante

function FloatSection(props: { settings: SettingsView; change: (edit: Partial<SettingsView>) => void }) {
  const cards = Math.min(Math.max(props.settings.notchCards, 1), 5);
  return (
    <>
      <Section title={t("Fenêtre flottante")}>
        <Group>
          <Row>
            <RowText title={t(FLOAT_THEME_TITLE)} />
            <Segmented
              label={t(FLOAT_THEME_TITLE)}
              value={props.settings.notchAppearance}
              options={[
                { value: "dark", label: t("Sombre") },
                { value: "light", label: t("Clair") },
                { value: "app", label: t("Comme l’app") },
              ]}
              onChange={(notchAppearance) => props.change({ notchAppearance })}
            />
          </Row>
          <Row>
            <RowText title={t("Son à l’arrivée d’une demande")} />
            <Toggle
              label={t("Son à l’arrivée d’une demande")}
              checked={props.settings.notchSound}
              onChange={(notchSound) => props.change({ notchSound })}
            />
          </Row>
          <Row>
            <RowText title={t("Cartes affichées")} />
            <span className="mi-stepper" role="group" aria-label={t("Cartes affichées")}>
              <button
                type="button"
                className="mi-stepper-btn"
                aria-label={t("Moins")}
                disabled={cards <= 1}
                onClick={() => props.change({ notchCards: cards - 1 })}
              >
                <Icon name="minus" size={12} w={1.8} />
              </button>
              <span className="mi-stepper-value">{cards}</span>
              <button
                type="button"
                className="mi-stepper-btn"
                aria-label={t("Plus")}
                disabled={cards >= 5}
                onClick={() => props.change({ notchCards: cards + 1 })}
              >
                <Icon name="plus" size={12} w={1.8} />
              </button>
            </span>
          </Row>
        </Group>
      </Section>
      <Section title={t("Autorisations dans l’éditeur")}>
        <Group>
          <Row>
            <RowText title={t(RAISE_EDITOR_TITLE)} hint={t(RAISE_EDITOR_HINT)} />
            <Toggle
              label={t(RAISE_EDITOR_TITLE)}
              checked={props.settings.raiseEditorForPrompts}
              onChange={(raiseEditorForPrompts) => props.change({ raiseEditorForPrompts })}
            />
          </Row>
        </Group>
      </Section>
    </>
  );
}

// MARK: - Workspaces

/** Rows a page in the lists of workspaces: ten fit the window with the header. */
const WORKSPACES_PER_PAGE = 10;
/** Frames a search result may wait for its row (a page the core is still cutting). */
const REVEAL_TRIES = 30;

function WorkspacesSection(props: {
  workspaces: WorkspaceView[];
  hidden: WorkspaceView[];
  detecting: boolean;
  onDetect: () => void;
  onPin: (id: number, pinned: boolean) => void;
  onHide: (id: number) => void;
  onShow: (id: number) => void;
  /** « Dossiers ponctuels »; null before the core answers (the group is not shown). */
  oneOff: OneOffSettingsView | null;
  onRemoveOneOff: (path: string) => void;
  /** The folder of « Sans workspace »; null for the default one. Rejects with the reason. */
  onSetScratch: (path: string | null) => Promise<void>;
  /** The search result being shown: a workspace's page comes first. */
  revealing: { anchor: SettingsAnchor; serial: number } | null;
}) {
  // Pinned first, then by name.
  const sorted = [...props.workspaces].sort((a, b) =>
    a.pinned !== b.pinned ? (a.pinned ? -1 : 1) : compareNames(a.name, b.name),
  );
  // By pages: a long list no longer pushes « Masqués » and the folders out of reach.
  const shown = usePaged("settings.workspaces", sorted, WORKSPACES_PER_PAGE);
  const hidden = usePaged("settings.hiddenWorkspaces", props.hidden, WORKSPACES_PER_PAGE);
  const { revealing } = props;
  const showShown = shown.show;
  const showHidden = hidden.show;
  useEffect(() => {
    if (!revealing || !("id" in revealing.anchor)) return;
    const id = revealing.anchor.id;
    const inShown = sorted.findIndex((workspace) => workspaceAnchor(workspace.id) === id);
    const inHidden = props.hidden.findIndex((workspace) => workspaceAnchor(workspace.id) === id);
    if (inShown >= 0) showShown(Math.floor(inShown / WORKSPACES_PER_PAGE));
    else if (inHidden >= 0) showHidden(Math.floor(inHidden / WORKSPACES_PER_PAGE));
    // Only a new search turns the page: the lists changing under it do not.
  }, [revealing]);
  return (
    <Section
      title={t("Workspaces")}
      trailing={
        <span className="mi-row mi-row--nowrap">
          <Pager paged={shown} label={t("Pages des workspaces")} />
          <DetectButton detecting={props.detecting} onClick={props.onDetect} />
        </span>
      }
    >
      <Group>
        {sorted.length === 0 ? (
          <Row>
            <div className="mi-group-sub">{t("Aucun workspace détecté. Une nouvelle détection peut en trouver.")}</div>
          </Row>
        ) : (
          shown.items.map((workspace) => (
            <Row key={workspace.id} anchor={workspaceAnchor(workspace.id)}>
              <RowText title={workspace.name} subtitle={workspace.reposLabel} />
              <span className="mi-row mi-row--nowrap">
                <Button
                  size="sm"
                  variant="secondary"
                  selected={workspace.pinned}
                  title={workspace.pinned ? t("Désépingler") : t("Épingler en tête de la barre latérale")}
                  onClick={() => props.onPin(workspace.id, !workspace.pinned)}
                >
                  {workspace.pinned ? t("Désépingler") : t("Épingler")}
                </Button>
                <Button size="sm" variant="secondary" onClick={() => props.onHide(workspace.id)}>
                  {t("Masquer")}
                </Button>
              </span>
            </Row>
          ))
        )}
      </Group>
      {props.hidden.length > 0 ? (
        <>
          <div className="mi-rule-group" data-settings-anchor={HIDDEN_WORKSPACES_ANCHOR}>
            <div className="mi-subsection-head">
              <h3 className="mi-subsection-title">{t("Masqués")}</h3>
              <Pager paged={hidden} label={t("Pages des workspaces masqués")} />
            </div>
            <Group>
              {hidden.items.map((workspace) => (
                <Row key={workspace.id} anchor={workspaceAnchor(workspace.id)}>
                  <RowText title={workspace.name} subtitle={workspace.reposLabel} />
                  <Button size="sm" variant="secondary" onClick={() => props.onShow(workspace.id)}>
                    {t("Afficher")}
                  </Button>
                </Row>
              ))}
            </Group>
          </div>
        </>
      ) : null}
      {props.oneOff ? (
        <OneOffFolders settings={props.oneOff} onRemove={props.onRemoveOneOff} onSetScratch={props.onSetScratch} />
      ) : null}
    </Section>
  );
}

/**
 * « Dossiers ponctuels » : where « Sans workspace » starts a conversation (typed: no folder
 * picker on this platform), then the folders whose sessions are always one-off.
 */
function OneOffFolders(props: {
  settings: OneOffSettingsView;
  onRemove: (path: string) => void;
  onSetScratch: (path: string | null) => Promise<void>;
}) {
  const { settings } = props;
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);

  const save = (path: string | null) => {
    props
      .onSetScratch(path)
      .then(() => {
        setEditing(false);
        setError(null);
      })
      .catch((failure) => setError(errorText(failure)));
  };

  return (
    <>
      <div className="mi-subsection-name" data-settings-anchor={ONE_OFF_FOLDERS_ANCHOR}>
        <h3 className="mi-subsection-title">{t("Dossiers ponctuels")}</h3>
        <Hint
          text={t(
            "Une session lancée dans un de ces dossiers ne se range dans aucun workspace. Leurs sous-dossiers ne comptent pas.",
          )}
        />
      </div>
      <Group>
        <Row>
          <RowText
            title={t("Dossier des sessions sans workspace")}
            subtitle={
              settings.scratchIsDefault ? t("{0} · par défaut", settings.scratchFolder) : settings.scratchFolder
            }
            error={error}
          />
          {editing ? (
            <span className="mi-row mi-row--nowrap">
              <input
                className="mi-field"
                autoFocus
                value={text}
                placeholder={settings.defaultScratchFolder}
                aria-label={t("Dossier des sessions sans workspace")}
                onChange={(event) => setText(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") save(text.trim() === "" ? null : text);
                  if (event.key === "Escape") {
                    setEditing(false);
                    setError(null);
                  }
                }}
              />
              <Button
                size="sm"
                variant="quiet"
                onClick={() => {
                  setEditing(false);
                  setError(null);
                }}
              >
                {t("Annuler")}
              </Button>
              <Button size="sm" variant="secondary" onClick={() => save(text.trim() === "" ? null : text)}>
                {t("Enregistrer")}
              </Button>
            </span>
          ) : (
            <span className="mi-row mi-row--nowrap">
              {settings.scratchIsDefault ? null : (
                <Button
                  size="sm"
                  variant="quiet"
                  title={t("Revenir à {0}", settings.defaultScratchFolder)}
                  onClick={() => save(null)}
                >
                  {t("Par défaut")}
                </Button>
              )}
              <Button
                size="sm"
                variant="secondary"
                title={t("Le dossier où « Sans workspace » lance une conversation")}
                onClick={() => {
                  setText(settings.scratchFolder);
                  setEditing(true);
                }}
              >
                {t("Modifier")}
              </Button>
            </span>
          )}
        </Row>
        {settings.folders.length === 0 ? (
          <Row>
            <div className="mi-group-sub">
              {t(
                "Aucun dossier. « Toujours ponctuel dans ce dossier », sur une session de « Non classé », en ajoute un.",
              )}
            </div>
          </Row>
        ) : (
          settings.folders.map((folder) => (
            <Row key={folder.path}>
              <RowText title={folder.label} />
              <Button
                size="sm"
                variant="secondary"
                title={t("Ses sessions reviennent dans « Non classé »")}
                ariaLabel={t("Retirer {0}", folder.label)}
                onClick={() => props.onRemove(folder.path)}
              >
                {t("Retirer")}
              </Button>
            </Row>
          ))
        )}
      </Group>
    </>
  );
}

// MARK: - Toujours autorisé

function RulesSection(props: {
  rules: AllowRuleView[];
  onRemove: (rule: AllowRuleView) => void;
  /** Some were just written: reads them again. */
  onAdded: () => void;
}) {
  // Every project first, then each project by name; the core's order inside a group.
  const groups = ruleGroups(props.rules);
  const [adding, setAdding] = useState(false);
  /** « 3 règles ajoutées · Portail client », until the next opening of the form. */
  const [added, setAdded] = useState<string | null>(null);

  return (
    <Section
      title={t("Toujours autorisé")}
      trailing={
        adding ? null : (
          <Button
            size="sm"
            variant="secondary"
            title={t("Ajouter des règles")}
            onClick={() => {
              setAdded(null);
              setAdding(true);
            }}
          >
            <Icon name="plus" size={12} w={1.8} />
            {t("Ajouter")}
          </Button>
        )
      }
    >
      {adding ? (
        <AddRulesForm
          onAdded={(message, done) => {
            setAdded(message);
            if (done) setAdding(false);
            props.onAdded();
          }}
          onCancel={() => setAdding(false)}
        />
      ) : null}
      {added ? (
        <div className="mi-group-sub mi-rules-added" role="status">
          <StateGlyph state="review" />
          {added}
        </div>
      ) : null}
      {groups.length === 0 ? (
        <Group>
          <Row>
            <div className="mi-group-sub">{t("Aucune règle.")}</div>
          </Row>
        </Group>
      ) : (
        groups.map((group) => (
          <div key={group.title} className="mi-rule-group" data-settings-anchor={rulesAnchor(group.title)}>
            <h3 className="mi-subsection-title">{group.title}</h3>
            <Group>
              {group.rules.map((rule) => (
                <Row key={`${rule.file}:${rule.rule}`}>
                  <div className="mi-group-val mi-mono-inline mi-ellipsis" title={rule.rule}>
                    {rule.rule}
                  </div>
                  <Button
                    size="sm"
                    variant="quiet"
                    ariaLabel={t("Retirer {0}", rule.rule)}
                    title={t("Retirer la règle")}
                    onClick={() => props.onRemove(rule)}
                  >
                    <Icon name="trash" size={13} />
                  </Button>
                </Row>
              ))}
            </Group>
          </div>
        ))
      )}
    </Section>
  );
}
