// « Modifications », at the right of the thread in the place of « Images et liens » (the Mac's
// `ChatChangesPanel`): the files Claude changed in the conversation, the latest changed first, each
// with the lines added and removed (core `chat_tools::changes`). A click goes to its latest change
// in the thread and opens it.
import { useState } from "react";
import { api } from "../api";
import type { ChangedFileView, ConversationChangesView } from "../types";
import { t, tn } from "../i18n";
import { ChatIconButton, CloseIcon } from "./ChatFind";
import { ContextMenu, type MenuPlace } from "./ContextMenu";

/** « +2,8 k −217 », in the core's words. */
export function ChangeCounts(props: { added: string; removed: string }) {
  return (
    <span className="mi-chat-diff-counts">
      {props.added !== "" ? <span className="is-added">{props.added}</span> : null}
      {props.removed !== "" ? <span className="is-removed">{props.removed}</span> : null}
    </span>
  );
}

/** `src/chat/ChatThread.tsx` → its name, then its folder. */
function nameAndFolder(path: string): [string, string] {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut < 0 ? [path, ""] : [path.slice(cut + 1), path.slice(0, cut)];
}

export function ChatChangesPanel(props: {
  changes: ConversationChangesView;
  onSelect: (file: ChangedFileView) => void;
  onClose: () => void;
  onError: (message: string) => void;
}) {
  const { files, addedLabel, removedLabel } = props.changes;
  const [menu, setMenu] = useState<({ file: ChangedFileView } & MenuPlace) | null>(null);
  return (
    <aside className="mi-chat-links" aria-label={t("Modifications")}>
      <div className="mi-chat-links-head mi-chat-changes-head">
        <div className="mi-chat-links-title">
          <h2>{t("Modifications")}</h2>
          <span />
          <ChatIconButton label={t("Fermer les modifications")} onClick={props.onClose}>
            <CloseIcon />
          </ChatIconButton>
        </div>
        <div
          className="mi-chat-changes-total"
          title={t(
            "Lignes ajoutées et supprimées par les modifications de Claude dans cette conversation, sans celles de ses commandes",
          )}
        >
          {tn(files.length, "{0} fichier", "{0} fichiers")}
          <ChangeCounts added={addedLabel} removed={removedLabel} />
        </div>
      </div>
      <div className="mi-chat-links-list">
        {files.map((file) => {
          const [name, folder] = nameAndFolder(file.name);
          return (
            <button
              key={file.path}
              type="button"
              className="mi-chat-link"
              title={file.path}
              onClick={() => props.onSelect(file)}
              onContextMenu={(event) => {
                event.preventDefault();
                setMenu({ file, x: event.clientX, y: event.clientY });
              }}
            >
              <span className="mi-chat-link-text">
                <span className="mi-chat-link-name">{name}</span>
                <span className="mi-chat-link-meta">
                  <span className="mi-chat-link-label">{folder === "" ? file.label : `${file.label} · ${folder}`}</span>
                </span>
              </span>
              <span className="mi-chat-change-side">
                <ChangeCounts
                  added={file.added > 0 ? `+${file.added}` : ""}
                  removed={file.removed > 0 ? `−${file.removed}` : ""}
                />
                <span className="mi-chat-link-time">{file.time}</span>
              </span>
            </button>
          );
        })}
      </div>
      {menu ? (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          items={[
            { label: t("Afficher dans la conversation"), run: () => props.onSelect(menu.file) },
            { label: t("Ouvrir"), run: () => api.openLink(menu.file.path) },
            { label: t("Copier le chemin"), run: () => navigator.clipboard.writeText(menu.file.path) },
          ]}
          onClose={() => setMenu(null)}
          onError={props.onError}
        />
      ) : null}
    </aside>
  );
}
