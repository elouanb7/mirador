// The floating window that replaces the Mac's notch on Windows and Linux: frameless, on top,
// at the top center of the screen. It comes up when a request arrives (without taking the focus)
// and only shows the requests: each answer is a click on one of its cards.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, performRequest } from "./api";
import type { AppState, RequestAction, RequestView } from "./types";
import { ARRIVED_EVENT, platformClass } from "./state";
import { cx } from "./components/cx";
import { Notch } from "./components/Notch";

export function FloatWindow(props: { state: AppState; scheme: "light" | "dark" }) {
  const { state } = props;
  const [error, setError] = useState<string | null>(null);
  const panel = useRef<HTMLDivElement>(null);
  const soundOn = state.settings?.notchSound ?? false;

  // A new state clears the last error: the request it was about has moved on.
  useEffect(() => setError(null), [state]);

  // The window takes the height of its content.
  useLayoutEffect(() => {
    const element = panel.current;
    if (!element) return undefined;
    const fit = () => void api.fitFloat(Math.ceil(element.getBoundingClientRect().height));
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  // A discreet sound when a request arrives (Réglages › Fenêtre flottante).
  useEffect(() => {
    const unlisten = listen<number[]>(ARRIVED_EVENT, () => {
      if (soundOn) chime();
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [soundOn]);

  const onAction = (request: RequestView, action: RequestAction) => {
    performRequest(request, action).catch((failure) => setError(errorText(failure)));
  };

  return (
    <div className={cx("mi-root", "mi-float", platformClass(state.platform))}>
      <div className="mi-float-frame" ref={panel}>
        <Notch
          state={state}
          scheme={props.scheme}
          error={error}
          onAction={onAction}
          onOpenApp={() => void api.showMain()}
          onCollapse={() => void api.hideFloat()}
        />
      </div>
    </div>
  );
}

let audio: AudioContext | null = null;

/** Two soft notes, a tenth of a second each. */
function chime() {
  try {
    audio ??= new AudioContext();
    const context = audio;
    void context.resume();
    const start = context.currentTime + 0.01;
    [880, 1320].forEach((frequency, index) => {
      const at = start + index * 0.09;
      const oscillator = context.createOscillator();
      const gain = context.createGain();
      oscillator.type = "sine";
      oscillator.frequency.value = frequency;
      gain.gain.setValueAtTime(0, at);
      gain.gain.linearRampToValueAtTime(0.06, at + 0.01);
      gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.22);
      oscillator.connect(gain).connect(context.destination);
      oscillator.start(at);
      oscillator.stop(at + 0.25);
    });
  } catch {
    // No sound device: the window still comes up.
  }
}
