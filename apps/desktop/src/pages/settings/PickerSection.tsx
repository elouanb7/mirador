// « Choix du projet » (the Mac's `PickerTab`): the steps that find a new task's project, in their
// order, each with what it sends where in the core's words; then « Réponse proposée », with the
// same keys.
import { useEffect, useState } from "react";
import { api } from "../../api";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { Busy, Group, Help, Row, RowText, Section } from "../../components/Layout";
import { Toggle } from "../../components/Toggle";
import { t } from "../../i18n";
import type { ApiKeyKind, AppState, PickerStepView, ReplySuggestionSettingView, SettingsView } from "../../types";
import { pickerStepAnchor } from "../SettingsSearch";
import "../../styles/settings.css";

/** The key a step needs. */
const KEYS: Partial<Record<PickerStepView["kind"], ApiKeyKind>> = { jev: "typesafe", haiku: "anthropic" };

/** null while the core is read; again on each new state (a key saved, a call that failed). */
export function usePickerSteps(state: AppState): PickerStepView[] | null {
  const [steps, setSteps] = useState<PickerStepView[] | null>(null);
  useEffect(() => {
    let alive = true;
    api
      .pickerSteps()
      .then((read) => alive && setSteps(read))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [state]);
  return steps;
}

export function PickerSection(props: {
  steps: PickerStepView[] | null;
  /** Whether a key is saved: a step that needs one offers to go and save it. */
  hasKey: (kind: ApiKeyKind) => boolean;
  change: (edit: Partial<SettingsView>) => void;
  onOpenKey: (kind: ApiKeyKind) => void;
}) {
  const toggle = (kind: PickerStepView["kind"], on: boolean) => {
    if (kind === "jev") props.change({ pickerJev: on });
    else if (kind === "haiku") props.change({ pickerHaiku: on });
    else if (kind === "ollama") props.change({ pickerOllama: on });
  };
  return (
    <Section
      title={t("Choix du projet")}
      trailing={<span className="mi-section-aside">{t("Dans l’ordre, jusqu’à une réponse nette")}</span>}
    >
      <Group>
        {props.steps ? (
          props.steps.map((step, index) => {
            const key = KEYS[step.kind];
            const locked = step.kind === "keywords";
            return (
              <Row key={step.kind} anchor={pickerStepAnchor(step.kind)}>
                <span className="mi-step-number" aria-label={t("Étape {0}", index + 1)}>
                  {index + 1}
                </span>
                <RowText title={step.name} subtitle={step.detail} />
                {!step.available && key && !props.hasKey(key) ? (
                  <KeyButton onClick={() => props.onOpenKey(key)} />
                ) : null}
                <Toggle
                  label={step.name}
                  checked={locked || (step.enabled && step.available)}
                  disabled={locked || !step.available}
                  onChange={(on) => toggle(step.kind, on)}
                />
              </Row>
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
      <Help>
        {t(
          "Chaque étape ne sert que si les précédentes n’ont pas tranché. La demande et la liste des workspaces ne quittent l’ordinateur que vers les services activés ici.",
        )}
      </Help>
    </Section>
  );
}

/**
 * « Réponse proposée » : the core words what leaves the machine, and with which key. Without a
 * key the switch cannot be turned on (it can still be turned off), and « Enregistrer une clé »
 * leads to « Clés API ».
 */
export function ReplySuggestionSection(props: {
  setting: ReplySuggestionSettingView | null;
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
  onOpenKeys: () => void;
}) {
  if (!props.setting) return null;
  const on = props.settings.suggestReplies;
  return (
    <Section title={t("Chat")} trailing={<span className="mi-section-aside">{t("À la fin d’un tour de Claude")}</span>}>
      <Group>
        <Row>
          <RowText title={props.setting.title} subtitle={props.setting.detail} />
          {!props.setting.available ? <KeyButton label={t("Enregistrer une clé")} onClick={props.onOpenKeys} /> : null}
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

/** « Enregistrer la clé » : leads to the key's row in « Clés API ». */
export function KeyButton(props: { label?: string; onClick: () => void }) {
  return (
    <Button size="sm" variant="secondary" onClick={props.onClick}>
      <Icon name="key" size={12} />
      {props.label ?? t("Enregistrer la clé")}
    </Button>
  );
}
