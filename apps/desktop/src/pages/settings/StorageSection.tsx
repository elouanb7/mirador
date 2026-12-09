// « Stockage » (the Mac's `StorageTab`): what Mirador keeps on the disk, then the conversations of
// Claude Code it reads; each place with its size, what it holds and what empties it, in the core's
// words (`StorageReport`). The history goes by its period, chosen here; « Vider » empties the
// pasted images and the app's cache, after a confirmation; Claude Code's conversations are Claude
// Code's: Mirador never writes its settings. Measured when the tab shows, again after a change.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorText } from "../../api";
import type { SettingsView, StorageItemView, StorageKind, StorageReport } from "../../types";
import { Button } from "../../components/Button";
import type { Confirmation } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { Busy, Group, Help, Row, Section } from "../../components/Layout";
import { Select } from "../../components/Select";
import { t, tn } from "../../i18n";
import { storageAnchor } from "../SettingsSearch";
import "../../styles/settings.css";

/** The history's periods, in days (the core takes 1 to 365). */
const HISTORY_PERIODS = [7, 30, 90, 365];

/** « 7 jours », « 1 an ». */
function periodLabel(days: number): string {
  return days === 365 ? t("1 an") : tn(days, "{0} jour", "{0} jours");
}

/** The periods offered, with the one saved when it is another (set before these choices). */
function periods(saved: number): number[] {
  return HISTORY_PERIODS.includes(saved) ? HISTORY_PERIODS : [...HISTORY_PERIODS, saved].sort((a, b) => a - b);
}

function clearConfirmation(item: StorageItemView, run: () => void): Confirmation {
  const cache = item.kind === "cache";
  return {
    title: cache ? t("Vider le cache de l’app ?") : t("Vider les images du chat ?"),
    message: cache
      ? t(
          "Les pages et images déjà affichées ({0}) sont effacées ; le cache se reconstruit au fil de l’usage. Les réglages et l’historique de Mirador restent.",
          item.size,
        )
      : t(
          "Mirador efface les copies qu’il garde pour afficher les images dans le chat ({0}). Les conversations de Claude Code gardent leurs images.",
          item.size,
        ),
    action: t("Vider"),
    destructive: true,
    run,
  };
}

// MARK: - The cache

/** How long the web view is given to empty its data before the cache is measured again. */
const CACHE_SETTLE_MS = 1500;
/** When the interface's own storage is put back, after the web view has emptied it. */
const RESTORE_AFTER_MS = [250, 1000, 2500, 5000];

/** What the interface keeps in the web view (the tab open, the panels, the pages): local and session storage. */
function storedEntries(): Array<{ store: Storage; key: string; value: string }> {
  const entries: Array<{ store: Storage; key: string; value: string }> = [];
  for (const store of [window.localStorage, window.sessionStorage]) {
    for (let index = 0; index < store.length; index += 1) {
      const key = store.key(index);
      const value = key === null ? null : store.getItem(key);
      if (key !== null && value !== null) entries.push({ store, key, value });
    }
  }
  return entries;
}

/**
 * « Vider » on the cache: the web view empties all its data on its own time, after the command
 * returns, the interface's storage with it; what was there comes back (unless set again since),
 * then the folder has had time to empty before it is measured.
 */
async function clearCache(): Promise<void> {
  const kept = storedEntries();
  await api.clearWebviewCache();
  for (const delay of RESTORE_AFTER_MS) {
    window.setTimeout(() => {
      for (const { store, key, value } of kept) {
        if (store.getItem(key) === null) store.setItem(key, value);
      }
    }, delay);
  }
  await new Promise((resolve) => window.setTimeout(resolve, CACHE_SETTLE_MS));
}

// MARK: - Section

export function StorageSection(props: {
  settings: SettingsView;
  /** The interface's language: the core words the rows again in a new one. */
  language: string;
  change: (edit: Partial<SettingsView>) => void;
  onConfirm: (confirmation: Confirmation) => void;
}) {
  /** null until first measured. */
  const [report, setReport] = useState<StorageReport | null>(null);
  /** A measure is running: the last sizes stay shown. */
  const [measuring, setMeasuring] = useState(false);
  const [clearing, setClearing] = useState<StorageKind | null>(null);
  /** Why the last measure failed; gone with the next one that does not. */
  const [measureError, setMeasureError] = useState<string | null>(null);
  /** Why the last « Vider » failed; kept until the next one. */
  const [clearError, setClearError] = useState<string | null>(null);
  /** Only the last measure asked for is shown. */
  const serial = useRef(0);

  const measure = useCallback(() => {
    const current = (serial.current += 1);
    setMeasuring(true);
    api
      .storageReport()
      .then((next) => {
        if (current !== serial.current) return;
        setReport(next);
        setMeasureError(null);
      })
      .catch((failure) => {
        if (current === serial.current) setMeasureError(errorText(failure));
      })
      .finally(() => {
        if (current === serial.current) setMeasuring(false);
      });
  }, []);
  // When the tab shows, and when the history's period or the language changes the rows' words.
  const historyDays = props.settings.historyDays;
  useEffect(measure, [measure, historyDays, props.language]);

  const clear = (item: StorageItemView) => {
    props.onConfirm(
      clearConfirmation(item, () => {
        setClearError(null);
        setClearing(item.kind);
        (item.kind === "cache" ? clearCache() : api.clearChatImages())
          .catch((failure) => setClearError(errorText(failure)))
          .finally(() => {
            setClearing(null);
            measure();
          });
      }),
    );
  };

  /** The history's period, or « Vider »; nothing for Claude Code's conversations. */
  const control = (item: StorageItemView): ReactNode => {
    if (item.kind === "history") {
      return (
        <Select
          label={t("Durée de l’historique")}
          value={String(historyDays)}
          options={periods(historyDays).map((days) => ({ value: String(days), label: periodLabel(days) }))}
          onChange={(value) => props.change({ historyDays: Number(value) })}
        />
      );
    }
    if (!item.canClear) return null;
    const empty = item.bytes === 0;
    return (
      <Button
        size="sm"
        variant="secondary"
        disabled={empty || clearing !== null}
        title={empty ? t("Rien à vider") : t("Vider « {0} »", item.name)}
        ariaLabel={t("Vider « {0} »", item.name)}
        onClick={() => clear(item)}
      >
        {clearing === item.kind ? <Busy /> : null}
        {t("Vider")}
      </Button>
    );
  };

  const error = clearError ?? measureError;
  const mirador = report?.items.filter((item) => item.isMirador) ?? [];
  const claude = report?.items.filter((item) => !item.isMirador) ?? [];
  return (
    <>
      <Section
        title={t("Stockage")}
        trailing={
          report ? (
            <span className="mi-section-aside mi-storage-total">
              {measuring ? <Busy /> : null}
              {t("Mirador occupe {0}", report.miradorTotal)}
            </span>
          ) : null
        }
      >
        <Group>
          {report ? (
            mirador.map((item) => <StorageRow key={item.kind} item={item} control={control(item)} />)
          ) : measuring ? (
            <Row>
              <div className="mi-group-sub mi-settings-note">
                <Busy />
                {t("Mesure de l’espace occupé…")}
              </div>
            </Row>
          ) : (
            <Row>
              <div className="mi-group-sub">{t("L’espace occupé n’a pas pu être mesuré.")}</div>
            </Row>
          )}
        </Group>
        {error ? (
          <div className="mi-group-sub mi-error mi-storage-error">
            <Icon name="triangle" size={11} />
            {error}
          </div>
        ) : null}
      </Section>
      {claude.length > 0 ? (
        <Section title="Claude Code">
          <Group>
            {claude.map((item) => (
              <StorageRow key={item.kind} item={item} control={null} />
            ))}
          </Group>
          <Help>
            {t(
              "Mirador ne fait que lire ces conversations. Leur durée de conservation est un réglage de Claude Code : cleanupPeriodDays, dans ~/.claude/settings.json.",
            )}
          </Help>
        </Section>
      ) : null}
    </>
  );
}

/**
 * A place on the disk: its name, what it holds, what empties it; its control, then its size at
 * the right, in tabular figures so the sizes line up from row to row.
 */
function StorageRow(props: { item: StorageItemView; control: ReactNode }) {
  const { item } = props;
  return (
    <Row anchor={storageAnchor(item.kind)}>
      <div className="mi-group-main">
        <div className="mi-group-title">{item.name}</div>
        <div className="mi-group-sub">{item.detail}</div>
        <div className="mi-group-sub mi-storage-purge">{item.purge}</div>
      </div>
      <span className="mi-row mi-row--nowrap">
        {props.control}
        <span className="mi-storage-size">{item.size}</span>
      </span>
    </Row>
  );
}
