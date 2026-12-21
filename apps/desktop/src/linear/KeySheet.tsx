// « Ajouter un workspace Linear », over the Linear page: a personal key pasted, checked with Linear
// by the core, then saved next to the others (Réglages › Clés API lists them). A key opens one
// Linear workspace: its issues join the page.
import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../api";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Busy } from "../components/Layout";
import { Sheet } from "../components/Sheet";
import { t } from "../i18n";
import type { ApiKeyView } from "../types";
import { linearApi } from "./api";
import { Notice } from "./Notice";
import { reloadLinear } from "./store";
import "../styles/settings.css";

export function KeySheet(props: { onDone: (message: string) => void; onClose: () => void }) {
  /** The key's words and its page in Linear; null until read. */
  const [info, setInfo] = useState<ApiKeyView | null>(null);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const key = text.trim();

  useEffect(() => {
    api.apiKeys().then(
      (keys) => setInfo(keys.find((view) => view.kind === "linear") ?? null),
      () => undefined,
    );
  }, []);
  // Open, and again after a refusal (the field was disabled during the check).
  useEffect(() => {
    if (!busy) field.current?.focus({ preventScroll: true });
  }, [busy]);

  const add = () => {
    if (key === "" || busy) return;
    setBusy(true);
    setError(null);
    linearApi.saveKey(key).then(
      (message) => {
        void reloadLinear();
        props.onDone(message);
      },
      (failure: unknown) => {
        setError(errorText(failure));
        setBusy(false);
      },
    );
  };
  const page = info?.whereToGet;
  // The check cannot be taken back: the sheet stays until its answer.
  const close = () => (busy ? undefined : props.onClose());

  return (
    <Sheet
      title={t("Ajouter un workspace Linear")}
      note={t(
        "Une clé personnelle Linear ouvre un seul workspace Linear : ses issues s’ajoutent à cette page, avec celles des autres clés. Mirador la vérifie auprès de Linear, puis la garde dans le trousseau.",
      )}
      onClose={close}
      actions={
        <>
          {page ? (
            <Button
              size="sm"
              variant="quiet"
              className="mi-linear-start"
              title={page}
              onClick={() => void api.openLink(page).catch((failure) => setError(errorText(failure)))}
            >
              {info.getKeyLabel}
              <Icon name="out" size={10} w={1.8} />
            </Button>
          ) : null}
          <Button variant="secondary" disabled={busy} onClick={close}>
            {t("Annuler")}
          </Button>
          <Button variant="accent" className="mi-key-save" disabled={key === ""} onClick={add}>
            <span className={cx(busy && "is-hidden")}>{t("Ajouter")}</span>
            <span className={cx(!busy && "is-hidden")}>
              <Busy />
              {t("Vérification…")}
            </span>
          </Button>
        </>
      }
    >
      <label className={cx("mi-key-field mi-linear-key-field", busy && "is-busy")}>
        <Icon name="key" size={13} />
        <input
          ref={field}
          type="password"
          value={text}
          placeholder={t("Coller la clé {0}", info?.name ?? "Linear")}
          aria-label={t("Clé Linear")}
          autoComplete="off"
          spellCheck={false}
          disabled={busy}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
            event.preventDefault();
            add();
          }}
        />
      </label>
      {error !== null ? <Notice text={error} plain /> : null}
    </Sheet>
  );
}
