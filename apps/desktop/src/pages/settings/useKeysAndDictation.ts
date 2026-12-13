// « Clés API » and « Dictée » as the core words them, read again on every new state (the core
// tells once it has read the keychain, saved or removed a key) and when the window comes back.
// Never a key: only whether one is saved.
import { useCallback, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "../../api";
import type { ApiKeyView, AppState, DictationSettingView } from "../../types";

export function useKeysAndDictation(state: AppState): {
  /** null while the core is read. */
  keys: ApiKeyView[] | null;
  /** null while the core is read. */
  dictation: DictationSettingView | null;
  /** Done once both are read again. */
  reload: () => Promise<void>;
} {
  const [keys, setKeys] = useState<ApiKeyView[] | null>(null);
  const [dictation, setDictation] = useState<DictationSettingView | null>(null);

  const reload = useCallback(
    () =>
      Promise.all([
        api
          .apiKeys()
          .then(setKeys)
          .catch(() => setKeys(null)),
        api
          .dictationSetting()
          .then(setDictation)
          .catch(() => setDictation(null)),
      ]).then(() => undefined),
    [],
  );
  useEffect(() => {
    void reload();
  }, [reload, state]);
  useEffect(() => {
    const unlisten = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) void reload();
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [reload]);

  return { keys, dictation, reload };
}
