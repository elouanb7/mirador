// The first setup (the mockup « Bienvenue »), a glass dialog before the main view (and again from
// Réglages › Éditeurs): which editors Mirador follows, where new sessions open, and what
// « Connecter Claude Code » does. « Terminer » saves the choice; « Terminer et connecter Claude
// Code » saves it and opens Réglages › Intégrations, where the connection is one more click
// after its confirmation; « Passer » keeps the core's defaults (every editor found with the
// Claude Code extension).
import { useEffect, useState } from "react";
import type { EditorView, SettingsView } from "../types";
import { Button } from "../components/Button";
import { Check } from "../components/Check";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { initialSetup, useEditors, withDefault } from "../components/Editors";
import { Select } from "../components/Select";

export function SetupScreen(props: {
  settings: SettingsView;
  /** The default editor's name, for when the list does not hold it. */
  editorLabel: string;
  onFinish: (edit: Partial<SettingsView>) => void;
  onSkip: () => void;
  onFinishAndConnect: (edit: Partial<SettingsView>) => void;
}) {
  const editors = useEditors();
  // The settings as they were when the screen opened: the starting point of the choice.
  const [start] = useState(props.settings);
  const [choice, setChoice] = useState<{ checked: string[]; editor: string } | null>(null);

  // Pre-ticked once the list arrives; a later read (the window coming back) keeps the choice.
  useEffect(() => {
    if (editors && choice === null) setChoice(initialSetup(start, editors));
  }, [editors, choice, start]);

  const checked = choice?.checked ?? [];
  const editor = choice?.editor ?? start.editor;
  const edit = (): Partial<SettingsView> => ({ editors: withDefault(checked, editor), editor, setupDone: true });

  const toggle = (id: string, on: boolean) =>
    setChoice({ editor, checked: on ? [...checked, id] : checked.filter((x) => x !== id) });
  const pickDefault = (id: string) => setChoice({ editor: id, checked: withDefault(checked, id) });

  return (
    <div className="mi-setup">
      <div className="mi-welcome" role="dialog" aria-modal="true" aria-labelledby="welcome-title">
        <div className="mi-welcome-head">
          <svg className="mi-welcome-mark" width="32" height="32" viewBox="0 0 18 18" fill="none" aria-hidden="true">
            <circle cx="9" cy="9" r="7.25" stroke="currentColor" strokeWidth="1.25" />
            <circle cx="9" cy="9" r="2.5" fill="var(--signal)" />
          </svg>
          <h1 id="welcome-title" className="mi-welcome-title">
            Bienvenue dans Mirador
          </h1>
          <p className="mi-welcome-lead">
            Mirador suit les sessions Claude Code et ouvre chaque projet dans son éditeur. Éditeurs trouvés sur cet
            ordinateur :
          </p>
        </div>

        <EditorList editors={editors} checked={checked} defaultId={editor} onToggle={toggle} />
        <p className="mi-welcome-help">{pretickedHelp(start, editors)}</p>

        <div className="mi-welcome-default">
          <div className="mi-welcome-default-text">
            <div>Éditeur des nouvelles sessions</div>
            <div className="mi-welcome-sub">Un workspace déjà ouvert ailleurs garde son éditeur</div>
          </div>
          <DefaultEditorSelect editors={editors} value={editor} valueName={props.editorLabel} onChange={pickDefault} />
        </div>

        <div className="mi-welcome-connect">
          <div className="mi-welcome-connect-title">Connecter Claude Code</div>
          <ul>
            <li>
              Copie de <span className="mi-mono">settings.json</span> (dans le dossier .claude) en{" "}
              <span className="mi-mono">settings.json.bak</span>
            </li>
            <li>
              Ajout des hooks qui envoient à Mirador les autorisations et les questions, et de la ligne d’état qui
              relève l’usage du forfait
            </li>
            <li>Rien d’autre ne change ; Réglages › Intégrations les retire</li>
          </ul>
        </div>

        <p className="mi-welcome-note">
          Les sessions lancées dans un terminal ou un IDE JetBrains sont reconnues aussi.
        </p>

        <div className="mi-welcome-foot">
          <Button variant="quiet" title="Garde les réglages actuels." onClick={props.onSkip}>
            Passer
          </Button>
          <span className="mi-spacer" />
          <Button variant="secondary" disabled={choice === null} onClick={() => props.onFinish(edit())}>
            Terminer
          </Button>
          <Button variant="ink" disabled={choice === null} onClick={() => props.onFinishAndConnect(edit())}>
            Terminer et connecter Claude Code
          </Button>
        </div>
      </div>
    </div>
  );
}

/** One row per editor: its checkbox, its initial, its name, what was found of it. */
function EditorList(props: {
  editors: EditorView[] | null;
  checked: string[];
  defaultId: string;
  onToggle: (id: string, checked: boolean) => void;
}) {
  if (props.editors === null) {
    return (
      <div className="mi-welcome-editors">
        <div className="mi-welcome-editor">
          <Busy />
          <span className="mi-welcome-sub">Recherche des éditeurs…</span>
        </div>
      </div>
    );
  }
  if (props.editors.length === 0) {
    return (
      <div className="mi-welcome-editors">
        <div className="mi-welcome-editor">
          <span className="mi-welcome-sub">Aucun éditeur trouvé.</span>
        </div>
      </div>
    );
  }
  return (
    <div className="mi-welcome-editors">
      {props.editors.map((editor) => {
        const isDefault = editor.id === props.defaultId;
        const on = isDefault || props.checked.includes(editor.id);
        const toggle = () => {
          if (!isDefault) props.onToggle(editor.id, !on);
        };
        return (
          <div key={editor.id} className="mi-welcome-editor">
            <Check
              checked={on}
              label={editor.name}
              disabled={isDefault}
              title={isDefault ? "Éditeur des nouvelles sessions : toujours suivi." : undefined}
              onChange={toggle}
            />
            {/* The name ticks too, like a label; the checkbox stays the control. */}
            <span className={cx("mi-welcome-editor-hit", !isDefault && "mi-clickable")} onClick={toggle}>
              <span className="mi-welcome-initial" aria-hidden="true">
                {editor.name.charAt(0)}
              </span>
              <span className="mi-welcome-editor-text">
                <span>{editor.name}</span>
                <span className={cx("mi-welcome-sub", !editor.installed && "is-faint")}>
                  {editorNote(editor, isDefault)}
                </span>
              </span>
            </span>
          </div>
        );
      })}
    </div>
  );
}

/** « Extension Claude Code installée », « Installé, sans l’extension Claude Code », « Non installé ». */
function editorNote(editor: EditorView, isDefault: boolean): string {
  const found = !editor.installed
    ? "Non installé"
    : editor.claudeExtension
      ? "Extension Claude Code installée"
      : "Installé, sans l’extension Claude Code";
  return isDefault ? `${found} · toujours suivi` : found;
}

/** The editors that take a prompt, installed ones only. */
function DefaultEditorSelect(props: {
  editors: EditorView[] | null;
  value: string;
  valueName: string;
  onChange: (id: string) => void;
}) {
  const all = props.editors ?? [];
  const installed = all.filter((e) => e.canLaunch && (e.installed || e.id === props.value));
  const options = (installed.length > 0 ? installed : all.filter((e) => e.canLaunch)).map((e) => ({
    value: e.id,
    label: e.installed ? e.name : `${e.name} (non installé)`,
  }));
  if (!options.some((o) => o.value === props.value)) options.unshift({ value: props.value, label: props.valueName });
  return (
    <Select
      label="Éditeur des nouvelles sessions"
      value={props.value}
      options={options}
      disabled={props.editors === null}
      onChange={props.onChange}
    />
  );
}

/** Why these editors are ticked. */
function pretickedHelp(settings: SettingsView, editors: EditorView[] | null): string {
  if (editors === null) return "Mirador cherche les éditeurs installés.";
  if (settings.editors.length > 0) return "Cochés : les éditeurs suivis jusqu’ici.";
  const withExtension = editors.some((e) => e.installed && e.claudeExtension);
  return withExtension
    ? "Cochés d’office : les éditeurs installés avec l’extension Claude Code."
    : "Aucun éditeur installé n’a l’extension Claude Code : les éditeurs installés sont cochés d’office.";
}
