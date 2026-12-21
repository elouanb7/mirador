// The Linear page (the Mac's LinearPage.swift): the issues of the Linear workspaces read, one column
// per state as in Linear, or in one list by state; an issue in full at the right. An issue dropped
// in another column changes state in Linear. Every word about the issues comes from the core.
import { useRef, useState, type MouseEvent } from "react";
import { Button } from "../components/Button";
import { Icon } from "../components/Icon";
import { Busy } from "../components/Layout";
import { PageBar } from "../components/PageBar";
import { Segmented } from "../components/Segmented";
import { t } from "../i18n";
import { apiKeyAnchor } from "../pages/SettingsSearch";
import type { Shell } from "../shell";
import { useIssueActions } from "./actions";
import { linearApi } from "./api";
import { Board, List } from "./Board";
import { FilterBar } from "./FilterBar";
import { IssuePanel } from "./IssuePanel";
import { KeySheet } from "./KeySheet";
import { Notice } from "./Notice";
import { closeIssue, setLayout, show, useLinear } from "./store";
import type { LinearBoardView } from "./types";
import "../styles/linear.css";

export function LinearScreen(props: { shell: Shell }) {
  const { shell } = props;
  const board = useLinear((linear) => linear.page?.board);
  const layout = useLinear((linear) => linear.layout);
  const opened = useLinear((linear) => linear.opened.at(-1)) ?? null;
  const [addingKey, setAddingKey] = useState(false);
  const actions = useIssueActions(shell);
  const scroller = useRef<HTMLDivElement>(null);
  const { workspaces, platform } = shell.state;
  const connected = board?.connected === true;

  /** Beside the cards, the page: a click there closes the detail. */
  const onPage = (event: MouseEvent) => {
    if (opened === null) return;
    if (!(event.target as Element).closest("button, a, input, label, [role='button'], .mi-linear-panel")) closeIssue();
  };

  let page = null;
  if (board && !connected) {
    page = (
      <div className="mi-linear-scroll">
        <NoKey
          board={board}
          onAddKey={() => setAddingKey(true)}
          onOpenSettings={() => shell.openSettings("keys", { id: apiKeyAnchor("linear") })}
        />
      </div>
    );
  } else if (board) {
    const view = { board, workspaces, opened, actions };
    const head = (
      <div className="mi-linear-controls">
        {board.error !== null ? <Notice text={board.error} /> : null}
        <FilterBar board={board} platform={platform} />
      </div>
    );
    const allHidden = board.columns.length === 0 && board.columnOptions.length > 0;
    page =
      layout === "board" ? (
        <div className="mi-linear-page">
          {head}
          {allHidden ? <NoColumn /> : <Board {...view} />}
        </div>
      ) : (
        <div ref={scroller} className="mi-linear-scroll">
          {head}
          {allHidden ? <NoColumn /> : <List {...view} scroller={scroller} />}
        </div>
      );
  }

  return (
    <div className="mi-linear" onClick={onPage}>
      <PageBar title="Linear" subtitle={board?.subtitle}>
        {connected ? (
          <>
            <Button
              title={t("Écrire une issue et la créer dans Linear.")}
              onClick={() => shell.newIssue({ title: "", description: "", workspaceId: null })}
            >
              <Icon name="plus" size={13} />
              {t("Nouvelle issue")}
            </Button>
            <Button
              className="mi-linear-add-key"
              ariaLabel={t("Ajouter un workspace Linear")}
              title={t("La clé personnelle d’un autre workspace Linear : ses issues s’ajoutent à cette page.")}
              onClick={() => setAddingKey(true)}
            >
              <Icon name="key" size={13} />
              <span>{t("Ajouter un workspace Linear")}</span>
            </Button>
            <Button
              className="mi-btn--icon"
              ariaLabel={t("Actualiser")}
              title={t("Relire les issues dans Linear.")}
              disabled={board.syncing}
              onClick={() => void linearApi.refresh().catch(shell.fail)}
            >
              {board.syncing ? <Busy /> : <Icon name="refresh" size={14} w={1.5} />}
            </Button>
            <Segmented
              label={t("Affichage")}
              value={layout}
              options={[
                { value: "board", label: t("Tableau") },
                { value: "list", label: t("Liste") },
              ]}
              onChange={setLayout}
            />
          </>
        ) : null}
      </PageBar>
      <div className="mi-linear-body">
        {page}
        {connected && opened !== null ? <IssuePanel id={opened} workspaces={workspaces} actions={actions} /> : null}
      </div>
      {addingKey ? (
        <KeySheet
          onDone={(message) => {
            setAddingKey(false);
            shell.toast(message);
          }}
          onClose={() => setAddingKey(false)}
        />
      ) : null}
    </div>
  );
}

/** Without a key: what is missing, and where to give it. */
function NoKey(props: { board: LinearBoardView; onAddKey: () => void; onOpenSettings: () => void }) {
  return (
    <div className="mi-linear-nothing">
      <Icon name="columns" size={36} w={1.2} className="mi-linear-accent" />
      <h2>{props.board.emptyTitle}</h2>
      <p>{props.board.emptyMessage}</p>
      <div className="mi-linear-nothing-actions">
        <Button variant="accent" onClick={props.onAddKey}>
          <Icon name="key" size={13} />
          {t("Ajouter une clé Linear")}
        </Button>
        <Button onClick={props.onOpenSettings}>
          <Icon name="gear" size={13} w={1.4} />
          {t("Ouvrir les réglages")}
        </Button>
      </div>
    </div>
  );
}

function NoColumn() {
  return (
    <div className="mi-linear-nothing is-short">
      <p>{t("Toutes les colonnes sont masquées.")}</p>
      <Button onClick={() => show({ hiddenColumns: [] })}>{t("Tout afficher")}</Button>
    </div>
  );
}
