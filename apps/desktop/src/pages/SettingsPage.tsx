// « Réglages » : a column of tabs at the left (the mockup « Réglages »), one tab shown at a time,
// the last one kept. Général, Fenêtre flottante, Éditeurs, Choix du projet and Dictée write the
// core's settings; Workspaces pins, hides or shows again what detection found; Intégrations plugs
// Mirador into Claude Code (after a confirmation, and a .bak copy made by the core); Clés API
// saves the keys in the system's keychain (`settings/ApiKeysSection`; no Linear key: the desktop
// app has no Linear page); Règles lists what Claude Code no longer asks about. « Rechercher »
// (Ctrl F), above the tabs, finds a setting, a workspace or a project's rules, and leads to its
// row (`SettingsSearch`).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errorText } from "../api";
import type {
  AllowRuleView,
  ApiKeyKind,
  AppState,
  EditorView,
  IntegrationStatus,
  OneOffSettingsView,
  ReplySuggestionSettingView,
  SettingsView,
  Swatch,
  WorkspaceView,
} from "../types";
import { Button } from "../components/Button";
import { Check } from "../components/Check";
import { cx } from "../components/cx";
import { DefaultEditorRow, EditorRows, followedEditors, useEditors, withDefault } from "../components/Editors";
import { Icon } from "../components/Icon";
import { Segmented } from "../components/Segmented";
import { StateGlyph } from "../components/StatusBadge";
import { Toggle } from "../components/Toggle";
import { Callsign } from "../components/Tower";
import type { Confirmation } from "../components/Dialog";
import { DetectButton, Group, Help, Row, RowText, Section } from "../components/Layout";
import { isCommandKey, shortcutText } from "../state";
import {
  apiKeyAnchor,
  HIDDEN_WORKSPACES_ANCHOR,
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
import { ApiKeysSection } from "./settings/ApiKeysSection";
import { DictationSection, KeyButton } from "./settings/DictationSection";
import { HostedSessionsSection } from "./settings/HostedSessionsSection";
import { useKeysAndDictation } from "./settings/useKeysAndDictation";

export type SettingsTab =
  "general" | "float" | "workspaces" | "editors" | "integrations" | "keys" | "picker" | "dictation" | "rules";

const TABS: Array<{ id: SettingsTab; label: string }> = [
  { id: "general", label: "Général" },
  { id: "float", label: "Fenêtre flottante" },
  { id: "workspaces", label: "Workspaces" },
  { id: "editors", label: "Éditeurs" },
  { id: "integrations", label: "Intégrations" },
  { id: "keys", label: "Clés API" },
  { id: "picker", label: "Choix du projet" },
  { id: "dictation", label: "Dictée" },
  { id: "rules", label: "Règles" },
];
const TAB_KEY = "settings.tab";

function storedTab(): SettingsTab {
  const stored = localStorage.getItem(TAB_KEY);
  return TABS.find((tab) => tab.id === stored)?.id ?? "general";
}

function tabLabel(tab: SettingsTab): string {
  return TABS.find((item) => item.id === tab)?.label ?? "";
}

export function SettingsPage(props: {
  state: AppState;
  detecting: boolean;
  /** A tab asked for from elsewhere (the first setup's « Connecter Claude Code »); the counter re-asks. */
  target: { tab: SettingsTab; count: number } | null;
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
  const [rules, setRules] = useState<AllowRuleView[] | null>(null);
  const [hidden, setHidden] = useState<WorkspaceView[]>([]);
  const [oneOff, setOneOff] = useState<OneOffSettingsView | null>(null);
  const [replySuggestion, setReplySuggestion] = useState<ReplySuggestionSettingView | null>(null);
  const { keys, dictation, reload: reloadKeys } = useKeysAndDictation(state);

  const pick = (next: SettingsTab) => {
    setTab(next);
    localStorage.setItem(TAB_KEY, next);
  };
  useEffect(() => {
    if (props.target) pick(props.target.tab);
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
  const results = useMemo(() => {
    if (!searching) return [];
    const entries = settingsEntries(state.workspaces, hidden, rules ?? [], keys ?? [], dictation);
    const found = searchSettings(query, entries, tabLabel);
    // In the order shown: tab after tab.
    return TABS.flatMap((item) => found.filter((entry) => entry.tab === item.id));
  }, [searching, query, state.workspaces, hidden, rules, keys, dictation]);

  const search = (text: string) => {
    setQuery(text);
    setSelectedResult(null);
  };
  const openResult = (entry: SettingsEntry) => {
    search("");
    searchField.current?.blur();
    pick(entry.tab);
    setJump((current) => ({ anchor: entry.anchor, serial: (current?.serial ?? 0) + 1 }));
  };
  const selectTab = (next: SettingsTab) => {
    search("");
    pick(next);
  };
  /** « Enregistrer la clé » elsewhere: « Clés API », that key's row lit up. */
  const openKey = (kind: ApiKeyKind) => openResult({ tab: "keys", title: "", anchor: { id: apiKeyAnchor(kind) } });

  useEffect(() => {
    if (!jump) return undefined;
    const frame = window.requestAnimationFrame(() => {
      if (body.current) revealAnchor(body.current, jump.anchor);
    });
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

  useEffect(() => {
    api
      .swatches()
      .then(setSwatches)
      .catch(() => undefined);
  }, []);

  // Read from files: on every new state (the core tells when it wrote them), and when the
  // window comes back (they may have been edited meanwhile).
  const reload = useCallback(() => {
    api
      .claudeIntegration()
      .then(setIntegration)
      .catch(() => setIntegration(null));
    api
      .allowRules()
      .then(setRules)
      .catch(() => setRules([]));
    api
      .allWorkspaces()
      .then((all) =>
        setHidden(all.filter((w) => w.status === "ignored").sort((a, b) => a.name.localeCompare(b.name, "fr"))),
      )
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

  let content;
  if (tab === "workspaces") {
    content = (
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
      />
    );
  } else if (!settings) {
    content = (
      <Section title={TABS.find((t) => t.id === tab)?.label ?? "Général"}>
        <Group>
          <Row>
            <div className="mi-group-sub">
              {state.startError ?? "Les réglages s’affichent dès que le cœur de Mirador a démarré."}
            </div>
          </Row>
        </Group>
      </Section>
    );
  } else if (tab === "general") {
    content = (
      <GeneralSection state={state} settings={settings} swatches={swatches} change={change} onError={props.onError} />
    );
  } else if (tab === "float") {
    content = <FloatSection settings={settings} change={change} />;
  } else if (tab === "editors") {
    content = (
      <>
        <EditorsSection
          settings={settings}
          editors={editors}
          editorLabel={state.editorLabel}
          change={change}
          onSetup={props.onSetup}
        />
        <HostedSessionsSection settings={settings} editorLabel={state.editorLabel} change={change} />
      </>
    );
  } else if (tab === "integrations") {
    content = (
      <IntegrationSection
        status={integration}
        settings={settings}
        change={change}
        onConfirm={props.onConfirm}
        onConnect={(replace, removeOthers) => run(api.connectClaudeCode(replace, removeOthers))}
        onDisconnect={() => run(api.disconnectClaudeCode())}
      />
    );
  } else if (tab === "keys") {
    content = <ApiKeysSection keys={keys} onConfirm={props.onConfirm} onChanged={reloadKeys} />;
  } else if (tab === "picker") {
    content = (
      <>
        <PickerSection settings={settings} change={change} />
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
  } else {
    content = (
      <RulesSection
        rules={rules ?? []}
        onRemove={(rule) => {
          const file = rule.file.split(/[\\/]/).pop() ?? rule.file;
          props.onConfirm({
            title: "Retirer cette règle ?",
            message: `Claude Code redemandera l’autorisation avant ${rule.rule} (${rule.scopeLabel}). Mirador copie d’abord ${file} en ${file}.bak.`,
            action: "Retirer",
            destructive: true,
            run: () => run(api.removeAllowRule(rule.file, rule.rule)),
          });
        }}
      />
    );
  }

  return (
    <div className="mi-settings">
      <nav className="mi-settings-nav" aria-label="Rubriques des réglages">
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
              <span className="mi-nav-label">{item.label}</span>
            </button>
          );
        })}
      </nav>
      <div className="mi-settings-body" ref={body}>
        {searching ? (
          <SettingsSearchResults results={results} selected={selectedResult} tabs={TABS} onOpen={openResult} />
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
  const selectedHex = (settings.signalColor ?? props.swatches[0]?.hex ?? "").toLowerCase();
  const selected = props.swatches.find((swatch) => swatch.hex.toLowerCase() === selectedHex);
  return (
    <>
      <Section title="Apparence">
        <Group>
          <Row>
            <RowText title="Thème" subtitle="Auto suit le réglage du système" />
            <Segmented
              label="Thème"
              value={settings.appearance}
              options={[
                { value: "auto", label: "Auto" },
                { value: "light", label: "Clair" },
                { value: "dark", label: "Sombre" },
              ]}
              onChange={(appearance) => change({ appearance })}
            />
          </Row>
          <Row>
            <RowText
              title="Verre"
              subtitle="Sur le contenu, il donne de la profondeur. Sans les effets de transparence du système, les fonds restent pleins"
            />
            <Segmented
              label="Verre"
              value={settings.glassContent ? "content" : "bars"}
              options={[
                { value: "bars", label: "Barres seulement" },
                { value: "content", label: "Aussi le contenu" },
              ]}
              onChange={(value) => change({ glassContent: value === "content" })}
            />
          </Row>
          <Row>
            <RowText
              title="Couleur"
              subtitle="Ce qui attend une réponse, « En cours », la sélection et les interrupteurs"
            />
            <div className="mi-swatch-pick">
              <div className="mi-swatches" role="radiogroup" aria-label="Couleur">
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
                      onClick={() => change({ signalColor: index === 0 ? null : swatch.hex })}
                    />
                  );
                })}
              </div>
              {selected ? <span className="mi-swatch-name">{selected.name}</span> : null}
            </div>
          </Row>
          <Row>
            <RowText title="Bouton Autoriser" subtitle="En couleur, ou à l’encre pour une app plus sobre" />
            <Segmented
              label="Bouton Autoriser"
              value={settings.allowButtonStyle}
              options={[
                { value: "color", label: "Couleur" },
                { value: "ink", label: "Encre" },
              ]}
              onChange={(allowButtonStyle) => change({ allowButtonStyle })}
            />
          </Row>
          <AppearancePreview />
        </Group>
      </Section>
      <Section title="Fenêtre">
        <Group>
          <Row>
            <RowText
              title="Masquer les workspaces au repos"
              subtitle="Dans la barre latérale ; les épinglés et celui ouvert restent visibles"
            />
            <Toggle
              label="Masquer les workspaces au repos"
              checked={settings.sidebarHideIdle}
              onChange={(sidebarHideIdle) => change({ sidebarHideIdle })}
            />
          </Row>
        </Group>
      </Section>
      <Section title="Sur cet ordinateur">
        <Group>
          <Row>
            <RowText
              title="Icône dans la barre des tâches"
              subtitle="Mirador reste dans la barre des tâches quand sa fenêtre est fermée"
            />
            <Toggle
              label="Icône dans la barre des tâches"
              checked={settings.showInDock}
              onChange={(showInDock) => change({ showInDock })}
            />
          </Row>
          <Row>
            <RowText
              title="Icône dans la zone de notification"
              subtitle="Le nombre de demandes en attente, près de l’horloge. Elle reste quand l’icône de la barre des tâches est coupée"
            />
            <Toggle
              label="Icône dans la zone de notification"
              checked={settings.showInMenuBar}
              onChange={(showInMenuBar) => change({ showInMenuBar })}
            />
          </Row>
          <Row>
            <RowText title="Ouvrir Mirador à la connexion" subtitle="Dans la zone de notification, sans la fenêtre" />
            <Toggle
              label="Ouvrir Mirador à la connexion"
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
 * « Aperçu » : a strip drawn with the settings above (theme, glass, color, Autoriser button), to
 * see them without a request waiting. Not a request: nothing in it answers anything.
 */
function AppearancePreview() {
  return (
    <div className="mi-group-row mi-preview-row" aria-hidden="true">
      <div className="mi-preview-caption">Aperçu</div>
      <div className="mi-preview">
        <div className="mi-strip-tab is-signal">
          <Callsign text="COO·TOURNÉES" breakable />
          <span className="mi-strip-word">Autorisation</span>
        </div>
        <div className="mi-preview-body">
          <pre className="mi-strip-code">
            <span className="mi-strip-prompt">$ </span>pnpm prisma migrate deploy
          </pre>
          <div className="mi-preview-actions">
            <span className="mi-btn mi-btn--primary mi-btn--sm">Autoriser</span>
            <span className="mi-btn mi-btn--deny mi-btn--sm">Refuser</span>
            <span className="mi-preview-legend">
              <span className="mi-counter">
                <StateGlyph state="waiting" />
                <span className="mi-counter-figure is-signal">2</span> en attente
              </span>
              <span className="mi-counter">
                <StateGlyph state="running" />
                En cours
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
      <RowText
        title="Raccourci global"
        subtitle="Ouvre les conversations depuis n’importe quelle app"
        error={error ?? props.state.shortcutError}
      />
      {editing ? (
        <span className="mi-row mi-row--nowrap">
          <input
            className="mi-field"
            autoFocus
            value={text}
            placeholder="Ctrl+Alt+Espace"
            aria-label="Raccourci global"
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
            Annuler
          </Button>
          <Button size="sm" variant="secondary" onClick={() => void save()}>
            Enregistrer
          </Button>
        </span>
      ) : (
        <span className="mi-row mi-row--nowrap">
          <kbd className="mi-kbd mi-kbd--lg">{props.state.shortcutLabel}</kbd>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              setText(props.state.shortcutLabel === "Aucun" ? "" : props.state.shortcutLabel.replace(/ \+ /g, "+"));
              setEditing(true);
            }}
          >
            Modifier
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
      title="Éditeurs"
      trailing={
        <Button size="sm" variant="secondary" onClick={props.onSetup}>
          Relancer la configuration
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
      <Help>
        Sans choix enregistré, Mirador suit chaque éditeur installé avec l’extension Claude Code. L’éditeur des
        nouvelles sessions reste toujours suivi.
      </Help>
    </Section>
  );
}

// MARK: - Fenêtre flottante

function FloatSection(props: { settings: SettingsView; change: (edit: Partial<SettingsView>) => void }) {
  const cards = Math.min(Math.max(props.settings.notchCards, 1), 5);
  return (
    <Section title="Fenêtre flottante">
      <Group>
        <Row>
          <RowText title="Son à l’arrivée d’une demande" />
          <Toggle
            label="Son à l’arrivée d’une demande"
            checked={props.settings.notchSound}
            onChange={(notchSound) => props.change({ notchSound })}
          />
        </Row>
        <Row>
          <RowText title="Cartes affichées" subtitle="Les demandes suivantes restent dans la fenêtre." />
          <span className="mi-stepper" role="group" aria-label="Cartes affichées">
            <button
              type="button"
              className="mi-stepper-btn"
              aria-label="Moins"
              disabled={cards <= 1}
              onClick={() => props.change({ notchCards: cards - 1 })}
            >
              <Icon name="minus" size={12} w={1.8} />
            </button>
            <span className="mi-stepper-value">{cards}</span>
            <button
              type="button"
              className="mi-stepper-btn"
              aria-label="Plus"
              disabled={cards >= 5}
              onClick={() => props.change({ notchCards: cards + 1 })}
            >
              <Icon name="plus" size={12} w={1.8} />
            </button>
          </span>
        </Row>
      </Group>
      <Help>Elle s’ouvre en haut de l’écran quand une demande arrive, et ne répond jamais sans un clic.</Help>
    </Section>
  );
}

// MARK: - Choix du projet

function PickerSection(props: { settings: SettingsView; change: (edit: Partial<SettingsView>) => void }) {
  return (
    <Section title="Choix du projet">
      <Group>
        <Row>
          <RowText title="Modèle de secours" subtitle="Quand les mots-clés ne suffisent pas à choisir le projet." />
          <Segmented
            label="Modèle de secours"
            value={props.settings.fallbackPicker}
            options={[
              { value: "off", label: "Aucun" },
              { value: "ollama", label: "Ollama (local)" },
              { value: "haiku", label: "Claude Haiku" },
            ]}
            onChange={(fallbackPicker) => props.change({ fallbackPicker })}
          />
        </Row>
      </Group>
      {props.settings.fallbackPicker === "ollama" ? (
        <Help>Ollama doit être lancé sur cet ordinateur, avec le modèle {props.settings.ollamaModel}.</Help>
      ) : null}
      <Help>Haiku consomme quelques centaines de tokens par lancement, sur l’abonnement Claude.</Help>
    </Section>
  );
}

// MARK: - Réponse proposée

/**
 * « Réponse proposée » : the core words what leaves the machine, and with which key. Without a
 * key the switch cannot be turned on (it can still be turned off), and « Enregistrer une clé »
 * leads to « Clés API ».
 */
function ReplySuggestionSection(props: {
  setting: ReplySuggestionSettingView | null;
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
  onOpenKeys: () => void;
}) {
  if (!props.setting) return null;
  const on = props.settings.suggestReplies;
  return (
    <Section title="Chat">
      <Group>
        <Row>
          <RowText title={props.setting.title} subtitle={props.setting.detail} />
          {!props.setting.available ? <KeyButton label="Enregistrer une clé" onClick={props.onOpenKeys} /> : null}
          <Toggle
            label={props.setting.title}
            checked={on}
            disabled={!props.setting.available && !on}
            onChange={(suggestReplies) => props.change({ suggestReplies })}
          />
        </Row>
      </Group>
    </Section>
  );
}

// MARK: - Workspaces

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
}) {
  // Pinned first, then by name.
  const sorted = [...props.workspaces].sort((a, b) =>
    a.pinned !== b.pinned ? (a.pinned ? -1 : 1) : a.name.localeCompare(b.name, "fr"),
  );
  return (
    <Section title="Workspaces" trailing={<DetectButton detecting={props.detecting} onClick={props.onDetect} />}>
      <Group>
        {sorted.length === 0 ? (
          <Row>
            <div className="mi-group-sub">Aucun workspace détecté. Une nouvelle détection peut en trouver.</div>
          </Row>
        ) : (
          sorted.map((workspace) => (
            <Row key={workspace.id} anchor={workspaceAnchor(workspace.id)}>
              <RowText title={workspace.name} subtitle={workspace.reposLabel} />
              <span className="mi-row mi-row--nowrap">
                <Button
                  size="sm"
                  variant="secondary"
                  selected={workspace.pinned}
                  title={workspace.pinned ? "Désépingler" : "Épingler en tête de la barre latérale"}
                  onClick={() => props.onPin(workspace.id, !workspace.pinned)}
                >
                  {workspace.pinned ? "Désépingler" : "Épingler"}
                </Button>
                <Button size="sm" variant="secondary" onClick={() => props.onHide(workspace.id)}>
                  Masquer
                </Button>
              </span>
            </Row>
          ))
        )}
      </Group>
      <Help>
        Mirador lit les dossiers récents des éditeurs installés et de Claude Code, et les fichiers .code-workspace. Un
        workspace épinglé reste en tête de la barre latérale ; un workspace masqué disparaît des listes et ses sessions
        vont au workspace qui le contient.
      </Help>
      {props.hidden.length > 0 ? (
        <>
          <div className="mi-rule-group" data-settings-anchor={HIDDEN_WORKSPACES_ANCHOR}>
            <h3 className="mi-subsection-title">Masqués</h3>
            <Group>
              {props.hidden.map((workspace) => (
                <Row key={workspace.id} anchor={workspaceAnchor(workspace.id)}>
                  <RowText title={workspace.name} subtitle={workspace.reposLabel} />
                  <Button size="sm" variant="secondary" onClick={() => props.onShow(workspace.id)}>
                    Afficher
                  </Button>
                </Row>
              ))}
            </Group>
          </div>
          <Help>Un workspace affiché de nouveau reprend les sessions de ses dossiers.</Help>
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
      <h3 className="mi-subsection-title">Dossiers ponctuels</h3>
      <Group>
        <Row>
          <RowText
            title="Dossier des sessions sans workspace"
            subtitle={settings.scratchIsDefault ? `${settings.scratchFolder} · par défaut` : settings.scratchFolder}
            error={error}
          />
          {editing ? (
            <span className="mi-row mi-row--nowrap">
              <input
                className="mi-field"
                autoFocus
                value={text}
                placeholder={settings.defaultScratchFolder}
                aria-label="Dossier des sessions sans workspace"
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
                Annuler
              </Button>
              <Button size="sm" variant="secondary" onClick={() => save(text.trim() === "" ? null : text)}>
                Enregistrer
              </Button>
            </span>
          ) : (
            <span className="mi-row mi-row--nowrap">
              {settings.scratchIsDefault ? null : (
                <Button
                  size="sm"
                  variant="quiet"
                  title={`Revenir à ${settings.defaultScratchFolder}`}
                  onClick={() => save(null)}
                >
                  Par défaut
                </Button>
              )}
              <Button
                size="sm"
                variant="secondary"
                title="Le dossier où « Sans workspace » lance une conversation"
                onClick={() => {
                  setText(settings.scratchFolder);
                  setEditing(true);
                }}
              >
                Modifier
              </Button>
            </span>
          )}
        </Row>
        {settings.folders.length === 0 ? (
          <Row>
            <div className="mi-group-sub">
              Aucun dossier. « Toujours ponctuel dans ce dossier », sur une session de « Non classé », en ajoute un.
            </div>
          </Row>
        ) : (
          settings.folders.map((folder) => (
            <Row key={folder.path}>
              <RowText title={folder.label} />
              <Button
                size="sm"
                variant="secondary"
                title="Ses sessions reviennent dans « Non classé »"
                ariaLabel={`Retirer ${folder.label}`}
                onClick={() => props.onRemove(folder.path)}
              >
                Retirer
              </Button>
            </Row>
          ))
        )}
      </Group>
      <Help>
        Une session lancée dans un de ces dossiers, pas dans ses sous-dossiers, est ponctuelle : elle quitte « Non
        classé » sans workspace, et ses demandes arrivent toujours dans la fenêtre flottante. Un workspace qui couvre le
        dossier l’emporte.
      </Help>
    </>
  );
}

// MARK: - Intégrations

function IntegrationSection(props: {
  status: IntegrationStatus | null;
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
  onConfirm: (confirmation: Confirmation) => void;
  onConnect: (replaceNotifications: boolean, removeOtherApps: boolean) => void;
  onDisconnect: () => void;
}) {
  const [removeOtherApps, setRemoveOtherApps] = useState(true);
  const [replaceNotifications, setReplaceNotifications] = useState(true);
  const status = props.status;

  // Not connected, connected with old hooks, or other hooks the user may want gone.
  const canConnect =
    status !== null &&
    status.readable &&
    (!status.installed || !status.upToDate || status.otherApps.length > 0 || status.foreignNotifications.length > 0);
  // Up to date already: only the checked removals would change the file.
  const changesSomething =
    status !== null &&
    (!status.installed ||
      !status.upToDate ||
      (removeOtherApps && status.otherApps.length > 0) ||
      (replaceNotifications && status.foreignNotifications.length > 0));

  const connect = () => {
    if (!status) return;
    const removing = removeOtherApps && status.otherApps.length > 0 ? status.otherApps : [];
    const replace = replaceNotifications && status.foreignNotifications.length > 0;
    const lines = [
      `Mirador copie ${status.settingsPath} en settings.json.bak, puis y écrit ses hooks et sa ligne d’état : Claude Code lui enverra ses demandes d’autorisation, ses questions et l’usage du forfait. Une ligne d’état déjà en place continue de s’afficher.`,
    ];
    if (removing.length > 0) lines.push(`Les hooks de ${removing.join(", ")} seront retirés.`);
    if (replace) lines.push("Le hook de notification actuel sera remplacé par celui de Mirador.");
    props.onConfirm({
      title: status.installed ? "Mettre à jour la connexion ?" : "Connecter Claude Code ?",
      message: lines.join(" "),
      action: status.installed ? "Mettre à jour" : "Connecter",
      destructive: false,
      run: () => props.onConnect(replace, removing.length > 0),
    });
  };
  const disconnect = () => {
    if (!status) return;
    props.onConfirm({
      title: "Déconnecter Claude Code ?",
      message: `Mirador copie ${status.settingsPath} en settings.json.bak, puis en retire ses hooks et sa ligne d’état (l’ancienne revient). Les demandes ne passeront plus par Mirador.`,
      action: "Déconnecter",
      destructive: true,
      run: props.onDisconnect,
    });
  };

  return (
    <Section title="Intégrations">
      <Group>
        {status ? (
          <>
            <Row>
              <div className="mi-group-main">
                <RowText
                  title="Claude Code"
                  subtitle={status.readable ? status.label : null}
                  error={
                    !status.readable
                      ? status.label
                      : status.hookPath
                        ? null
                        : "mirador-hook est absent de cette installation."
                  }
                />
                <div className="mi-mono-inline mi-muted mi-ellipsis">{status.settingsPath}</div>
              </div>
              <span className="mi-row mi-row--nowrap">
                {status.installed ? (
                  <Button size="sm" variant="secondary" disabled={!status.readable} onClick={disconnect}>
                    Déconnecter
                  </Button>
                ) : null}
                {canConnect ? (
                  <Button size="sm" variant="ink" disabled={!changesSomething || !status.hookPath} onClick={connect}>
                    {status.installed ? "Mettre à jour" : "Connecter Claude Code"}
                  </Button>
                ) : null}
              </span>
            </Row>
            {canConnect && status.otherApps.length > 0 ? (
              <CheckRow
                title={`Retirer les hooks de : ${status.otherApps.join(", ")}`}
                subtitle="Ces apps reçoivent aussi les demandes de Claude Code."
                checked={removeOtherApps}
                onChange={setRemoveOtherApps}
              />
            ) : null}
            {canConnect && status.foreignNotifications.length > 0 ? (
              <CheckRow
                title="Remplacer le hook de notification actuel"
                subtitle="Mirador prévient déjà quand Claude attend une réponse."
                commands={status.foreignNotifications}
                checked={replaceNotifications}
                onChange={setReplaceNotifications}
              />
            ) : null}
          </>
        ) : (
          <Row>
            <RowText
              title="Claude Code"
              subtitle="Mirador ne peut pas lire les réglages de Claude Code pour l’instant."
            />
          </Row>
        )}
        <Row>
          <RowText
            title="Quotas demandés à Claude Code"
            subtitle="Claude Code lancé sans message, comme « /usage » : aucun token dépensé."
          />
          <Toggle
            label="Quotas demandés à Claude Code"
            checked={props.settings.usageFromClaudeCode}
            onChange={(usageFromClaudeCode) => props.change({ usageFromClaudeCode })}
          />
        </Row>
      </Group>
      <Help>
        Mirador ne modifie les réglages de Claude Code qu’après un clic, et toujours après une copie settings.json.bak.
      </Help>
    </Section>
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

// MARK: - Toujours autorisé

function RulesSection(props: { rules: AllowRuleView[]; onRemove: (rule: AllowRuleView) => void }) {
  // Every project first, then each project by name; the core's order inside a group.
  const groups = ruleGroups(props.rules);

  return (
    <Section title="Toujours autorisé">
      {groups.length === 0 ? (
        <Group>
          <Row>
            <div className="mi-group-sub">Aucune règle.</div>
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
                    ariaLabel={`Retirer ${rule.rule}`}
                    title="Retirer la règle"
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
      <Help>
        Claude Code ne demande plus d’autorisation pour ces commandes. Tous les projets : ~/.claude/settings.json ; un
        projet : son .claude/settings.local.json.
      </Help>
    </Section>
  );
}
