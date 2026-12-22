// « Mode API » in Réglages › Clés API (the Mac's SessionAccounts.swift): which account pays for
// the sessions started in Mirador, and the models offered with an OpenRouter key.
import { useEffect, useState } from "react";
import { api, errorText } from "../../api";
import { Button } from "../../components/Button";
import { ChoicesButton, type ChoiceSection } from "../../components/Choices";
import { Icon } from "../../components/Icon";
import { Busy, Row, RowText } from "../../components/Layout";
import { t } from "../../i18n";
import type { ApiKeyView, OpenRouterChoice, OpenRouterModel, SettingsView } from "../../types";
import {
  OPENROUTER_MODELS_ANCHOR,
  OPENROUTER_MODELS_HINT,
  OPENROUTER_MODELS_TITLE,
  SESSION_ACCOUNT_TITLE,
} from "../SettingsSearch";

const SUBSCRIPTION = "subscription";

/** The keys saved that can start a session: OpenRouter's once a model is picked. */
export function sessionAccounts(keys: ApiKeyView[], settings: SettingsView): ApiKeyView[] {
  return keys.filter(
    (key) => key.runsSessions && key.saved && (key.kind !== "openrouter" || settings.openrouterModels.length > 0),
  );
}

/**
 * « Compte par défaut » : the Claude subscription, or one of the keys saved. Said in words under
 * its title when a key pays: it is billed.
 */
export function SessionAccountRow(props: {
  accounts: ApiKeyView[];
  settings: SettingsView;
  change: (edit: Partial<SettingsView>) => void;
}) {
  const paying = props.accounts.find((key) => key.account === props.settings.sessionAccount);
  const title = t(SESSION_ACCOUNT_TITLE);
  const chosen = paying?.account ?? SUBSCRIPTION;
  const mark = (account: string) => <Icon name={account === SUBSCRIPTION ? "person" : "key"} size={13} />;
  const label = paying ? `API · ${paying.name}` : t("Abonnement Claude");
  const choices = [
    { id: SUBSCRIPTION, title: t("Abonnement Claude") },
    ...props.accounts.map((key) => ({ id: key.account, title: `API · ${key.name}` })),
  ].map((choice) => ({ ...choice, mark: mark(choice.id), selected: choice.id === chosen }));
  return (
    <Row>
      <RowText
        title={title}
        subtitle={
          paying ? t("Les sessions lancées dans Mirador sont facturées au token par {0}.", paying.name) : undefined
        }
      />
      <ChoicesButton
        title={title}
        titled={false}
        align="end"
        width={240}
        sections={[{ choices }]}
        onChoose={(id) => props.change({ sessionAccount: id === SUBSCRIPTION ? null : id })}
        trigger={(open, toggle) => (
          <Button
            size="sm"
            variant="secondary"
            className="mi-choice-pill"
            ariaLabel={`${title} : ${label}`}
            expanded={open}
            onClick={toggle}
          >
            {mark(chosen)}
            {label}
            <Icon name="down" size={11} w={1.8} />
          </Button>
        )}
      />
    </Row>
  );
}

/** OpenRouter's list as last asked, or why it did not come. */
interface Listed {
  choices: OpenRouterChoice[];
  error: string | null;
}

/**
 * « Modèles d’OpenRouter » : those offered with its key, one per line with « Retirer », and
 * « Ajouter un modèle », which opens OpenRouter's own list.
 */
export function OpenRouterModelsRow(props: { settings: SettingsView; change: (edit: Partial<SettingsView>) => void }) {
  const picked = props.settings.openrouterModels;
  const keep = (openrouterModels: OpenRouterModel[]) => props.change({ openrouterModels });
  const [limit, setLimit] = useState<number | null>(null);
  /** null until « Ajouter un modèle » asks for it. */
  const [listed, setListed] = useState<Listed | null>(null);
  useEffect(() => {
    api
      .openrouterModelsLimit()
      .then(setLimit)
      .catch(() => undefined);
  }, []);

  // Asked once while the page is open; again after a failure.
  const load = () => {
    if (listed && !listed.error) return;
    setListed(null);
    api
      .openrouterModels()
      .then((choices) => setListed({ choices, error: null }))
      .catch((failure) => setListed({ choices: [], error: errorText(failure) }));
  };
  const isFull = limit !== null && picked.length >= limit;
  return (
    <Row align="start" anchor={OPENROUTER_MODELS_ANCHOR}>
      <div className="mi-group-main mi-openrouter">
        <div className="mi-openrouter-head">
          <RowText
            title={t(OPENROUTER_MODELS_TITLE)}
            hint={t(OPENROUTER_MODELS_HINT)}
            subtitle={picked.length === 0 ? t("Aucun modèle choisi : la clé ne lance encore rien.") : undefined}
          />
          <ChoicesButton
            title={t(OPENROUTER_MODELS_TITLE)}
            titled={false}
            align="end"
            width={400}
            sections={byMaker(listed?.choices ?? [], picked)}
            notice={
              listed === null ? (
                <>
                  <Busy />
                  {t("Lecture de la liste d’OpenRouter…")}
                </>
              ) : listed.error ? (
                <span className="mi-error">{listed.error}</span>
              ) : undefined
            }
            onChoose={(id) => {
              const choice = listed?.choices.find((candidate) => candidate.model.id === id);
              if (choice) keep([...picked, choice.model]);
            }}
            trigger={(open, toggle) => (
              <Button
                size="sm"
                variant="secondary"
                disabled={isFull}
                title={isFull ? t("{0} modèles au plus", limit) : undefined}
                expanded={open}
                onClick={() => {
                  if (!open) load();
                  toggle();
                }}
              >
                <Icon name="plus" size={12} w={1.8} />
                {t("Ajouter un modèle")}
              </Button>
            )}
          />
        </div>
        {picked.length > 0 ? (
          <ul className="mi-openrouter-models">
            {picked.map((model) => (
              <li key={model.id}>
                <span className="mi-openrouter-name mi-ellipsis">{model.name}</span>
                <span className="mi-openrouter-id mi-ellipsis" title={model.id}>
                  {model.id}
                </span>
                <Button
                  size="sm"
                  variant="quiet"
                  ariaLabel={t("Retirer {0}", model.name)}
                  onClick={() => keep(picked.filter((other) => other.id !== model.id))}
                >
                  {t("Retirer")}
                </Button>
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </Row>
  );
}

/** The models not picked yet, a section per maker in the list's order. */
function byMaker(choices: OpenRouterChoice[], picked: OpenRouterModel[]): ChoiceSection[] {
  const taken = new Set(picked.map((model) => model.id));
  const sections = new Map<string, ChoiceSection>();
  for (const { model, maker, priceLabel } of choices) {
    if (taken.has(model.id)) continue;
    const section = sections.get(maker) ?? { title: maker, choices: [] };
    section.choices.push({ id: model.id, title: model.name, detail: priceLabel });
    sections.set(maker, section);
  }
  return [...sections.values()];
}
