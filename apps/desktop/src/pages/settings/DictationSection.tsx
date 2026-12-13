// « Dictée » (the Mac's `DictationTab`): who turns the voice into text for the chat's microphone,
// then « Relecture par Haiku ». The core says which engines this platform offers (the cloud ones:
// Apple's runs in the Mac app only), what leaves the machine and which key is missing; the keys
// themselves are in « Clés API ». The dictated text goes into the field, never further.
import type { ApiKeyKind, DictationEngine, DictationEngineView, DictationSettingView, SettingsView } from "../../types";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { Busy, Group, Help, Row, RowText, Section } from "../../components/Layout";
import { Toggle } from "../../components/Toggle";
import { cx } from "../../components/cx";
import { t } from "../../i18n";
import { DICTATION_ENGINES_ANCHOR, DICTATION_REVIEW_SUBTITLE, DICTATION_REVIEW_TITLE } from "../SettingsSearch";
import "../../styles/settings.css";

export function DictationSection(props: {
  /** null while the core is read. */
  setting: DictationSettingView | null;
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
  /** « Enregistrer la clé » : « Clés API », on that key's row. */
  onOpenKey: (kind: ApiKeyKind) => void;
}) {
  const { setting, settings } = props;
  const reviewTitle = setting?.reviewTitle ?? t(DICTATION_REVIEW_TITLE);
  const reviewAvailable = setting?.reviewAvailable ?? true;
  const choose = (engine: DictationEngine) => {
    if (engine !== setting?.chosen) props.change({ dictationEngine: engine });
  };

  return (
    <>
      <Section title={t("Dictée")} trailing={<span className="mi-section-aside">{t("Le micro du chat")}</span>}>
        <div
          className="mi-engine-list"
          role="radiogroup"
          aria-label={t("Moteur de dictée")}
          data-settings-anchor={DICTATION_ENGINES_ANCHOR}
        >
          <Group>
            {setting ? (
              setting.engines.map((engine) => {
                const key = engine.key;
                return (
                  <DictationEngineRow
                    key={engine.engine}
                    engine={engine}
                    chosen={engine.engine === setting.chosen}
                    onChoose={() => choose(engine.engine)}
                    onOpenKey={key ? () => props.onOpenKey(key) : null}
                  />
                );
              })
            ) : (
              <Row>
                <div className="mi-group-sub mi-settings-note">
                  <Busy />
                  {t("Lecture des réglages…")}
                </div>
              </Row>
            )}
          </Group>
        </div>
        {setting && setting.chosen === null ? (
          <Help>{t("Aucun moteur choisi : le micro du chat attend un moteur en ligne et sa clé.")}</Help>
        ) : null}
        <Help>
          {t("Le texte dicté s’écrit dans le champ du chat, au curseur ; rien ne part sans ↩.")}{" "}
          {setting?.superwhisperNote ?? ""}
        </Help>
      </Section>
      <Section title={t("Relecture")} trailing={<span className="mi-section-aside">{t("Après chaque dictée")}</span>}>
        <Group>
          <Row>
            <RowText title={reviewTitle} subtitle={setting?.reviewDetail ?? t(DICTATION_REVIEW_SUBTITLE)} />
            {!reviewAvailable ? <KeyButton onClick={() => props.onOpenKey("anthropic")} /> : null}
            <Toggle
              label={reviewTitle}
              checked={settings.dictationReview}
              disabled={!reviewAvailable && !settings.dictationReview}
              onChange={(dictationReview) => props.change({ dictationReview })}
            />
          </Row>
        </Group>
      </Section>
    </>
  );
}

/** « Enregistrer la clé » : leads to the key's row in « Clés API ». */
export function KeyButton(props: { label?: string; onClick: () => void }) {
  return (
    <Button size="sm" variant="secondary" onClick={props.onClick}>
      <Icon name="key" size={12} />
      {props.label ?? t("Enregistrer la clé")}
    </Button>
  );
}

/**
 * An engine: a round mark (one engine at a time), its name and what it sends where, in the core's
 * words; « Enregistrer la clé » when its key is missing. A cloud engine can be chosen before its key
 * is saved: the microphone then says what is missing.
 */
function DictationEngineRow(props: {
  engine: DictationEngineView;
  chosen: boolean;
  onChoose: () => void;
  /** The engine's key, when it needs one. */
  onOpenKey: (() => void) | null;
}) {
  const { engine } = props;
  return (
    <Row align="start">
      <button
        type="button"
        role="radio"
        aria-checked={props.chosen}
        aria-label={engine.name}
        aria-description={engine.detail}
        className="mi-engine"
        onClick={props.onChoose}
      >
        <span className={cx("mi-radio", props.chosen && "is-on")} aria-hidden="true" />
        <span className="mi-group-main">
          <span className="mi-group-title">{engine.name}</span>
          <span className="mi-group-sub">{engine.detail}</span>
        </span>
      </button>
      {!engine.available && props.onOpenKey ? <KeyButton onClick={props.onOpenKey} /> : null}
    </Row>
  );
}
