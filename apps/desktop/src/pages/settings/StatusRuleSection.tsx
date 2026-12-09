// « Suivi des tâches dans STATUS.md » (the Mac's `StatusRuleViews.swift`): the rule Mirador offers
// to add to `~/.claude/CLAUDE.md` so Claude keeps a STATUS.md (« État du projet ») and its
// « En cours » sections (the gauges). The core reads the file and words its state
// (`StatusRuleView`); nothing is written without a click. Réglages › Intégrations shows it in
// full (each button asks first), the first launch as one step.
import { useState } from "react";
import type { SessionState, StatusRuleView } from "../../types";
import { Button } from "../../components/Button";
import { cx } from "../../components/cx";
import type { Confirmation } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { Group, Help, Row, RowText, Section } from "../../components/Layout";
import { StateGlyph } from "../../components/StatusBadge";
import { t } from "../../i18n";
import { STATUS_RULE_TITLE } from "../SettingsSearch";
import "../../styles/settings.css";

const statusRuleRow = () => t("Règle dans CLAUDE.md");

/** The shape of the state, as the row of Claude Code: done, to update, or not there yet. */
function glyphState(rule: StatusRuleView): SessionState {
  switch (rule.state) {
    case "upToDate":
    case "personal":
      return "review";
    case "outdated":
    case "unreadable":
      return "error";
    default:
      return "idle";
  }
}

/** « Ajouter la règle de STATUS.md ? » : what the click will write, before it is written. */
export function installConfirmation(rule: StatusRuleView, run: () => void): Confirmation {
  const isUpdate = rule.state === "outdated";
  return {
    title: isUpdate ? t("Mettre à jour la règle de STATUS.md ?") : t("Ajouter la règle de STATUS.md ?"),
    message: isUpdate
      ? t(
          "Mirador copie {0} en CLAUDE.md.bak.<date>, puis y remplace son bloc par le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code tiendront STATUS.md et sa section « En cours ».",
          rule.path,
        )
      : t(
          "Mirador copie {0} en CLAUDE.md.bak.<date>, puis ajoute à la fin le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code tiendront STATUS.md et sa section « En cours ».",
          rule.path,
        ),
    action: isUpdate ? t("Mettre à jour") : t("Ajouter"),
    destructive: false,
    run,
  };
}

function removeConfirmation(rule: StatusRuleView, run: () => void): Confirmation {
  return {
    title: t("Retirer la règle de STATUS.md ?"),
    message: t(
      "Mirador copie {0} en CLAUDE.md.bak.<date>, puis en retire son bloc, et rien d’autre. Claude ne tiendra plus STATUS.md à la demande de Mirador.",
      rule.path,
    ),
    action: t("Retirer"),
    destructive: true,
    run,
  };
}

/** The state's shape and words: « Déjà en place », « Règle personnelle détectée »… */
function StatusRuleStateLine(props: { rule: StatusRuleView }) {
  return (
    <div className="mi-status-rule-state">
      <StateGlyph state={glyphState(props.rule)} />
      <span>
        <span className="mi-status-rule-state-label">{props.rule.stateLabel}</span> {props.rule.detail}
      </span>
    </div>
  );
}

/** « Texte ajouté à CLAUDE.md », folded: the exact block, markers included, on `sunken`. */
function StatusRuleText(props: { text: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="mi-status-rule-text">
      <button
        type="button"
        className={cx("mi-status-rule-toggle", open && "is-open")}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <Icon name="chevron" size={10} w={2} className="mi-status-rule-chevron" />
        {t("Texte ajouté à CLAUDE.md")}
      </button>
      {open ? <pre className="mi-status-rule-block">{props.text}</pre> : null}
    </div>
  );
}

/** Réglages › Intégrations: the state, the file, the buttons (each one asks first), the text. */
export function StatusRuleSection(props: {
  rule: StatusRuleView | null;
  error: string | null;
  onConfirm: (confirmation: Confirmation) => void;
  onInstall: () => void;
  onRemove: () => void;
}) {
  const { rule } = props;
  return (
    <Section title={t(STATUS_RULE_TITLE)}>
      <Group>
        {rule ? (
          <>
            <Row align="start">
              <div className="mi-group-main">
                <div className="mi-group-title">{statusRuleRow()}</div>
                <StatusRuleStateLine rule={rule} />
                {props.error ? (
                  <div className="mi-group-sub mi-error">
                    <Icon name="triangle" size={11} />
                    {props.error}
                  </div>
                ) : null}
                <div className="mi-mono-inline mi-muted mi-ellipsis">{rule.path}</div>
              </div>
              <span className="mi-row mi-row--nowrap">
                {rule.canRemove ? (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => props.onConfirm(removeConfirmation(rule, props.onRemove))}
                  >
                    {t("Retirer")}
                  </Button>
                ) : null}
                {rule.installLabel ? (
                  <Button
                    size="sm"
                    variant="ink"
                    onClick={() => props.onConfirm(installConfirmation(rule, props.onInstall))}
                  >
                    {rule.installLabel}
                  </Button>
                ) : null}
              </span>
            </Row>
            <Row>
              <StatusRuleText text={rule.ruleText} />
            </Row>
          </>
        ) : (
          <Row>
            <RowText
              title={statusRuleRow()}
              subtitle={t("Mirador ne peut pas lire ~/.claude/CLAUDE.md pour l’instant.")}
            />
          </Row>
        )}
      </Group>
      <Help>
        {rule?.backupNote ??
          t("Mirador ne modifie CLAUDE.md qu’après un clic, et le copie d’abord en CLAUDE.md.bak.<date>.")}
        {/* « Pas encore ajoutée » already says it on the state line. */}
        {rule?.state !== "missing"
          ? " " +
            t(
              "Sans cette règle, Claude ne tient pas STATUS.md : pas d’état du projet sur la page d’un workspace, ni de jauge des tâches en cours.",
            )
          : null}
      </Help>
    </Section>
  );
}

/**
 * The first launch's step: what the rule does, its state, « Ajouter à CLAUDE.md » (written on that
 * click, a dated copy first), the text folded.
 */
export function StatusRuleSetupStep(props: { rule: StatusRuleView; error: string | null; onInstall: () => void }) {
  const { rule } = props;
  return (
    <div className="mi-status-rule-step">
      <div className="mi-status-rule-step-head">
        <span className="mi-status-rule-step-title">{t(STATUS_RULE_TITLE)}</span>
        {rule.installLabel ? (
          <Button size="sm" variant="secondary" onClick={props.onInstall}>
            {rule.installLabel}
          </Button>
        ) : null}
      </div>
      <p className="mi-status-rule-step-text">
        {t(
          "Une règle dans ~/.claude/CLAUDE.md fait tenir à Claude le STATUS.md de chaque repo et les étapes de la tâche en cours : l’état du projet et les jauges de Mirador en viennent.",
        )}
      </p>
      <StatusRuleStateLine rule={rule} />
      {props.error ? (
        <div className="mi-group-sub mi-error">
          <Icon name="triangle" size={11} />
          {props.error}
        </div>
      ) : null}
      <StatusRuleText text={rule.ruleText} />
      {rule.installLabel ? <p className="mi-status-rule-step-note">{rule.backupNote}</p> : null}
    </div>
  );
}
