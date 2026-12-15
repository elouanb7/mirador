// The user's message kept at the top of the thread while its answer is read (the Mac's
// `ChatPinnedPrompt`): a click goes back to it, the arrows to the one before and the next one.
import type { ChatMessageView } from "../types";
import { t } from "../i18n";
import { ChatIconButton, ChevronIcon } from "./ChatFind";
import { inlineText } from "./markdown";

/** Its first line, without its Markdown's marks; its images when it has no text. */
function firstLine(message: ChatMessageView): string {
  const line = message.text.split(/\r?\n/).find((text) => text.trim() !== "");
  return line === undefined ? message.images.map((image) => image.name).join(", ") : inlineText(line.trim());
}

export function ChatPinnedPrompt(props: {
  message: ChatMessageView;
  /** « Alt ↑ », « Alt ↓ ». */
  shortcuts: { previous: string; next: string };
  onStep: (delta: number) => void;
}) {
  const text = firstLine(props.message);
  return (
    <div className="mi-chat-pinned">
      <button
        type="button"
        className="mi-chat-pinned-text"
        title={t("Revenir à cette demande")}
        aria-label={t("Demande : {0}", text)}
        onClick={() => props.onStep(-1)}
      >
        {text}
      </button>
      <ChatIconButton label={t("Demande précédente ({0})", props.shortcuts.previous)} onClick={() => props.onStep(-1)}>
        <ChevronIcon up />
      </ChatIconButton>
      <ChatIconButton label={t("Demande suivante ({0})", props.shortcuts.next)} onClick={() => props.onStep(1)}>
        <ChevronIcon />
      </ChatIconButton>
    </div>
  );
}
