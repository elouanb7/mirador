// The images of the chat, as Claude Code shows them: a chip « image.png 735×112 » with its
// thumbnail (in a user's message, on a file joined to the next one), and the image large at a
// click, over the chat with its name (also from « Images et liens »). The bytes come from the
// shell (`attachment_preview`, images only) as `blob:` addresses: the web view reads no file.
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { api } from "../api";
import { Busy } from "../components/Layout";
import { t } from "../i18n";
import type { ChatFileView } from "../types";

/** An image to show large. */
export interface PreviewImage {
  /** Absolute. */
  path: string;
  name: string;
  /** « 735×112 », when known. */
  sizeLabel?: string | null;
}

// MARK: - Bytes

/** Images read lately, by path: a thumbnail and its preview read the file once. */
const CACHE_SIZE = 48;
const cache = new Map<string, Promise<string | null>>();

/** A `blob:` address for the image at `path`; null when it cannot be read. */
function imageUrl(path: string): Promise<string | null> {
  const known = cache.get(path);
  if (known) {
    // The latest read goes last: the oldest leaves first.
    cache.delete(path);
    cache.set(path, known);
    return known;
  }
  const read = api
    .attachmentPreview(path)
    .then((bytes) => URL.createObjectURL(new Blob([bytes])))
    .catch(() => {
      // Not cached: the file may come back (a temporary folder, a project restored).
      cache.delete(path);
      return null;
    });
  cache.set(path, read);
  while (cache.size > CACHE_SIZE) {
    const oldest = cache.keys().next().value;
    if (oldest === undefined) break;
    const evicted = cache.get(oldest);
    cache.delete(oldest);
    void evicted?.then((url) => {
      if (url) URL.revokeObjectURL(url);
    });
  }
  return read;
}

/** The image's address once read: `undefined` while reading, null when it cannot be. */
function useImageUrl(path: string): string | null | undefined {
  const [url, setUrl] = useState<{ path: string; url: string | null } | null>(null);
  useEffect(() => {
    let alive = true;
    void imageUrl(path).then((next) => {
      if (alive) setUrl({ path, url: next });
    });
    return () => {
      alive = false;
    };
  }, [path]);
  return url?.path === path ? url.url : undefined;
}

// MARK: - Thumbnail and chip

/** 24 px of the image; a neutral tile while it is read, or when it cannot be. */
export function ImageThumb(props: { path: string }) {
  const url = useImageUrl(props.path);
  return (
    <span className="mi-chat-thumb" aria-hidden="true">
      {url ? <img src={url} alt="" /> : null}
    </span>
  );
}

/** « image.png 735×112 » with its thumbnail: the image large at a click. */
export function ImageChip(props: { image: PreviewImage; className?: string }) {
  const { image } = props;
  const preview = useImagePreview();
  return (
    <button
      type="button"
      className={props.className ?? "mi-chat-image-chip"}
      title={t("Voir l’image")}
      aria-label={
        image.sizeLabel ? t("Voir l’image {0}, {1}", image.name, image.sizeLabel) : t("Voir l’image {0}", image.name)
      }
      onClick={() => preview(image)}
    >
      <ImageThumb path={image.path} />
      <span className="mi-chat-chip-name">{image.name}</span>
      {image.sizeLabel ? <span className="mi-chat-chip-size">{image.sizeLabel}</span> : null}
    </button>
  );
}

/** A sheet of paper, its corner folded. */
export function FileGlyph() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinejoin="round"
    >
      <path d="M4 2.5h5l3 3v8H4Z" />
      <path d="M9 2.5v3h3" />
    </svg>
  );
}

/** « contrat.pdf », joined to a message: the file opens at a click. */
export function FileChip(props: { file: ChatFileView }) {
  const { file } = props;
  return (
    <button
      type="button"
      className="mi-chat-image-chip"
      title={file.path}
      aria-label={t("Fichier joint : {0}", file.name)}
      onClick={() => void api.openLink(file.path).catch(() => undefined)}
    >
      <span className="mi-chat-chip-icon" aria-hidden="true">
        <FileGlyph />
      </span>
      <span className="mi-chat-chip-name">{file.name}</span>
    </button>
  );
}

// MARK: - Preview

/** The image shown large (one at a time, over the chat), and who draws it. */
let previewed: PreviewImage | null = null;
const listeners = new Set<() => void>();

function setPreviewed(image: PreviewImage | null) {
  previewed = image;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

const closePreview = () => setPreviewed(null);

/** Shows an image large, over the chat. */
export function useImagePreview(): (image: PreviewImage) => void {
  return setPreviewed;
}

/** Draws the image shown large, over the chat's frame; it goes when the chat closes. */
export function ImagePreviewLayer() {
  const image = useSyncExternalStore(subscribe, () => previewed);
  useEffect(() => closePreview, []);
  return image ? <ImagePreview key={image.path} image={image} onClose={closePreview} /> : null;
}

/**
 * The image as large as the chat allows, its name (and size) below. Échap, ✕ or a click
 * around closes it; the focus goes back where it was.
 */
function ImagePreview(props: { image: PreviewImage; onClose: () => void }) {
  const { image, onClose } = props;
  const url = useImageUrl(image.path);
  const closeButton = useRef<HTMLButtonElement>(null);
  // An image from the links panel comes without its size: read it off the loaded picture.
  const [loadedSize, setLoadedSize] = useState<string | null>(null);
  const sizeLabel = image.sizeLabel ?? loadedSize;

  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeButton.current?.focus();
    // Before the chat's own Échap (which would close the chat).
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      before?.focus();
    };
  }, [onClose]);

  return (
    <div
      className="mi-image-preview"
      role="dialog"
      aria-modal="true"
      aria-label={image.name}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <figure className="mi-image-preview-box">
        <div className="mi-image-preview-picture">
          {url ? (
            <img
              src={url}
              alt={image.name}
              onLoad={(event) => {
                const { naturalWidth, naturalHeight } = event.currentTarget;
                setLoadedSize(naturalWidth > 0 ? `${naturalWidth}×${naturalHeight}` : null);
              }}
            />
          ) : url === null ? (
            <p className="mi-image-preview-missing">{t("Image introuvable.")}</p>
          ) : (
            <Busy />
          )}
        </div>
        <figcaption className="mi-image-preview-caption">
          <span className="mi-image-preview-name" title={image.path}>
            {image.name}
          </span>
          {sizeLabel ? <span className="mi-image-preview-size">{sizeLabel}</span> : null}
          <button
            ref={closeButton}
            type="button"
            className="mi-chat-icon-btn"
            title={t("Fermer (Échap)")}
            aria-label={t("Fermer (Échap)")}
            onClick={onClose}
          >
            <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M3.5 3.5l9 9M12.5 3.5l-9 9" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
            </svg>
          </button>
        </figcaption>
      </figure>
    </div>
  );
}
