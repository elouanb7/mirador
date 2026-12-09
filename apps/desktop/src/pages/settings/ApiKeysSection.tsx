// « Clés API » (the Mac's `ApiKeysTab`): one row per key the core offers on this platform
// (Anthropic for Claude Haiku, TypeSafe for Jev, ElevenLabs and Wispr Flow for the dictation), in
// its words. The core checks a key with its service before it saves it in the system's keychain;
// it is never shown again, never written to a file: a saved key can only be removed (then a new
// one pasted).
import { useState } from "react";
import { api, errorText } from "../../api";
import type { ApiKeyView } from "../../types";
import { Button } from "../../components/Button";
import type { Confirmation } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { Busy, Group, Help, Row, Section } from "../../components/Layout";
import { StateGlyph } from "../../components/StatusBadge";
import { cx } from "../../components/cx";
import { t } from "../../i18n";
import { apiKeyAnchor } from "../SettingsSearch";
import "../../styles/settings.css";

export function ApiKeysSection(props: {
  /** null while the core is read. */
  keys: ApiKeyView[] | null;
  onConfirm: (confirmation: Confirmation) => void;
  /** After a save, a removal or a new try: reads the keys again. */
  onChanged: () => void;
}) {
  return (
    <Section title={t("Clés API")}>
      <Group>
        {props.keys ? (
          props.keys.map((view) => (
            <ApiKeyRow key={view.kind} view={view} onConfirm={props.onConfirm} onChanged={props.onChanged} />
          ))
        ) : (
          <Row>
            <div className="mi-group-sub mi-settings-note">
              <Busy />
              {t("Lecture du trousseau…")}
            </div>
          </Row>
        )}
      </Group>
      <Help>
        {t(
          "Les clés restent dans le trousseau du système, jamais dans un fichier. Chacune est vérifiée auprès de son service avant d’être enregistrée.",
        )}
      </Help>
    </Section>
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
 * A key: name and purpose, its state, then the field to paste one (« Enregistrer ») or « Retirer »
 * once saved. « Créer une clé » (« Demander l’accès » for Wispr Flow) opens the page of the service
 * that gives it. A key the system keeps locked gets « Réessayer » rather than a new field.
 */
function ApiKeyRow(props: {
  view: ApiKeyView;
  onConfirm: (confirmation: Confirmation) => void;
  onChanged: () => void;
}) {
  const { view } = props;
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const candidate = text.trim();

  // The core checks the key with its service (network) before saving it. The field is emptied
  // once the key is saved; on failure it keeps the key so a typo can be fixed.
  const save = () => {
    if (candidate === "" || busy) return;
    setBusy(true);
    setError(null);
    api
      .saveApiKey(view.kind, candidate)
      .then(() => setText(""))
      .catch((failure) => setError(errorText(failure)))
      .finally(() => {
        setBusy(false);
        props.onChanged();
      });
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
        props.onChanged();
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
        props.onChanged();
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

  let trailing = null;
  if (view.locked) {
    // The key is there: asking the system again beats typing it again.
    trailing = (
      <Button size="sm" variant="secondary" disabled={busy} onClick={retry}>
        {busy ? <Busy /> : null}
        {t("Réessayer")}
      </Button>
    );
  } else if (view.saved) {
    trailing = (
      <Button size="sm" variant="secondary" disabled={busy} onClick={confirmRemoval}>
        {t("Retirer")}
      </Button>
    );
  } else if (view.whereToGet) {
    const page = view.whereToGet;
    trailing = (
      <Button
        size="sm"
        variant="quiet"
        title={hostOf(page)}
        onClick={() => void api.openLink(page).catch((failure) => setError(errorText(failure)))}
      >
        {view.getKeyLabel}
        <Icon name="out" size={10} w={1.8} />
      </Button>
    );
  }

  return (
    <Row align="start" anchor={apiKeyAnchor(view.kind)}>
      <div className="mi-group-main mi-key">
        <div>
          <div className="mi-group-title">{view.name}</div>
          <div className="mi-group-sub">{view.purpose}</div>
        </div>
        <div className={cx("mi-key-status", view.saved && "is-saved")}>
          <StateGlyph state={view.saved ? "review" : view.locked ? "error" : "idle"} />
          <span>{view.status}</span>
        </div>
        {!view.saved && !view.locked ? (
          <div className="mi-key-entry">
            <input
              className="mi-field mi-key-field"
              type="password"
              value={text}
              placeholder={t("Saisir la clé {0}", view.name)}
              aria-label={t("Clé {0}", view.name)}
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="off"
              spellCheck={false}
              disabled={busy}
              onChange={(event) => setText(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") save();
              }}
            />
            <Button size="sm" variant="secondary" disabled={candidate === "" || busy} onClick={save}>
              {busy ? <Busy /> : null}
              {busy ? t("Vérification…") : t("Enregistrer")}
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
      {trailing ? <span className="mi-row mi-row--nowrap">{trailing}</span> : null}
    </Row>
  );
}
