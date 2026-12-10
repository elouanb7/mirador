// « Règles dans CLAUDE.md » (the Mac's `StatusRuleViews.swift`): the rules Mirador offers to add
// to `~/.claude/CLAUDE.md`. « Suivi des tâches dans STATUS.md » has Claude keep a STATUS.md
// (« État du projet ») and its « En cours » sections (the gauges); « Lignes de fin des réponses »,
// an option, has it end its replies with « Fait — À valider — Suite » (the summary under a
// session, « Réponse proposée »). The core reads the file and words each rule's state; nothing is
// written without a click. Réglages › Intégrations shows them in full (each button asks first),
// the first launch as one step.
import { useState } from "react";
import type { ClaudeRule, ClaudeRuleView, SessionState, StatusRuleView } from "../../types";
import { Button } from "../../components/Button";
import { Check } from "../../components/Check";
import { cx } from "../../components/cx";
import type { Confirmation } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { Group, Help, Row, RowText, Section } from "../../components/Layout";
import { StateGlyph } from "../../components/StatusBadge";
import { t } from "../../i18n";
import { CLOSING_LINES_TITLE, CLAUDE_RULES_TITLE, STATUS_RULE_TITLE } from "../SettingsSearch";
import "../../styles/settings.css";

/** The shape of the state, as the row of Claude Code: done, to update, or not there yet. */
function glyphState(rule: ClaudeRuleView): SessionState {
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
function installConfirmation(kind: ClaudeRule, rule: ClaudeRuleView, path: string, run: () => void): Confirmation {
  const isUpdate = rule.state === "outdated";
  if (kind === "closingLines") {
    return {
      title: isUpdate ? t("Mettre à jour les lignes de fin ?") : t("Ajouter les lignes de fin ?"),
      message: isUpdate
        ? t(
            "Mirador copie {0} en CLAUDE.md.bak.<date>, puis y remplace son bloc des lignes de fin par le texte affiché. Le reste du fichier ne change pas.",
            path,
          )
        : t(
            "Mirador copie {0} en CLAUDE.md.bak.<date>, puis ajoute à la fin le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code finiront leurs réponses par « Fait — À valider — Suite ».",
            path,
          ),
      action: isUpdate ? t("Mettre à jour") : t("Ajouter"),
      destructive: false,
      run,
    };
  }
  return {
    title: isUpdate ? t("Mettre à jour la règle de STATUS.md ?") : t("Ajouter la règle de STATUS.md ?"),
    message: isUpdate
      ? t(
          "Mirador copie {0} en CLAUDE.md.bak.<date>, puis y remplace son bloc par le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code tiendront STATUS.md et sa section « En cours ».",
          path,
        )
      : t(
          "Mirador copie {0} en CLAUDE.md.bak.<date>, puis ajoute à la fin le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code tiendront STATUS.md et sa section « En cours ».",
          path,
        ),
    action: isUpdate ? t("Mettre à jour") : t("Ajouter"),
    destructive: false,
    run,
  };
}

function removeConfirmation(kind: ClaudeRule, path: string, run: () => void): Confirmation {
  return kind === "closingLines"
    ? {
        title: t("Retirer les lignes de fin ?"),
        message: t(
          "Mirador copie {0} en CLAUDE.md.bak.<date>, puis en retire son bloc des lignes de fin, et rien d’autre. Claude ne finira plus ses réponses par ces lignes à la demande de Mirador.",
          path,
        ),
        action: t("Retirer"),
        destructive: true,
        run,
      }
    : {
        title: t("Retirer la règle de STATUS.md ?"),
        message: t(
          "Mirador copie {0} en CLAUDE.md.bak.<date>, puis en retire son bloc, et rien d’autre. Claude ne tiendra plus STATUS.md à la demande de Mirador.",
          path,
        ),
        action: t("Retirer"),
        destructive: true,
        run,
      };
}

/** The state's shape and words: « Déjà en place », « Règle personnelle détectée »… */
function StatusRuleStateLine(props: { rule: ClaudeRuleView }) {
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

/** A rule: its name, state, the file (first rule only), its text folded; the buttons on the right. */
function RuleRow(props: {
  kind: ClaudeRule;
  title: string;
  rule: ClaudeRuleView;
  path: string;
  onConfirm: (confirmation: Confirmation) => void;
  onInstall: (rules: ClaudeRule[]) => void;
  onRemove: (rules: ClaudeRule[]) => void;
}) {
  const { kind, rule, path } = props;
  return (
    <Row align="start">
      <div className="mi-group-main">
        <div className="mi-group-title">{props.title}</div>
        <StatusRuleStateLine rule={rule} />
        {kind === "statusFile" ? <div className="mi-mono-inline mi-muted mi-ellipsis">{path}</div> : null}
        <StatusRuleText text={rule.ruleText} />
      </div>
      <span className="mi-row mi-row--nowrap">
        {rule.canRemove ? (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => props.onConfirm(removeConfirmation(kind, path, () => props.onRemove([kind])))}
          >
            {t("Retirer")}
          </Button>
        ) : null}
        {rule.installLabel ? (
          <Button
            size="sm"
            variant="ink"
            onClick={() => props.onConfirm(installConfirmation(kind, rule, path, () => props.onInstall([kind])))}
          >
            {rule.installLabel}
          </Button>
        ) : null}
      </span>
    </Row>
  );
}

/** Réglages › Intégrations › « Règles dans CLAUDE.md » : each rule, its buttons (each one asks first). */
export function StatusRuleSection(props: {
  rule: StatusRuleView | null;
  error: string | null;
  onConfirm: (confirmation: Confirmation) => void;
  onInstall: (rules: ClaudeRule[]) => void;
  onRemove: (rules: ClaudeRule[]) => void;
}) {
  const { rule } = props;
  return (
    <Section title={t(CLAUDE_RULES_TITLE)}>
      <Group>
        {rule ? (
          <>
            <RuleRow
              kind="statusFile"
              title={t(STATUS_RULE_TITLE)}
              rule={rule}
              path={rule.path}
              onConfirm={props.onConfirm}
              onInstall={props.onInstall}
              onRemove={props.onRemove}
            />
            <RuleRow
              kind="closingLines"
              title={t(CLOSING_LINES_TITLE)}
              rule={rule.closingLines}
              path={rule.path}
              onConfirm={props.onConfirm}
              onInstall={props.onInstall}
              onRemove={props.onRemove}
            />
          </>
        ) : (
          <Row>
            <RowText
              title={t(STATUS_RULE_TITLE)}
              subtitle={t("Mirador ne peut pas lire ~/.claude/CLAUDE.md pour l’instant.")}
            />
          </Row>
        )}
      </Group>
      {props.error ? (
        <div className="mi-group-sub mi-error">
          <Icon name="triangle" size={11} />
          {props.error}
        </div>
      ) : null}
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

/** The rules the first launch's click writes: the STATUS.md rule when it is to write, the closing lines when ticked. */
export function setupRules(rule: StatusRuleView, withClosingLines: boolean): ClaudeRule[] {
  const rules: ClaudeRule[] = [];
  if (rule.installLabel) rules.push("statusFile");
  if (withClosingLines && rule.closingLines.installLabel) rules.push("closingLines");
  return rules;
}

/**
 * The first launch's step: what the rule does, its state, « Ajouter à CLAUDE.md » (written on that
 * click, a dated copy first), the closing lines as a box ticked by default, the text that click
 * writes, folded.
 */
export function StatusRuleSetupStep(props: {
  rule: StatusRuleView;
  error: string | null;
  onInstall: (rules: ClaudeRule[]) => void;
}) {
  const { rule } = props;
  const [withClosingLines, setWithClosingLines] = useState(true);
  const rules = setupRules(rule, withClosingLines);
  const installLabel = rules.length > 0 ? (rule.installLabel ?? rule.closingLines.installLabel) : null;
  const blocks = rules.map((kind) => (kind === "statusFile" ? rule.ruleText : rule.closingLines.ruleText));
  return (
    <div className="mi-status-rule-step">
      <div className="mi-status-rule-step-head">
        <span className="mi-status-rule-step-title">{t(STATUS_RULE_TITLE)}</span>
        {installLabel ? (
          <Button size="sm" variant="secondary" onClick={() => props.onInstall(rules)}>
            {installLabel}
          </Button>
        ) : null}
      </div>
      <p className="mi-status-rule-step-text">
        {t(
          "Une règle dans ~/.claude/CLAUDE.md fait tenir à Claude le STATUS.md de chaque repo et les étapes de la tâche en cours : l’état du projet et les jauges de Mirador en viennent.",
        )}
      </p>
      <StatusRuleStateLine rule={rule} />
      {rule.closingLines.installLabel ? (
        <div className="mi-status-rule-option">
          <Check
            checked={withClosingLines}
            label={t("Aussi les lignes de fin des réponses")}
            onChange={setWithClosingLines}
          />
          <div>
            <div className="mi-status-rule-option-title">{t("Aussi les lignes de fin des réponses")}</div>
            <div className="mi-status-rule-step-text">
              {t(
                "Claude finit ses réponses par « Fait — À valider — Suite » : le résumé sous la session et « Réponse proposée » en viennent. Retirables dans Réglages › Intégrations.",
              )}
            </div>
          </div>
        </div>
      ) : null}
      {props.error ? (
        <div className="mi-group-sub mi-error">
          <Icon name="triangle" size={11} />
          {props.error}
        </div>
      ) : null}
      <StatusRuleText text={blocks.length > 0 ? blocks.join("\n\n") : rule.ruleText} />
      {installLabel ? <p className="mi-status-rule-step-note">{rule.backupNote}</p> : null}
    </div>
  );
}
