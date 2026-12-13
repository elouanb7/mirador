// The editors Mirador follows (Réglages › Éditeurs, first setup): one checkbox per editor with
// what was found of it, and the editor new sessions open in. The default editor is always
// followed, as the core watches it whatever the choice.
import { useCallback, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "../api";
import { t } from "../i18n";
import type { EditorView, SettingsView } from "../types";
import { Check } from "./Check";
import { cx } from "./cx";
import { Busy, Row, RowText } from "./Layout";
import { Select } from "./Select";

/**
 * The core's editors (the VS Code family, installed first), read again when the window comes
 * back (one may have been installed meanwhile). `null` while the first read runs.
 */
export function useEditors(): EditorView[] | null {
  const [editors, setEditors] = useState<EditorView[] | null>(null);
  const load = useCallback(() => {
    api
      .editors()
      .then(setEditors)
      .catch(() => setEditors((current) => current ?? []));
  }, []);
  useEffect(load, [load]);
  useEffect(() => {
    const unlisten = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) load();
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [load]);
  return editors;
}

/** `ids` with the default editor in it: the core always follows that one. */
export function withDefault(ids: string[], defaultId: string): string[] {
  return ids.includes(defaultId) ? ids : [defaultId, ...ids];
}

/** The editors followed now: those chosen, else every one found with the Claude Code extension. */
export function followedEditors(settings: SettingsView, editors: EditorView[]): string[] {
  const chosen =
    settings.editors.length > 0
      ? settings.editors
      : editors.filter((e) => e.installed && e.claudeExtension).map((e) => e.id);
  return withDefault(chosen, settings.editor);
}

/**
 * The first setup's starting point: the editors already chosen, else the installed ones with
 * the Claude Code extension, else the installed ones; the default editor stays when it is
 * installed and takes a prompt, otherwise the first such editor ticked (or installed).
 */
export function initialSetup(settings: SettingsView, editors: EditorView[]): { checked: string[]; editor: string } {
  const installed = editors.filter((e) => e.installed);
  const withExtension = installed.filter((e) => e.claudeExtension);
  const known = new Set(editors.map((e) => e.id));
  const checked =
    settings.editors.length > 0
      ? settings.editors.filter((id) => known.has(id))
      : (withExtension.length > 0 ? withExtension : installed).map((e) => e.id);
  const launchable = (id: string) => editors.some((e) => e.id === id && e.installed && e.canLaunch);
  const editor =
    (launchable(settings.editor) ? settings.editor : undefined) ??
    checked.find(launchable) ??
    installed.find((e) => e.canLaunch)?.id ??
    settings.editor;
  return { checked: withDefault(checked, editor), editor };
}

/** One row per editor: its checkbox, its name, what was found of it. */
export function EditorRows(props: {
  editors: EditorView[] | null;
  checked: string[];
  defaultId: string;
  onToggle: (id: string, checked: boolean) => void;
}) {
  if (props.editors === null) {
    return (
      <Row>
        <Busy />
        <div className="mi-group-sub">{t("Recherche des éditeurs…")}</div>
      </Row>
    );
  }
  if (props.editors.length === 0) {
    return (
      <Row>
        <div className="mi-group-sub">{t("Aucun éditeur trouvé.")}</div>
      </Row>
    );
  }
  return (
    <>
      {props.editors.map((editor) => {
        const isDefault = editor.id === props.defaultId;
        const checked = isDefault || props.checked.includes(editor.id);
        const toggle = () => {
          if (!isDefault) props.onToggle(editor.id, !checked);
        };
        return (
          <Row key={editor.id}>
            <Check
              checked={checked}
              label={editor.name}
              disabled={isDefault}
              title={isDefault ? t("Éditeur des nouvelles sessions : toujours suivi.") : undefined}
              onChange={toggle}
            />
            <div className={cx("mi-group-main", !isDefault && "mi-clickable")} onClick={toggle}>
              <div className="mi-group-title">{editor.name}</div>
              {isDefault ? (
                <div className="mi-group-sub">{t("Éditeur des nouvelles sessions, toujours suivi.")}</div>
              ) : null}
            </div>
            <span className="mi-row mi-row--tight mi-row--nowrap">
              {editor.claudeExtension ? (
                <span className="mi-badge mi-badge--idle">{t("Extension Claude Code")}</span>
              ) : null}
              <span className={cx("mi-badge", editor.installed ? "mi-badge--idle" : "mi-badge--off")}>
                {editor.installed ? t("Installé") : t("Non installé")}
              </span>
            </span>
          </Row>
        );
      })}
    </>
  );
}

/** « Éditeur des nouvelles sessions » : the editors that take a prompt, installed ones only. */
export function DefaultEditorRow(props: {
  editors: EditorView[] | null;
  value: string;
  /** The default editor's name, for when the list does not hold it. */
  valueName: string;
  onChange: (id: string) => void;
}) {
  const all = props.editors ?? [];
  const installed = all.filter((e) => e.canLaunch && (e.installed || e.id === props.value));
  const options = (installed.length > 0 ? installed : all.filter((e) => e.canLaunch)).map((e) => ({
    value: e.id,
    label: e.installed ? e.name : t("{0} (non installé)", e.name),
  }));
  if (!options.some((o) => o.value === props.value)) options.unshift({ value: props.value, label: props.valueName });
  return (
    <Row>
      <RowText
        title={t("Éditeur des nouvelles sessions")}
        subtitle={t(
          "Une demande lancée depuis Mirador s’y ouvre, pré-remplie ; un workspace déjà ouvert ailleurs garde son éditeur.",
        )}
      />
      <Select
        label={t("Éditeur des nouvelles sessions")}
        value={props.value}
        options={options}
        disabled={props.editors === null}
        onChange={props.onChange}
      />
    </Row>
  );
}
