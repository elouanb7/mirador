// « Images et liens », at the right of the thread (the Mac's `ChatLinksPanel`): what Claude showed,
// in the order sent (the addresses in his answers, the images he named, looked at or made), read
// by the core from the transcript (`chat_tools::links`). Tout, Images or Liens; a click shows an
// image large, or opens a link in the browser; a right click opens or copies it. Folds away with
// its button, and stays as the user left it.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { api, errorText } from "../api";
import type { ChatLinkView, ConversationLinksView, LinkFilter } from "../types";
import { cx } from "../components/cx";
import { Busy } from "../components/Layout";
import { t } from "../i18n";
import { useRaisedSegment } from "../components/RaisedSegment";
import { useImagePreview } from "./ChatImages";

/** A file of this computer (`/…`, `C:\…`), not an address. */
function isLocalPath(target: string): boolean {
  return target.startsWith("/") || /^[a-z]:[\\/]/i.test(target);
}

/** What a click on a row does: an image of this computer shown large, anything else opened. */
function clickAction(link: ChatLinkView): "preview" | "open" | null {
  if (!link.open) return null;
  if (link.kind === "image" && isLocalPath(link.open)) return "preview";
  return /^https?:\/\//i.test(link.open) || isLocalPath(link.open) ? "open" : null;
}

export function ChatLinksPanel(props: {
  links: ConversationLinksView | null;
  filter: LinkFilter;
  onFilter: (filter: LinkFilter) => void;
  onClose: () => void;
  onError: (message: string) => void;
  /** Kept in the page while closed (it slides): the latest again at each opening. */
  open?: boolean;
}) {
  const { links, filter, open = true } = props;
  const list = useRef<HTMLDivElement>(null);
  const preview = useImagePreview();
  const [menu, setMenu] = useState<{ link: ChatLinkView; x: number; y: number } | null>(null);
  const select = (link: ChatLinkView) => {
    const action = clickAction(link);
    if (action === "preview" && link.open) preview({ path: link.open, name: link.name });
    else if (action === "open" && link.open) api.openLink(link.open).catch((error) => props.onError(errorText(error)));
  };
  const shown = (links?.items ?? []).filter((link) =>
    // « Images » is the core's `files` filter: it lists images and links only.
    filter === "all" ? true : filter === "files" ? link.kind !== "link" : link.kind === "link",
  );
  // The latest at first sight, as the thread.
  const ready = links !== null;
  useLayoutEffect(() => {
    if (open && ready && list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [open, ready, filter]);

  const segments: Array<{ value: LinkFilter; label: string; count: number | undefined }> = [
    { value: "all", label: t("Tout"), count: links?.total },
    { value: "files", label: t("Images"), count: links?.files },
    { value: "links", label: t("Liens"), count: links?.links },
  ];
  // The raised segment slides to the filter chosen; the panel's opening resizes the track.
  const {
    track: filterTrack,
    raised,
    hasRaised,
  } = useRaisedSegment<HTMLDivElement>(`${filter}|${open ? "open" : "closed"}`);

  return (
    <aside className="mi-chat-links" aria-label={t("Images et liens")}>
      <div className="mi-chat-links-head">
        <div className="mi-chat-links-title">
          <h2>{t("Images et liens")}</h2>
          <span>{t("dans l’ordre d’envoi")}</span>
          <button
            type="button"
            className="mi-chat-icon-btn"
            title={t("Replier le panneau")}
            aria-label={t("Replier le panneau")}
            onClick={props.onClose}
          >
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M2 3h12v10H2Z M10 3v10" stroke="currentColor" strokeWidth="1.4" strokeLinejoin="round" />
            </svg>
          </button>
        </div>
        <div
          ref={filterTrack}
          className={cx("mi-chat-links-filter", hasRaised && "has-raised")}
          role="radiogroup"
          aria-label={t("Filtre")}
        >
          {raised}
          {segments.map((segment) => (
            <button
              key={segment.value}
              type="button"
              role="radio"
              aria-checked={filter === segment.value}
              aria-label={segment.count === undefined ? segment.label : `${segment.label}, ${segment.count}`}
              className={cx(filter === segment.value && "is-on")}
              onClick={() => props.onFilter(segment.value)}
            >
              {segment.label}
            </button>
          ))}
        </div>
      </div>
      {links === null ? (
        <div className="mi-chat-links-note">
          <Busy />
          {t("Lecture de la conversation…")}
        </div>
      ) : shown.length === 0 ? (
        <p className="mi-chat-links-note">
          {filter === "all"
            ? t("Rien pour l’instant : les liens et les images que Claude montre s’affichent ici.")
            : filter === "files"
              ? t("Aucune image pour l’instant.")
              : t("Aucun lien pour l’instant.")}
        </p>
      ) : (
        <div className="mi-chat-links-list" ref={list}>
          {shown.map((link, index) => (
            <button
              key={index}
              type="button"
              className="mi-chat-link"
              title={link.target}
              aria-label={`${link.name}, ${link.senderLabel}, ${link.label}, ${link.time}`}
              aria-disabled={clickAction(link) === null || undefined}
              onClick={() => select(link)}
              onContextMenu={(event) => {
                event.preventDefault();
                setMenu({ link, x: event.clientX, y: event.clientY });
              }}
            >
              <span className="mi-chat-link-icon" aria-hidden="true">
                <LinkIcon kind={link.kind} />
              </span>
              <span className="mi-chat-link-text">
                <span className="mi-chat-link-name">{link.name}</span>
                <span className="mi-chat-link-meta">
                  <span className={cx("mi-chat-link-sender", link.sender === "user" && "is-user")}>
                    {link.senderLabel}
                  </span>
                  <span className="mi-chat-link-label">{link.label}</span>
                  <span className="mi-chat-link-time">{link.time}</span>
                </span>
              </span>
            </button>
          ))}
        </div>
      )}
      {menu ? <LinkMenu {...menu} onClose={() => setMenu(null)} onError={props.onError} /> : null}
    </aside>
  );
}

function LinkIcon(props: { kind: ChatLinkView["kind"] }) {
  const paths =
    props.kind === "link"
      ? [
          "M6.8 9.2a2.6 2.6 0 0 0 3.7 0l2-2a2.6 2.6 0 0 0-3.7-3.7l-.6.6",
          "M9.2 6.8a2.6 2.6 0 0 0-3.7 0l-2 2a2.6 2.6 0 0 0 3.7 3.7l.6-.6",
        ]
      : props.kind === "image"
        ? ["M2.5 3.5h11v9h-11Z", "M2.5 10.5l3-3 3 3 2-2 3 3", "M10.5 6a.5.5 0 1 1 0 .01"]
        : ["M4 2.5h5l3 3v8H4Z", "M9 2.5v3h3"];
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {paths.map((d) => (
        <path key={d} d={d} />
      ))}
    </svg>
  );
}

/** Right click on a row: open it (a page, or a file still there), copy its address or path. */
function LinkMenu(props: {
  link: ChatLinkView;
  x: number;
  y: number;
  onClose: () => void;
  onError: (message: string) => void;
}) {
  const { link, onClose } = props;
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const outside = (event: MouseEvent) => {
      if (!box.current?.contains(event.target as Node)) onClose();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", onClose);
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);
  const open = link.open && (/^https?:\/\//i.test(link.open) || isLocalPath(link.open)) ? link.open : null;
  const isLink = link.kind === "link";
  const items: Array<{ label: string; run: () => Promise<void> }> = [];
  if (open) items.push({ label: isLink ? t("Ouvrir le lien") : t("Ouvrir"), run: () => api.openLink(open) });
  items.push({
    label: isLink ? t("Copier le lien") : t("Copier le chemin"),
    run: () => navigator.clipboard.writeText(link.open ?? link.target),
  });
  return createPortal(
    <div
      ref={box}
      className="mi-root mi-menu mi-chat-context-menu"
      role="menu"
      style={{ left: Math.min(props.x, window.innerWidth - 200), top: Math.min(props.y, window.innerHeight - 80) }}
    >
      {items.map((item) => (
        <button
          key={item.label}
          type="button"
          role="menuitem"
          className="mi-menu-item"
          onClick={() => {
            onClose();
            item.run().catch((error) => props.onError(errorText(error)));
          }}
        >
          {item.label}
        </button>
      ))}
    </div>,
    document.body,
  );
}
