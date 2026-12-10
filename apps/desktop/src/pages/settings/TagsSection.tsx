// Réglages › Workspaces › « Tags » : a row per tag in use, by name, with how many workspaces carry
// it; its workspaces as callsign chips, each with a « × » that takes the tag off; « + » puts it on
// a workspace that lacks it; « … » renames it in place (↩ keeps the name, Échap leaves it; the name
// of another tag merges the two) or deletes it after the dialog. A tag is created from a
// workspace's page (« Ajouter un tag »). The core writes; its new state brings the list back.
import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { api, errorText } from "../../api";
import { Button } from "../../components/Button";
import { cx } from "../../components/cx";
import type { Confirmation } from "../../components/Dialog";
import { Icon } from "../../components/Icon";
import { Group, Help, Row, Section } from "../../components/Layout";
import { hasTag, useAnchoredPopover, withoutTag } from "../../components/TagPicker";
import { compareNames, t, tn } from "../../i18n";
import type { AppState, TagView, TagWorkspaceView, WorkspaceView } from "../../types";

export function TagsSection(props: {
  state: AppState;
  onConfirm: (confirmation: Confirmation) => void;
  onError: (message: string) => void;
}) {
  const { state, onError, onConfirm } = props;
  /** Null until the core has answered. */
  const [tags, setTags] = useState<TagView[] | null>(null);

  // Read again with every new state: the core tells when a workspace's tags changed.
  useEffect(() => {
    let current = true;
    api
      .workspaceTags()
      .then((next) => {
        if (current) setTags(next);
      })
      .catch(() => {
        if (current) setTags([]);
      });
    return () => {
      current = false;
    };
  }, [state]);

  const workspaces = state.workspaces;
  const write = (id: number, next: string[]) => {
    api.setWorkspaceTags(id, next).catch((error) => onError(errorText(error)));
  };
  const remove = (tag: TagView, workspace: TagWorkspaceView) => {
    const own = workspaces.find((w) => w.id === workspace.id)?.tags;
    if (own) write(workspace.id, withoutTag(own, tag.name));
  };
  const confirmDelete = (tag: TagView) =>
    onConfirm({
      title: t("Supprimer le tag « {0} » ?", tag.name),
      message: tn(tag.count, "Il est retiré de {0} workspace.", "Il est retiré de {0} workspaces."),
      action: t("Supprimer"),
      destructive: true,
      run: () => {
        api.deleteTag(tag.name).catch((error) => onError(errorText(error)));
      },
    });

  return (
    <Section title={t("Tags")}>
      {tags === null ? null : (
        <Group>
          {tags.length === 0 ? (
            <Row>
              <div className="mi-group-sub">
                {t("Aucun tag. « Ajouter un tag », sur la page d’un workspace, en crée un.")}
              </div>
            </Row>
          ) : (
            tags.map((tag) => (
              <TagRow
                key={tag.name}
                tag={tag}
                candidates={workspaces
                  .filter((w) => !hasTag(w.tags, tag.name))
                  .sort((a, b) => compareNames(a.name, b.name))}
                onRemove={(workspace) => remove(tag, workspace)}
                onAdd={(workspace) => write(workspace.id, [...workspace.tags, tag.name])}
                onRename={(to) => api.renameTag(tag.name, to)}
                onDelete={() => confirmDelete(tag)}
              />
            ))
          )}
        </Group>
      )}
      <Help>
        {t("Les tags rangent les workspaces par usage (Freelance, Perso…) et filtrent la vue d’ensemble.")}{" "}
        {t("Renommer un tag du nom d’un autre les fusionne ; supprimer un tag le retire des workspaces, qui restent.")}
      </Help>
    </Section>
  );
}

/** A tag: its name (or the field that renames it), its workspaces, « + », « … ». */
function TagRow(props: {
  tag: TagView;
  /** The workspaces shown that do not carry it, by name. */
  candidates: WorkspaceView[];
  onRemove: (workspace: TagWorkspaceView) => void;
  onAdd: (workspace: WorkspaceView) => void;
  /** Rejects with the core's sentence (an empty name). */
  onRename: (to: string) => Promise<void>;
  onDelete: () => void;
}) {
  const { tag, candidates } = props;
  const [renaming, setRenaming] = useState(false);
  /** Why a workspace cannot take one more tag (« 8 tags au plus par workspace »), by its id. */
  const [full, setFull] = useState<Map<number, string>>(new Map());

  // Asked when « + » opens: the core knows how many tags a workspace can carry.
  const checkFull = () => {
    Promise.all(
      candidates.map((w) =>
        api.tagQuery("", [], w.tags).then((answer) => [w.id, answer.full ? (answer.fullLabel ?? "") : null] as const),
      ),
    )
      .then((pairs) => setFull(new Map(pairs.filter((pair): pair is readonly [number, string] => pair[1] !== null))))
      .catch(() => undefined);
  };

  return (
    <Row align="start" className="mi-tag-row">
      <div className="mi-group-main">
        {renaming ? (
          <TagRenameField
            name={tag.name}
            onCommit={(to) => props.onRename(to).then(() => setRenaming(false))}
            onCancel={() => setRenaming(false)}
          />
        ) : (
          <div className="mi-tag-row-head">
            <span className="mi-group-title">{tag.name}</span>
            <span className="mi-tag-row-count">{tag.countLabel}</span>
          </div>
        )}
        <div className="mi-tag-row-chips">
          {tag.workspaces.map((workspace) => (
            <span key={workspace.id} className="mi-tag-chip is-call has-remove" title={workspace.name}>
              <span className="mi-tag-chip-name">{workspace.callsign}</span>
              <button
                type="button"
                className="mi-tag-chip-remove"
                title={t("Retirer le tag de {0}", workspace.name)}
                aria-label={t("Retirer le tag de {0}", workspace.name)}
                onClick={() => props.onRemove(workspace)}
              >
                <Icon name="close" size={9} w={2.2} />
              </button>
            </span>
          ))}
          {candidates.length > 0 ? (
            <RowMenu
              label={t("Ajouter « {0} » à un workspace", tag.name)}
              align="start"
              onOpen={checkFull}
              items={candidates.map((workspace) => {
                const reason = full.get(workspace.id);
                return {
                  key: String(workspace.id),
                  label: workspace.name,
                  detail: workspace.callsign,
                  disabled: reason !== undefined,
                  title: reason || undefined,
                  onSelect: () => props.onAdd(workspace),
                };
              })}
              trigger={(open, toggle) => (
                <Button
                  size="sm"
                  variant="quiet"
                  className={cx("mi-tag-add is-icon", open && "is-open")}
                  title={t("Ajouter « {0} » à un workspace", tag.name)}
                  ariaLabel={t("Ajouter « {0} » à un workspace", tag.name)}
                  onClick={toggle}
                >
                  <Icon name="plus" size={12} w={1.8} />
                </Button>
              )}
            />
          ) : null}
        </div>
      </div>
      <RowMenu
        label={t("Actions du tag {0}", tag.name)}
        align="end"
        items={[
          { key: "rename", label: t("Renommer…"), onSelect: () => setRenaming(true) },
          { key: "delete", label: t("Supprimer…"), destructive: true, onSelect: props.onDelete },
        ]}
        trigger={(open, toggle) => (
          <span className="mi-tag-row-more">
            <Button
              size="sm"
              variant="quiet"
              className={cx("mi-btn--icon", open && "is-open")}
              title={t("Plus d’actions")}
              ariaLabel={t("Actions du tag {0}", tag.name)}
              onClick={toggle}
            >
              <Icon name="more" size={16} w={2.5} />
            </Button>
          </span>
        )}
      />
    </Row>
  );
}

/**
 * The tag's name as a field, all of it selected: ↩ renames (the core refuses an empty name, its
 * sentence under the field), Échap or a click elsewhere leaves the name as it was.
 */
function TagRenameField(props: { name: string; onCommit: (to: string) => Promise<void>; onCancel: () => void }) {
  const [text, setText] = useState(props.name);
  const [error, setError] = useState<string | null>(null);
  const saving = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  const save = () => {
    if (saving.current) return;
    if (text.trim() === props.name) {
      props.onCancel();
      return;
    }
    saving.current = true;
    props.onCommit(text).catch((failure) => {
      saving.current = false;
      setError(errorText(failure));
      input.current?.focus();
    });
  };
  return (
    <div className="mi-tag-rename">
      <input
        ref={input}
        className="mi-field mi-tag-rename-field"
        type="text"
        value={text}
        aria-label={t("Nom du tag")}
        aria-invalid={error !== null}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => {
          setText(event.target.value);
          setError(null);
        }}
        onBlur={() => {
          if (!saving.current) props.onCancel();
        }}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter") {
            event.preventDefault();
            save();
          } else if (event.key === "Escape") {
            event.preventDefault();
            props.onCancel();
          }
        }}
      />
      {error ? (
        <div className="mi-group-sub mi-error" role="alert">
          <Icon name="triangle" size={11} />
          {error}
        </div>
      ) : null}
    </div>
  );
}

// MARK: - Menus

interface RowMenuItem {
  key: string;
  label: string;
  /** In quiet mono at the right: a callsign. */
  detail?: string;
  destructive?: boolean;
  disabled?: boolean;
  title?: string;
  onSelect: () => void;
}

/**
 * A button and its short menu, on the body (the group's corners would cut it), under the button;
 * ↑ ↓ move, ↩ or a click acts, Échap or a click elsewhere closes.
 */
function RowMenu(props: {
  label: string;
  items: RowMenuItem[];
  align: "start" | "end";
  onOpen?: () => void;
  trigger: (open: boolean, toggle: () => void) => ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLSpanElement>(null);
  const close = useCallback(() => setOpen(false), []);
  const toggle = () => {
    if (!open) props.onOpen?.();
    setOpen(!open);
  };
  return (
    <>
      <span ref={anchor} className="mi-tag-anchor">
        {props.trigger(open, toggle)}
      </span>
      {open ? (
        <RowMenuList anchor={anchor} label={props.label} items={props.items} align={props.align} onClose={close} />
      ) : null}
    </>
  );
}

function RowMenuList(props: {
  anchor: RefObject<HTMLElement | null>;
  label: string;
  items: RowMenuItem[];
  align: "start" | "end";
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const position = useAnchoredPopover(true, props.anchor, box, props.onClose, props.align);
  const enabled = () => [...(box.current?.querySelectorAll<HTMLElement>(".mi-menu-item:not(.is-disabled)") ?? [])];
  useEffect(() => {
    enabled()[0]?.focus({ preventScroll: true });
  }, []);
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const items = enabled();
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = event.key === "ArrowDown" ? Math.min(at + 1, items.length - 1) : Math.max(at - 1, 0);
    items[next]?.focus({ preventScroll: false });
  };
  return createPortal(
    <div
      ref={box}
      className="mi-root mi-menu mi-tag-menu"
      role="menu"
      aria-label={props.label}
      onKeyDown={onKeyDown}
      style={{
        top: position?.top ?? 0,
        left: position?.left ?? 0,
        visibility: position ? "visible" : "hidden",
      }}
    >
      {props.items.map((item) => (
        <button
          key={item.key}
          type="button"
          role="menuitem"
          className={cx("mi-menu-item", item.destructive && "is-destructive", item.disabled && "is-disabled")}
          aria-disabled={item.disabled || undefined}
          title={item.title}
          onClick={() => {
            if (item.disabled) return;
            props.onClose();
            item.onSelect();
          }}
        >
          <span className="mi-tag-menu-name">{item.label}</span>
          {item.detail ? <span className="mi-tag-menu-call">{item.detail}</span> : null}
        </button>
      ))}
    </div>,
    document.body,
  );
}
