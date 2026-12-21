// Under the request while its copy is prepared (the Mac's `ChatCopyLaunchLine`): the command
// running and what it said last, « Annuler ». When it failed: why, « Préparer à nouveau »,
// « Lancer quand même », « Journal » and « Supprimer la copie ».
import { Button } from "../../components/Button";
import { Busy } from "../../components/Layout";
import { t } from "../../i18n";
import type { LaunchedCopy } from "./types";

export interface CopyLaunchActions {
  /** The copy goes, the request comes back to the field. */
  drop: () => void;
  launchAnyway: () => void;
  prepareAgain: () => void;
  openLog: () => void;
}

export function CopyLaunchLine(props: { copy: LaunchedCopy; actions: CopyLaunchActions }) {
  const { copy, actions } = props;
  const log = copy.preparation?.log != null;
  if (copy.failure !== null) {
    return (
      <div className="mi-copy-launch" role="group" aria-label={t("Préparation de la copie")}>
        <p className="mi-copy-launch-failure" role="alert">
          {copy.failure}
        </p>
        <div className="mi-copy-launch-actions">
          <Button
            size="sm"
            disabled={copy.busy}
            title={t("Relancer la préparation de la copie, puis envoyer la demande")}
            onClick={actions.prepareAgain}
          >
            {t("Préparer à nouveau")}
          </Button>
          <Button
            size="sm"
            disabled={copy.busy}
            title={t("Envoyer la demande dans la copie telle qu’elle est")}
            onClick={actions.launchAnyway}
          >
            {t("Lancer quand même")}
          </Button>
          {log ? (
            <Button
              variant="quiet"
              size="sm"
              title={t("Ce que les commandes de préparation ont écrit")}
              onClick={actions.openLog}
            >
              {t("Journal")}
            </Button>
          ) : null}
          <Button
            variant="deny"
            size="sm"
            disabled={copy.busy}
            title={t("Supprimer la copie ; la demande revient dans le champ")}
            onClick={actions.drop}
          >
            {t("Supprimer la copie")}
          </Button>
        </div>
      </div>
    );
  }
  return (
    <div className="mi-copy-launch" role="group" aria-label={t("Préparation de la copie")}>
      <div className="mi-task-line">
        <Busy />
        <span className="mi-task-line-words" role="status">
          {copy.preparation?.sentence || t("Préparation de la copie…")}
        </span>
        {log ? (
          <Button variant="quiet" size="sm" className="mi-task-line-end" onClick={actions.openLog}>
            {t("Journal")}
          </Button>
        ) : null}
        <Button
          size="sm"
          title={t("Arrêter la préparation et supprimer la copie ; la demande revient dans le champ")}
          onClick={actions.drop}
        >
          {t("Annuler")}
        </Button>
      </div>
      {copy.preparation?.lastLine ? <p className="mi-copy-launch-last">{copy.preparation.lastLine}</p> : null}
      <p className="mi-task-note">{t("La demande part dès que la copie est prête.")}</p>
    </div>
  );
}

/** « pré-remplie dans Cursor », « copie en préparation ». */
export function launchedPlaceLabel(launched: { copy: LaunchedCopy | null; editorName: string }): string {
  if (launched.copy === null) return t("pré-remplie dans {0}", launched.editorName);
  return launched.copy.failure === null ? t("copie en préparation") : t("demande pas encore partie");
}
