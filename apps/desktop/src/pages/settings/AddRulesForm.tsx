// « Ajouter des règles » (the Mac's `AddRulesForm`): for which projects, then one rule per line (or
// a list pasted from a `settings.json`). Under the field, each rule as it will be written, the
// ones already there and the ones Claude Code would ignore, read by the core as the user types;
// « Ajouter 3 règles » writes the new ones at once. The lines to correct stay in the field.
import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../../api";
import type { RuleDraftLine, RuleDraftView, RuleTargetView } from "../../types";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { Select } from "../../components/Select";
import { cx } from "../../components/cx";
import { t, tk, tn } from "../../i18n";
import "../../styles/settings.css";

/** Not translated: what is typed as is. */
const EXAMPLE = "pnpm *\nBash(git commit *)\nWebFetch(domain:docs.rs)";

export function AddRulesForm(props: {
  /** Something was written: « 3 règles ajoutées · Portail client », and whether the form is done. */
  onAdded: (message: string, done: boolean) => void;
  onCancel: () => void;
}) {
  const [targets, setTargets] = useState<RuleTargetView[]>([]);
  const [file, setFile] = useState<string | null>(null);
  const [text, setText] = useState("");
  /** With what it was read from: « Ajouter » only writes what is shown. */
  const [read, setRead] = useState<{ file: string; text: string; draft: RuleDraftView } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [showsAll, setShowsAll] = useState(false);
  const field = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    field.current?.focus({ preventScroll: true });
    api
      .allowRuleTargets()
      .then((list) => {
        setTargets(list);
        setFile((current) => current ?? list[0]?.file ?? null);
      })
      .catch((failure) => setError(errorText(failure)));
  }, []);

  // Read again a moment after the last key; a newer text drops the older reading.
  useEffect(() => {
    if (file === null || text === "") {
      setRead(null);
      return undefined;
    }
    let current = true;
    const timer = window.setTimeout(() => {
      api
        .draftAllowRules(file, text)
        .then((draft) => {
          if (!current) return;
          setRead({ file, text, draft });
          setError(null);
        })
        .catch((failure) => {
          if (!current) return;
          setRead(null);
          setError(errorText(failure));
        });
    }, 150);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [file, text]);

  const draft = read?.draft ?? null;
  const target = targets.find((candidate) => candidate.file === file);

  const add = () => {
    if (!read || read.draft.newCount === 0 || busy) return;
    if (read.file !== file || read.text !== text) return;
    setBusy(true);
    api
      .addAllowRules(read.file, read.text)
      .then((added) => {
        setError(null);
        setShowsAll(false);
        setText(added.left);
        if (added.message !== null) props.onAdded(added.message, added.left === "");
      })
      .catch((failure) => setError(errorText(failure)))
      .finally(() => setBusy(false));
  };

  const visible = draft ? (showsAll ? draft.rules : draft.rules.slice(0, draft.shown)) : [];
  const rest = draft ? draft.rules.length - visible.length : 0;

  return (
    <div className="mi-group mi-rules-form">
      <div className="mi-rules-form-head">
        <div className="mi-group-main">
          <div className="mi-group-title">{t("Ajouter des règles")}</div>
          <div className="mi-group-sub">
            {t(
              "Une par ligne : une commande, ou une règle de Claude Code. Une liste copiée d’un settings.json marche aussi.",
            )}
          </div>
        </div>
        {file !== null ? (
          <Select
            label={t("Pour quels projets")}
            value={file}
            options={targets.map((candidate) => ({ value: candidate.file, label: candidate.title }))}
            disabled={busy}
            onChange={setFile}
          />
        ) : null}
      </div>
      <textarea
        ref={field}
        className="mi-rules-field"
        rows={6}
        value={text}
        placeholder={EXAMPLE}
        aria-label={t("Règles à ajouter, une par ligne")}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        readOnly={busy}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Escape" || event.nativeEvent.isComposing || busy) return;
          event.stopPropagation();
          props.onCancel();
        }}
      />
      {visible.length > 0 ? (
        <ul className="mi-rules-draft">
          {visible.map((line, index) => (
            <DraftLine key={`${index}:${line.rule}`} line={line} />
          ))}
        </ul>
      ) : null}
      {rest > 0 ? (
        <div>
          <Button size="sm" variant="quiet" onClick={() => setShowsAll(true)}>
            {tn(rest, "Afficher la dernière règle", "Afficher les {0} autres règles")}
          </Button>
        </div>
      ) : null}
      {draft?.note ? <div className="mi-group-sub">{draft.note}</div> : null}
      {error ? (
        <div className="mi-group-sub mi-error" role="alert">
          <Icon name="triangle" size={11} />
          {error}
        </div>
      ) : null}
      <div className="mi-rules-form-foot">
        <div className="mi-group-sub" title={target?.fileLabel}>
          {target ? t("Dans {0}, copié d’abord en .bak.", target.fileLabel) : null}
        </div>
        <Button size="sm" variant="quiet" disabled={busy} onClick={props.onCancel}>
          {t("Annuler")}
        </Button>
        <Button size="sm" variant="accent" disabled={busy || !draft || draft.newCount === 0} onClick={add}>
          {draft?.addLabel ?? t("Ajouter")}
        </Button>
      </div>
    </div>
  );
}

const STATES = {
  new: { icon: "plus", label: tk("Nouvelle") },
  present: { icon: "check", label: tk("Déjà autorisée") },
  invalid: { icon: "triangle", label: tk("À corriger") },
} as const;

function DraftLine(props: { line: RuleDraftLine }) {
  const { rule, state, note } = props.line;
  const { icon, label } = STATES[state];
  return (
    <li className={cx("mi-rules-draft-line", `is-${state}`)}>
      <span role="img" aria-label={t(label)} title={t(label)}>
        <Icon name={icon} size={12} w={1.8} />
      </span>
      <code className="mi-mono-inline mi-ellipsis" title={rule}>
        {rule}
      </code>
      {note ? <span className="mi-rules-draft-note">{note}</span> : null}
    </li>
  );
}
