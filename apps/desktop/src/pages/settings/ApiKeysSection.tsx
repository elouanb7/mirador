// « Clés API » (the Mac's `ApiKeysTab`): the keys that can pay for a session (Anthropic, DeepSeek,
// Kimi, Meta, Z.ai, OpenRouter) with « Compte par défaut », then those that help Mirador (Linear,
// TypeSafe for Jev, ElevenLabs and Wispr Flow for the dictation). Linear has a key per Linear
// workspace, listed under it. The core checks a key with its service before it saves it in the
// system's keychain; it is never shown again, never written to a file: a saved key can only be
// replaced or removed.
import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../../api";
import type { ApiKeyKind, ApiKeyView, SettingsView } from "../../types";
import { Button } from "../../components/Button";
import type { Confirmation } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { Busy, Group, Row, Section } from "../../components/Layout";
import { StateGlyph } from "../../components/StatusBadge";
import { cx } from "../../components/cx";
import { t } from "../../i18n";
import { LinearConnections } from "../../linear/Settings";
import { useLinear } from "../../linear/store";
import { apiKeyAnchor } from "../SettingsSearch";
import { OpenRouterModelsRow, SessionAccountRow, sessionAccounts } from "./SessionAccounts";
import "../../styles/settings.css";

/** A jump to a key's row (« Enregistrer la clé » elsewhere, a search result); a new serial each time. */
export interface ApiKeyEditRequest {
  kind: ApiKeyKind;
  serial: number;
}

export function ApiKeysSection(props: {
  /** null while the core is read. */
  keys: ApiKeyView[] | null;
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
  /** The row a jump leads to: its editor opens when it has no key. */
  editRequest: ApiKeyEditRequest | null;
  onConfirm: (confirmation: Confirmation) => void;
  /** After a save, a removal or a new try: reads the keys again. */
  onChanged: () => Promise<void>;
}) {
  const { keys, settings, change } = props;
  const row = (view: ApiKeyView) => (
    <ApiKeyRow
      key={view.kind}
      view={view}
      editRequest={props.editRequest?.kind === view.kind ? props.editRequest.serial : null}
      onConfirm={props.onConfirm}
      onChanged={props.onChanged}
    />
  );
  const accounts = sessionAccounts(keys ?? [], settings);
  return (
    <>
      <Section
        title={t("Modèles d’IA")}
        hint={t(
          "Une session lancée avec une de ces clés est facturée au token par son fournisseur, à la place de l’abonnement. Anthropic ne garantit Claude Code qu’avec ses propres modèles.",
        )}
      >
        <Group>
          {keys ? (
            <>
              {accounts.length > 0 ? (
                <SessionAccountRow accounts={accounts} settings={settings} change={change} />
              ) : null}
              {keys
                .filter((view) => view.runsSessions)
                .flatMap((view) => [
                  row(view),
                  view.kind === "openrouter" && view.saved ? (
                    <OpenRouterModelsRow key="openrouter-models" settings={settings} change={change} />
                  ) : null,
                ])}
            </>
          ) : (
            <Row>
              <div className="mi-group-sub mi-settings-note">
                <Busy />
                {t("Lecture du trousseau…")}
              </div>
            </Row>
          )}
        </Group>
      </Section>
      {keys ? (
        <Section title={t("Autres services")}>
          <Group>{keys.filter((view) => !view.runsSessions).map(row)}</Group>
        </Section>
      ) : null}
    </>
  );
}

/** « platform.claude.com », for the tooltip of « Créer une clé ». */
function hostOf(page: string): string {
  try {
    return new URL(page).host;
  } catch {
    return page;
  }
}

/**
 * A key: name and purpose, its state; at its right « Ajouter la clé » (with « Créer une clé ↗ »,
 * « Demander l’accès ↗ » for Wispr Flow, which opens the page of the service that gives it), or
 * « Remplacer » and « Retirer » once saved, or « Réessayer » when the system keeps it locked.
 * « Ajouter la clé » and « Remplacer » open the editor under the words: a field to paste the key,
 * « Annuler » and « Enregistrer ». A jump to a key not saved opens it too.
 */
function ApiKeyRow(props: {
  view: ApiKeyView;
  /** The serial of a jump to this row, or null. */
  editRequest: number | null;
  onConfirm: (confirmation: Confirmation) => void;
  onChanged: () => Promise<void>;
}) {
  const { view } = props;
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const candidate = text.trim();
  // Linear: a key per Linear workspace.
  const connectionCount = useLinear((linear) => linear.page?.connections.length ?? 0);
  const hasSeveral = view.kind === "linear" && view.saved;
  const listsConnections = view.kind === "linear" && connectionCount > 0;

  const edit = () => {
    if (view.locked || busy) return;
    setError(null);
    setEditing(true);
  };
  // « Enregistrer la clé » elsewhere, or a search result: the field, ready to paste.
  useEffect(() => {
    if (props.editRequest !== null && !view.saved) edit();
  }, [props.editRequest]);
  // Open, and again after a refusal (the field was disabled during the check).
  useEffect(() => {
    if (editing && !busy) field.current?.focus({ preventScroll: true });
  }, [editing, busy]);

  /** « Annuler », Escape: the editor closes, what was pasted goes. */
  const cancel = () => {
    if (busy) return;
    setText("");
    setError(null);
    setEditing(false);
  };
  // The core checks the key with its service (network) before saving it. Saved: the keys are read
  // again, then the editor closes. Refused: the error under the field, the key kept so a typo can
  // be fixed.
  const save = () => {
    if (candidate === "" || busy) return;
    setBusy(true);
    setError(null);
    api
      .saveApiKey(view.kind, candidate)
      .then(() =>
        props.onChanged().finally(() => {
          setText("");
          setEditing(false);
        }),
      )
      .catch((failure) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };
  const retry = () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    api
      .retryApiKey(view.kind)
      .catch((failure) => setError(errorText(failure)))
      .finally(() => {
        setBusy(false);
        void props.onChanged();
      });
  };
  const remove = () => {
    setBusy(true);
    setError(null);
    api
      .removeApiKey(view.kind)
      .catch((failure) => setError(errorText(failure)))
      .finally(() => {
        setBusy(false);
        void props.onChanged();
      });
  };
  const confirmRemoval = () =>
    props.onConfirm({
      title: t("Retirer la clé {0} ?", view.name),
      message: t("La clé est effacée du trousseau du système."),
      action: t("Retirer"),
      destructive: true,
      run: remove,
    });

  const page = view.whereToGet;
  const getKeyLink = page ? (
    <Button
      size="sm"
      variant="quiet"
      title={hostOf(page)}
      onClick={() => void api.openLink(page).catch((failure) => setError(errorText(failure)))}
    >
      {view.getKeyLabel}
      <Icon name="out" size={10} w={1.8} />
    </Button>
  ) : null;

  let actions;
  if (view.locked) {
    // The key is there: asking the system again beats typing it again.
    actions = (
      <span className="mi-row mi-row--nowrap">
        <Button size="sm" variant="secondary" disabled={busy} onClick={retry}>
          {busy ? <Busy /> : null}
          {t("Réessayer")}
        </Button>
      </span>
    );
  } else {
    // The actions at rest stay in the layout while the editor is open (hidden), so the words
    // keep their width; only « Créer une clé ↗ » shows then.
    actions = (
      <span className="mi-key-actions">
        <span className={cx("mi-row mi-row--nowrap", editing && "is-hidden")}>
          {hasSeveral ? (
            <>
              {getKeyLink}
              <Button
                size="sm"
                variant="secondary"
                disabled={busy}
                title={t("La clé d’un autre workspace Linear, ou une nouvelle clé pour l’un de ceux-ci.")}
                onClick={edit}
              >
                <Icon name="key" size={12} />
                {t("Ajouter une clé")}
              </Button>
            </>
          ) : view.saved ? (
            <>
              <Button size="sm" variant="secondary" disabled={busy} onClick={edit}>
                {t("Remplacer")}
              </Button>
              <Button size="sm" variant="quiet" disabled={busy} onClick={confirmRemoval}>
                {t("Retirer")}
              </Button>
            </>
          ) : (
            <>
              {getKeyLink}
              <Button size="sm" variant="secondary" onClick={edit}>
                <Icon name="key" size={12} />
                {t("Ajouter la clé")}
              </Button>
            </>
          )}
        </span>
        {editing ? <span className="mi-row mi-row--nowrap">{getKeyLink}</span> : null}
      </span>
    );
  }

  const words = (
    <div>
      <div className="mi-group-title">{view.name}</div>
      <div className="mi-group-sub">{view.usage}</div>
    </div>
  );
  return (
    <Row align="start" anchor={apiKeyAnchor(view.kind)}>
      <div className="mi-group-main mi-key">
        {listsConnections ? (
          <>
            {/* Its lines take the whole width: their buttons line up with those above. */}
            <div className="mi-key-head">
              {words}
              {actions}
            </div>
            <LinearConnections disabled={busy} onConfirm={props.onConfirm} onError={setError} />
          </>
        ) : (
          <>
            {words}
            {/* No key: « Ajouter la clé » says it. */}
            {view.isAbsent ? null : (
              <div className={cx("mi-key-status", view.saved && "is-saved")}>
                <StateGlyph state={view.saved ? "review" : view.locked ? "error" : "idle"} />
                <span>{view.status}</span>
              </div>
            )}
          </>
        )}
        {editing ? (
          <div className="mi-key-editor">
            {/* The look of « Rechercher »: a key icon, then the key as dots. */}
            <label className={cx("mi-key-field", busy && "is-busy")}>
              <Icon name="key" size={13} />
              <input
                ref={field}
                type="password"
                value={text}
                placeholder={t("Coller la clé {0}", view.name)}
                aria-label={t("Clé {0}", view.name)}
                autoComplete="off"
                autoCorrect="off"
                autoCapitalize="off"
                spellCheck={false}
                disabled={busy}
                onChange={(event) => setText(event.target.value)}
                onKeyDown={(event) => {
                  if (event.nativeEvent.isComposing) return;
                  if (event.key === "Enter") {
                    event.preventDefault();
                    save();
                  } else if (event.key === "Escape") {
                    event.preventDefault();
                    event.stopPropagation();
                    cancel();
                  }
                }}
              />
            </label>
            <Button size="sm" variant="quiet" disabled={busy} onClick={cancel}>
              {t("Annuler")}
            </Button>
            {/* Both labels laid out: the button keeps its width while the core checks; full
                strength meanwhile, a second click does nothing. */}
            <Button size="sm" variant="accent" className="mi-key-save" disabled={candidate === ""} onClick={save}>
              <span className={cx(busy && "is-hidden")}>{t("Enregistrer")}</span>
              <span className={cx(!busy && "is-hidden")}>
                <Busy />
                {t("Vérification…")}
              </span>
            </Button>
          </div>
        ) : null}
        {error ? (
          <div className="mi-group-sub mi-error">
            <Icon name="triangle" size={11} />
            {error}
          </div>
        ) : null}
      </div>
      {listsConnections ? null : actions}
    </Row>
  );
}
