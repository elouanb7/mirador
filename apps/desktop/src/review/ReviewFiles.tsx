// The files of the work, each opened on its changes, and the user's comments on them (the Mac's
// `ReviewFileList`). A comment is written under its line, or under the file's name; it stays here
// until « Préparer le message ».
import { useMemo, useState, type KeyboardEvent, type ReactNode } from "react";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { t, tn } from "../i18n";
import { DiffCounts, FoldChevron, GrowingField } from "./parts";
import type { NoteAnchor, ReviewNote } from "./state";
import type { ReviewFileView, ReviewLineView } from "./types";

/** « Ouvrir dans Cursor » on a file of the work, and on its lines. */
export interface FileOpener {
  /** « Cursor ». */
  editor: string;
  open: (file: ReviewFileView, line: ReviewLineView | null) => void;
}

/** Lines shown at once when the sheet opens: past this, the files stay closed. */
const OPEN_LINES = 160;
/** Lines of a file shown at first, then added at each click. */
const FIRST_LINES = 40;
const MORE_LINES = 400;

function openAtFirst(files: ReviewFileView[]): Set<string> {
  const open = new Set<string>();
  let left = OPEN_LINES;
  for (const file of files) {
    left -= file.lines.length;
    if (left < 0) break;
    open.add(file.path);
  }
  return open;
}

function newNote(file: string, line: ReviewLineView | null): ReviewNote {
  const anchor = line && { number: line.number, kind: line.kind, code: line.text };
  return { id: crypto.randomUUID(), file, anchor, text: "" };
}

export function ReviewFiles(props: {
  files: ReviewFileView[];
  /** The changes are git's, not the conversation's. */
  isFromGit: boolean;
  notes: ReviewNote[];
  opener: FileOpener | null;
  onNotes: (notes: ReviewNote[]) => void;
}) {
  const { files, notes, onNotes } = props;
  /** Files the user opened or closed; the others follow `openAtFirst`. */
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  /** The comment being written. */
  const [draft, setDraft] = useState<ReviewNote | null>(null);
  const first = useMemo(() => openAtFirst(files), [files]);

  const save = (note: ReviewNote) => {
    setDraft(null);
    const text = note.text.trim();
    if (text) onNotes([...notes.filter((n) => n.id !== note.id), { ...note, text }]);
  };
  return (
    <div className="mi-review-files">
      {files.map((file) => {
        const open = toggled[file.path] ?? first.has(file.path);
        return (
          <ReviewFile
            key={file.path}
            file={file}
            isFromGit={props.isFromGit}
            open={open}
            notes={notes.filter((note) => note.file === file.name)}
            draft={draft?.file === file.name ? draft : null}
            opener={file.isThere ? props.opener : null}
            onToggle={() => setToggled({ ...toggled, [file.path]: !open })}
            onDraft={setDraft}
            onSave={save}
            onDelete={(note) => onNotes(notes.filter((n) => n.id !== note.id))}
          />
        );
      })}
    </div>
  );
}

function ReviewFile(props: {
  file: ReviewFileView;
  isFromGit: boolean;
  open: boolean;
  notes: ReviewNote[];
  draft: ReviewNote | null;
  opener: FileOpener | null;
  onToggle: () => void;
  onDraft: (note: ReviewNote | null) => void;
  onSave: (note: ReviewNote) => void;
  onDelete: (note: ReviewNote) => void;
}) {
  const { file, open, notes, draft, opener } = props;
  const written = notes.filter((note) => note.id !== draft?.id);
  /** The comments of a place, and the one being written there; null when there is none. */
  const at = (isHere: (anchor: NoteAnchor | null) => boolean): ReactNode => {
    const here = written.filter((note) => isHere(note.anchor));
    const editing = draft && isHere(draft.anchor) ? draft : null;
    if (here.length === 0 && !editing) return null;
    return (
      <>
        {here.map((note) => (
          <NoteCard
            key={note.id}
            note={note}
            onEdit={() => props.onDraft(note)}
            onDelete={() => props.onDelete(note)}
          />
        ))}
        {editing ? (
          <NoteEditor key={editing.id} note={editing} onSave={props.onSave} onCancel={() => props.onDraft(null)} />
        ) : null}
      </>
    );
  };
  const onFile = at((anchor) => anchor === null);
  const missingLines = (
    <div className="mi-review-missing">
      {props.isFromGit
        ? t("Fichier trop long ou qui n’est pas du texte : tout n’est pas montré.")
        : t("La conversation ne garde pas le détail de toutes les modifications de ce fichier.")}
    </div>
  );
  return (
    <div className="mi-review-file">
      <div className="mi-review-file-head">
        <button
          type="button"
          className="mi-review-file-toggle"
          aria-expanded={open}
          title={file.path}
          onClick={props.onToggle}
        >
          <FoldChevron open={open} />
          <span className="mi-review-file-name">
            <bdi>{file.name}</bdi>
          </span>
          <span className="mi-review-file-label">{file.label}</span>
          <span className="mi-spacer" />
          {!open && notes.length > 0 ? (
            <span className="mi-review-file-notes">{tn(notes.length, "{0} commentaire", "{0} commentaires")}</span>
          ) : null}
          <DiffCounts added={file.added} removed={file.removed} />
        </button>
        <button
          type="button"
          className="mi-review-chip"
          title={t("Commenter le fichier")}
          onClick={() => props.onDraft(newNote(file.name, null))}
        >
          {t("Commenter")}
        </button>
        {opener ? (
          <button
            type="button"
            className="mi-chat-icon-btn"
            aria-label={t("Ouvrir dans {0}", opener.editor)}
            title={t("Ouvrir dans {0}", opener.editor)}
            // On its first change.
            onClick={() =>
              opener.open(file, file.lines.find((line) => line.kind === "added" || line.kind === "removed") ?? null)
            }
          >
            <Icon name="out" size={13} />
          </button>
        ) : null}
      </div>
      {onFile ? <div className="mi-review-notes">{onFile}</div> : null}
      {open ? (
        file.lines.length === 0 ? (
          missingLines
        ) : (
          <>
            <ReviewDiff
              file={file}
              opener={opener}
              under={(line) =>
                at((a) => a !== null && a.number === line.number && a.kind === line.kind && a.code === line.text)
              }
              onComment={(line) => props.onDraft(newNote(file.name, line))}
            />
            {file.partial ? missingLines : null}
          </>
        )
      ) : null}
    </div>
  );
}

const MARKS = { added: "+", removed: "−", context: "", hunk: "" } as const;

/**
 * A file's changes: each line with its number and its sign, which stay at the left while a long
 * line scrolls inside the box. Its buttons show at the right under the pointer; with the keyboard,
 * one Tab stop for the file, then ↑ and ↓ from line to line.
 */
function ReviewDiff(props: {
  file: ReviewFileView;
  opener: FileOpener | null;
  under: (line: ReviewLineView) => ReactNode;
  onComment: (line: ReviewLineView) => void;
}) {
  const { file, opener } = props;
  const [shown, setShown] = useState(FIRST_LINES);
  const more = file.lines.length - shown;
  const firstLine = file.lines.findIndex((line) => line.kind !== "hunk");
  const move = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const button = (event.target as HTMLElement).closest<HTMLElement>(".mi-review-line-btn");
    if (!button) return;
    const same = [
      ...event.currentTarget.querySelectorAll<HTMLElement>(
        `.mi-review-line-btn[data-action="${button.dataset.action}"]`,
      ),
    ];
    const next = same[same.indexOf(button) + (event.key === "ArrowDown" ? 1 : -1)];
    event.preventDefault();
    next?.focus();
    next?.scrollIntoView({ block: "nearest", inline: "nearest" });
  };
  return (
    <div className="mi-review-diff">
      <div className="mi-review-diff-scroll">
        <div className="mi-review-diff-lines" onKeyDown={move}>
          {file.lines.slice(0, shown).map((line, index) => {
            const notes = line.kind === "hunk" ? null : props.under(line);
            return (
              <div key={index}>
                <div className={cx("mi-review-line", `is-${line.kind}`)}>
                  <span className="mi-review-line-gutter">
                    <span className="mi-review-line-number" aria-hidden="true">
                      {line.number ?? ""}
                    </span>
                    <span className="mi-review-line-mark">{MARKS[line.kind]}</span>
                  </span>
                  <span className="mi-review-line-text">{line.text === "" ? " " : line.text}</span>
                  {line.kind === "hunk" ? null : (
                    <span className="mi-review-line-tools">
                      <span>
                        <button
                          type="button"
                          className="mi-review-line-btn"
                          data-action="comment"
                          tabIndex={index === firstLine ? 0 : -1}
                          aria-label={t("Commenter la ligne")}
                          title={t("Commenter la ligne")}
                          onClick={() => props.onComment(line)}
                        >
                          <Icon name="comment" size={13} w={1.5} />
                        </button>
                        {opener ? (
                          <button
                            type="button"
                            className="mi-review-line-btn"
                            data-action="open"
                            tabIndex={index === firstLine ? 0 : -1}
                            aria-label={t("Ouvrir la ligne dans {0}", opener.editor)}
                            title={t("Ouvrir la ligne dans {0}", opener.editor)}
                            onClick={() => opener.open(file, line)}
                          >
                            <Icon name="out" size={12} />
                          </button>
                        ) : null}
                      </span>
                    </span>
                  )}
                </div>
                {notes ? <div className="mi-review-line-notes">{notes}</div> : null}
              </div>
            );
          })}
        </div>
      </div>
      {more > 0 ? (
        <button
          type="button"
          className="mi-chat-card-foot"
          title={t("Afficher les lignes")}
          onClick={() => setShown(shown + MORE_LINES)}
        >
          {tn(more, "{0} ligne de plus dans la modification", "{0} lignes de plus dans la modification")}
        </button>
      ) : null}
    </div>
  );
}

function NoteCard(props: { note: ReviewNote; onEdit: () => void; onDelete: () => void }) {
  return (
    <div className="mi-review-note">
      <div className="mi-review-note-text">{props.note.text}</div>
      <Button size="sm" variant="quiet" onClick={props.onEdit}>
        {t("Modifier")}
      </Button>
      <Button size="sm" variant="quiet" onClick={props.onDelete}>
        {t("Supprimer")}
      </Button>
    </div>
  );
}

/** The field of a comment: ↩ adds it, Maj ↩ goes to the line, Échap gives up. */
function NoteEditor(props: { note: ReviewNote; onSave: (note: ReviewNote) => void; onCancel: () => void }) {
  const { note, onSave, onCancel } = props;
  const [text, setText] = useState(note.text);
  const isEmpty = text.trim() === "";
  const save = () => {
    if (!isEmpty) onSave({ ...note, text });
  };
  return (
    <div className="mi-review-note is-editing">
      <GrowingField
        className="mi-review-note-field"
        label={t("Ton commentaire")}
        placeholder={t("Ton commentaire")}
        maxLines={8}
        value={text}
        takesFocus
        onChange={setText}
        onKeyDown={(event) => {
          // A word being composed takes its own ↩ and Échap.
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            save();
          } else if (event.key === "Escape") {
            event.preventDefault();
            onCancel();
          }
        }}
      />
      <Button size="sm" variant="quiet" onClick={onCancel}>
        {t("Annuler")}
      </Button>
      <Button size="sm" variant="secondary" disabled={isEmpty} onClick={save}>
        {note.text === "" ? t("Ajouter") : t("Enregistrer")}
      </Button>
    </div>
  );
}
