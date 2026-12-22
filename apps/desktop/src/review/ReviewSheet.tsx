// The task chosen on « À relire »: what was asked, what the agent says it did, the checks with their
// real result, then each file's changes (the Mac's `ReviewSheetBody`). The core reads and words
// everything; this file lays it out.
import { Fragment, useState } from "react";
import { Markdown } from "../chat/markdown";
import { Help } from "../components/Layout";
import { Segmented } from "../components/Segmented";
import { ControlSection, Panel } from "../components/Tower";
import { t, tn } from "../i18n";
import { CheckGlyph, DiffCounts, FieldLabel, FoldingText, FoldLine } from "./parts";
import { ReviewFiles, type FileOpener } from "./ReviewFiles";
import type { ReviewNote } from "./state";
import type { ReviewCheckView, ReviewScope, ReviewSheetView } from "./types";

export function ReviewSheet(props: {
  sheet: ReviewSheetView;
  scope: ReviewScope;
  /** Its changes can be read from git. */
  inCopy: boolean;
  notes: ReviewNote[];
  opener: FileOpener | null;
  onScope: (scope: ReviewScope) => void;
  onNotes: (notes: ReviewNote[]) => void;
}) {
  const { sheet, scope } = props;
  // The copy's whole work first: what would be published.
  const scopes: Array<{ value: ReviewScope; label: string }> = [
    ...(props.inCopy ? [{ value: "copy" as const, label: t("Toute la copie") }] : []),
    { value: "lastRequest", label: t("Dernière demande") },
    ...(sheet.firstRequest !== null ? [{ value: "conversation" as const, label: t("Toute la conversation") }] : []),
  ];
  return (
    <>
      {scopes.length > 1 ? (
        <Segmented
          className="mi-review-scopes"
          label={t("Étendue de la relecture")}
          value={scope}
          options={scopes}
          onChange={props.onScope}
        />
      ) : null}
      {sheet.request !== null ? (
        <ControlSection title={t("Demande")}>
          <Panel>
            <div className="mi-review-block">
              <FoldingText text={sheet.request} lines={6} />
            </div>
            {sheet.firstRequest !== null ? (
              <div className="mi-review-block">
                <FieldLabel>{t("Au départ de la conversation")}</FieldLabel>
                <FoldingText text={sheet.firstRequest} lines={3} quiet />
              </div>
            ) : null}
          </Panel>
        </ControlSection>
      ) : null}
      {sheet.report !== null ? (
        <ControlSection title={t("Compte rendu")}>
          <Report sheet={sheet} report={sheet.report} />
        </ControlSection>
      ) : null}
      <Checks checks={sheet.checks} older={sheet.olderChecks} />
      <ControlSection
        title={sheet.filesLabel}
        trailing={
          sheet.added > 0 || sheet.removed > 0 ? <DiffCounts added={sheet.added} removed={sheet.removed} /> : null
        }
      >
        {sheet.files.length > 0 ? (
          <ReviewFiles
            files={sheet.files}
            isFromGit={scope === "copy"}
            notes={props.notes}
            opener={props.opener}
            onNotes={props.onNotes}
          />
        ) : null}
      </ControlSection>
      {sheet.notes.map((note) => (
        <Help key={note}>{note}</Help>
      ))}
    </>
  );
}

/** What the agent says it did and what is left: its closing lines when it wrote them, with its whole
 * message a click away; else that message. */
function Report(props: { sheet: ReviewSheetView; report: string }) {
  const { sheet, report } = props;
  const [showsAll, setShowsAll] = useState(false);
  const lines = [
    { label: t("Fait"), text: sheet.done },
    { label: t("À valider"), text: sheet.toCheck },
    { label: t("Suite"), text: sheet.next },
  ].filter((line): line is { label: string; text: string } => line.text !== null);
  return (
    <Panel>
      {lines.map((line) => (
        <div key={line.label} className="mi-review-closing">
          <FieldLabel>{line.label}</FieldLabel>
          <Markdown text={line.text} />
        </div>
      ))}
      {lines.length > 0 ? (
        <FoldLine title={t("Message complet")} open={showsAll} onToggle={() => setShowsAll(!showsAll)} />
      ) : null}
      {lines.length === 0 || showsAll ? (
        <div className="mi-review-block">
          <Markdown text={report} />
        </div>
      ) : null}
    </Panel>
  );
}

function Checks(props: { checks: ReviewCheckView[]; older: ReviewCheckView[] }) {
  const { checks, older } = props;
  const [showsOlder, setShowsOlder] = useState(false);
  const rows = (list: ReviewCheckView[]) => list.map((check, index) => <CheckRow key={index} check={check} />);
  return (
    <ControlSection title={t("Vérifications")} count={checks.length > 0 ? checks.length : null}>
      <Panel>
        {checks.length === 0 ? (
          <div className="mi-review-block mi-muted">
            {t("Aucun test, compilation ou analyse du code dans la conversation.")}
          </div>
        ) : null}
        {rows(checks)}
        {older.length > 0 ? (
          <FoldLine
            title={tn(
              older.length,
              "{0} vérification plus ancienne, refaite depuis",
              "{0} vérifications plus anciennes, refaites depuis",
            )}
            open={showsOlder}
            onToggle={() => setShowsOlder(!showsOlder)}
          />
        ) : null}
        {showsOlder ? rows(older) : null}
      </Panel>
    </ControlSection>
  );
}

function CheckRow(props: { check: ReviewCheckView }) {
  const { check } = props;
  // « Tests · web · 17:52 ».
  const context = [check.kindLabel, check.folder, check.time].filter(Boolean);
  return (
    <div className="mi-review-check">
      <CheckGlyph result={check.result} />
      <div className="mi-review-check-main">
        <div className="mi-review-command">{check.command}</div>
        {check.proof !== null ? <div className="mi-review-command is-proof">{check.proof}</div> : null}
        {check.notes.length > 0 ? <div className="mi-review-check-notes">{check.notes.join(" · ")}</div> : null}
      </div>
      <div className="mi-review-check-side">
        <div className={check.result === "failed" ? "is-failed" : undefined}>{check.resultLabel}</div>
        <div className="mi-review-check-context">
          {context.map((part, index) => (
            <Fragment key={index}>
              {index > 0 ? " · " : null}
              <span>{part}</span>
            </Fragment>
          ))}
        </div>
      </div>
    </div>
  );
}
