// What the conversation on screen waits for (the Mac's `ChatPanel.requestArea`): its permission
// requests and questions, above the composer, answered there as in Claude Code, by a click only.
// While the chat shows that conversation in the focused window, the floating window leaves them
// out and makes no sound for them (the shell, `set_focused_conversation`).
import { useEffect, useState, type ReactNode } from "react";
import { api } from "../api";
import type { RequestAction, RequestView } from "../types";
import { RequestCard } from "../components/RequestCard";
import { t } from "../i18n";

/**
 * The requests of the conversation, as the window's strips without the session's figures (the
 * header has them); `children`, a screen of Claude Code's when Mirador runs the session, first.
 */
export function ConversationRequests(props: {
  requests: RequestView[];
  onRequest: (request: RequestView, action: RequestAction) => void;
  children?: ReactNode;
}) {
  if (props.requests.length === 0 && !props.children) return null;
  return (
    <div className="mi-chat-requests" role="region" aria-label={t("Demandes de la conversation")}>
      {props.children}
      {props.requests.map((request) => (
        <RequestCard key={request.id} request={request} onAction={(action) => props.onRequest(request, action)} />
      ))}
    </div>
  );
}

/** The main window has the keyboard focus (the window the user works in). */
function useWindowFocused(): boolean {
  const [focused, setFocused] = useState(() => document.hasFocus());
  useEffect(() => {
    const on = () => setFocused(true);
    const off = () => setFocused(false);
    window.addEventListener("focus", on);
    window.addEventListener("blur", off);
    return () => {
      window.removeEventListener("focus", on);
      window.removeEventListener("blur", off);
    };
  }, []);
  return focused;
}

/**
 * Tells the shell which conversation the chat shows while the window is focused (`sessionId`
 * null: none), and no longer once the chat closes or the window goes to the back.
 */
export function useFocusedConversation(sessionId: string | null): void {
  const focused = useWindowFocused();
  const shown = focused ? sessionId : null;
  useEffect(() => {
    api.setFocusedConversation(shown).catch(() => undefined);
  }, [shown]);
  useEffect(
    () => () => {
      api.setFocusedConversation(null).catch(() => undefined);
    },
    [],
  );
}
